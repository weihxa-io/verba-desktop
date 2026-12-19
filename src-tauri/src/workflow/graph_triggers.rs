//! 图式工作流触发器：定时/每天/目录变化（FSEvents 语义）。对齐 Verba/Services/Workflow/WorkflowTriggerService.swift。

use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use notify::{RecursiveMode, Watcher};
use tauri::{AppHandle, Manager};

use crate::state::AppState;
use crate::workflow::graph::{builtin_graphs, WorkflowGraph};
use crate::workflow::{WorkflowTriggerMode, WorkflowTrigger};

fn all_graphs(app: &AppHandle) -> Vec<WorkflowGraph> {
    let st = app.state::<AppState>();
    let mut list = builtin_graphs();
    list.extend(st.graphs.lock().unwrap().user.clone());
    list
}
fn find_graph(app: &AppHandle, id: &str) -> Option<WorkflowGraph> {
    all_graphs(app).into_iter().find(|g| g.id == id)
}

fn now_secs() -> f64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

// ---------- 定时 / 每天 ----------

#[derive(Default, Clone)]
struct TState { last_run: f64, last_day: String, seen: bool }
fn states() -> &'static Mutex<HashMap<String, TState>> {
    static S: OnceLock<Mutex<HashMap<String, TState>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

pub async fn tick(app: &AppHandle) {
    let now = now_secs();
    let local = chrono::Local::now();
    let today = local.format("%Y-%m-%d").to_string();
    let hh = local.format("%H").to_string().parse::<i64>().unwrap_or(0);
    let mm = local.format("%M").to_string().parse::<i64>().unwrap_or(0);

    for g in all_graphs(app) {
        let Some(trigger) = g.trigger.clone() else { continue };
        let mode = trigger.mode;
        if !matches!(mode, WorkflowTriggerMode::Interval | WorkflowTriggerMode::Daily) {
            continue;
        }
        let fire = {
            let mut map = states().lock().unwrap();
            let st = map.entry(g.id.clone()).or_default();
            if !st.seen {
                st.seen = true;
                st.last_run = now;
                st.last_day = today.clone();
                false
            } else if mode == WorkflowTriggerMode::Interval {
                let iv = trigger.interval_minutes.max(1) as f64 * 60.0;
                if now - st.last_run >= iv { st.last_run = now; true } else { false }
            } else {
                let due = hh == trigger.daily_hour && mm >= trigger.daily_minute;
                if due && st.last_day != today { st.last_day = today.clone(); st.last_run = now; true } else { false }
            }
        };
        if fire {
            fire_graph(app, &g, None);
        }
    }
}

// ---------- 目录变化（notify，递归 + 内容修改 + 实际变动文件 + 稳定后触发）----------

fn event_tx() -> &'static Mutex<Option<Sender<(String, String)>>> {
    static S: OnceLock<Mutex<Option<Sender<(String, String)>>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

/// 启动目录监听管理线程（含对图列表的周期性重建）。
pub fn start_watchers(app: AppHandle) {
    let (tx, rx) = channel::<(String, String)>();
    *event_tx().lock().unwrap() = Some(tx);

    std::thread::spawn(move || {
        let mut watchers: HashMap<String, (notify::RecommendedWatcher, String)> = HashMap::new();
        let mut last_reconcile = Instant::now() - Duration::from_secs(60);
        // 去抖：graphId → (最近事件时间, 最近文件)
        let mut pending: HashMap<String, (Instant, String)> = HashMap::new();

        loop {
            // 每 30s 重建 watchers
            if last_reconcile.elapsed() >= Duration::from_secs(30) {
                last_reconcile = Instant::now();
                reconcile(&app, &mut watchers);
            }
            // 收集事件（带 0.6s 去抖窗口）
            let mut got = None;
            match rx.recv_timeout(Duration::from_millis(600)) {
                Ok(ev) => got = Some(ev),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let now = Instant::now();
            if let Some((gid, path)) = got {
                pending.insert(gid, (now, path));
            }
            // 达到 0.6s 静默 → 稳定后触发
            let ready: Vec<String> = pending.iter().filter(|(_, (t, _))| now.duration_since(*t) >= Duration::from_millis(600)).map(|(k, _)| k.clone()).collect();
            for gid in ready {
                let (_, path) = pending.remove(&gid).unwrap();
                if let Some(g) = find_graph(&app, &gid) {
                    let secs = g.trigger.as_ref().map(|t| t.stable_wait_seconds).unwrap_or(1);
                    if wait_stable(&path, secs) {
                        fire_graph(&app, &g, Some(path));
                    }
                }
            }
        }
    });
}

fn reconcile(app: &AppHandle, watchers: &mut HashMap<String, (notify::RecommendedWatcher, String)>) {
    let want: HashMap<String, String> = all_graphs(app)
        .into_iter()
        .filter_map(|g| {
            let t = g.trigger.clone()?;
            if t.mode != WorkflowTriggerMode::Watch || t.watch_path.trim().is_empty() {
                return None;
            }
            Some((g.id.clone(), t.watch_path.clone()))
        })
        .collect();

    watchers.retain(|id, (_, path)| want.get(id).map(|p| p == path).unwrap_or(false));
    for (id, path) in want {
        if watchers.contains_key(&id) {
            continue;
        }
        let id2 = id.clone();
        let res = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
            if let Ok(ev) = ev {
                if matches!(ev.kind, notify::EventKind::Modify(_) | notify::EventKind::Create(_) | notify::EventKind::Remove(_)) {
                    if let Some(p) = ev.paths.first() {
                        if let Some(tx) = event_tx().lock().unwrap().as_ref() {
                            let _ = tx.send((id2.clone(), p.to_string_lossy().into_owned()));
                        }
                    }
                }
            }
        });
        if let Ok(mut w) = res {
            if w.watch(std::path::Path::new(&path), RecursiveMode::Recursive).is_ok() {
                watchers.insert(id, (w, path));
            }
        }
    }
}

/// 等待文件大小/mtime 稳定（间隔 = stableWaitSeconds，最多重试 5 次）。
fn wait_stable(path: &str, seconds: i64) -> bool {
    if seconds <= 0 {
        return true;
    }
    let p = std::path::Path::new(path);
    if !p.exists() {
        return true; // 删除事件：直接触发
    }
    let mut last = meta_sig(p);
    for _ in 0..5 {
        std::thread::sleep(Duration::from_secs(seconds.max(1) as u64));
        let cur = meta_sig(p);
        if cur == last {
            return true;
        }
        last = cur;
    }
    true
}
fn meta_sig(p: &std::path::Path) -> (u64, u128) {
    std::fs::metadata(p)
        .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0)))
        .unwrap_or((0, 0))
}

/// 记录实际变动的文件（最新修改的那个；若有）。
fn newest_file(path: &str) -> Option<String> {
    let p = std::path::Path::new(path);
    if p.is_file() {
        return Some(path.to_string());
    }
    let mut best: Option<(String, f64)> = None;
    collect_newest(p, &mut best);
    best.map(|(f, _)| f)
}
fn collect_newest(dir: &std::path::Path, best: &mut Option<(String, f64)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_newest(&p, best);
        } else if let Ok(meta) = e.metadata() {
            let mt = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            if best.as_ref().map(|(_, m)| mt > *m).unwrap_or(true) {
                *best = Some((p.to_string_lossy().into_owned(), mt));
            }
        }
    }
}

// ---------- 触发一次运行（输入预填；路径注入仅限路径类型输入且优先级最高）----------

/// 每工作流触发去抖（2s）。
fn last_fire() -> &'static Mutex<HashMap<String, Instant>> {
    static S: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fire_graph(app: &AppHandle, graph: &WorkflowGraph, changed: Option<String>) {
    // 每工作流 2s 去抖
    {
        let mut lf = last_fire().lock().unwrap();
        if let Some(t) = lf.get(&graph.id) {
            if t.elapsed() < Duration::from_secs(2) {
                return;
            }
        }
        lf.insert(graph.id.clone(), Instant::now());
    }

    let trigger: Option<WorkflowTrigger> = graph.trigger.clone();
    let mut inputs: HashMap<String, String> = trigger.as_ref().map(|t| t.input_values.clone()).unwrap_or_default();
    for inp in &graph.inputs {
        inputs.entry(inp.key.clone()).or_insert_with(|| inp.default_value.clone());
    }
    // 目录变化：仅注入到 trigger.inputKey，且该输入须为「路径类型」（不覆盖文本/单选等）
    let actual = changed.as_ref().and_then(|c| if std::path::Path::new(c).is_file() { Some(c.clone()) } else { newest_file(c) });
    if let (Some(path), Some(key)) = (actual, trigger.as_ref().map(|t| t.input_key.clone())) {
        if !key.is_empty() {
            if let Some(inp) = graph.inputs.iter().find(|i| i.key == key) {
                if inp.kind == "filePath" || inp.kind == "dirPath" {
                    inputs.insert(key, path);
                }
            }
        }
    }
    if !inputs.contains_key("input") {
        let first = graph.inputs.first().and_then(|i| inputs.get(&i.key).cloned()).unwrap_or_default();
        inputs.insert("input".to_string(), first);
    }

    let app2 = app.clone();
    let g = graph.clone();
    let run_id = uuid::Uuid::new_v4().to_string();
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let st = app.state::<AppState>();
        st.workflow_cancels.lock().unwrap().insert(run_id.clone(), cancel.clone());
    }
    tauri::async_runtime::spawn(async move {
        crate::commands::graph::run_graph_full(&app2, &run_id, g, inputs, cancel).await;
    });
}
