use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, CmdResult};
use crate::state::AppState;

use crate::workflow::graph::{builtin_graphs, GraphNode, WorkflowGraph};
use crate::workflow::run_store::{self, StepRecord, WorkflowRunRecord};

fn all_graphs(state: &AppState) -> Vec<WorkflowGraph> {
    let mut list = builtin_graphs();
    list.extend(state.graphs.lock().unwrap().user.clone());
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

fn find_graph(state: &AppState, id: &str) -> Option<WorkflowGraph> {
    if let Some(g) = builtin_graphs().into_iter().find(|g| g.id == id) {
        return Some(g);
    }
    state.graphs.lock().unwrap().find(id).cloned()
}

fn is_builtin(id: &str) -> bool {
    builtin_graphs().iter().any(|g| g.id == id)
}

#[tauri::command]
pub fn graph_list(state: State<'_, AppState>) -> Vec<WorkflowGraph> {
    all_graphs(&state)
}

#[tauri::command]
pub fn graph_get(state: State<'_, AppState>, id: String) -> Option<WorkflowGraph> {
    find_graph(&state, &id)
}

#[tauri::command]
pub fn graph_history(state: State<'_, AppState>) -> Vec<WorkflowRunRecord> {
    run_store::load(&state.db, run_store::KEEP).unwrap_or_default()
}

#[tauri::command]
pub fn graph_history_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    run_store::delete(&state.db, &id)?;
    Ok(())
}

#[tauri::command]
pub fn graph_history_clear(state: State<'_, AppState>) -> CmdResult<()> {
    run_store::clear(&state.db)?;
    Ok(())
}

#[tauri::command]
pub fn graph_upsert(state: State<'_, AppState>, graph: WorkflowGraph) -> CmdResult<()> {
    if is_builtin(&graph.id) {
        return Err(AppError::msg("内置工作流不可直接修改，请复制为自定义。").into());
    }
    let db = state.db.clone();
    let mut store = state.graphs.lock().unwrap();
    store.upsert(graph)?;
    store.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn graph_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    if is_builtin(&id) {
        return Ok(());
    }
    let db = state.db.clone();
    let mut store = state.graphs.lock().unwrap();
    store.remove(&id)?;
    store.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn graph_import(path: String) -> CmdResult<WorkflowGraph> {
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut g: WorkflowGraph = serde_json::from_str(&text).map_err(|e| format!("解析失败：{e}"))?;
    if g.id.is_empty() || is_builtin(&g.id) {
        g.id = uuid::Uuid::new_v4().to_string();
    }
    Ok(g)
}

#[tauri::command]
pub fn graph_export(target: String, graph: WorkflowGraph) -> CmdResult<()> {
    let text = serde_json::to_string_pretty(&graph).map_err(|e| e.to_string())?;
    std::fs::write(&target, text).map_err(|e| e.to_string())?;
    Ok(())
}

/// 运行一个图式工作流（独立 runner + 图快照；超出并发上限排队）。
#[tauri::command]
pub async fn graph_run(
    app: AppHandle,
    state: State<'_, AppState>,
    graph_id: String,
    run_id: Option<String>,
    inputs: Option<HashMap<String, String>>,
) -> CmdResult<String> {
    let graph = find_graph(&state, &graph_id).ok_or_else(|| AppError::msg("未找到工作流"))?;
    let run_id = run_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let cancel = Arc::new(AtomicBool::new(false));
    state.workflow_cancels.lock().unwrap().insert(run_id.clone(), cancel.clone());

    let app2 = app.clone();
    let rid = run_id.clone();
    let ins = inputs.unwrap_or_default();
    tauri::async_runtime::spawn(async move {
        run_graph_full(&app2, &rid, graph, ins, cancel).await;
    });
    Ok(run_id)
}

#[tauri::command]
pub fn graph_cancel(state: State<'_, AppState>, run_id: String) -> CmdResult<()> {
    if let Some(flag) = state.workflow_cancels.lock().unwrap().get(&run_id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// 运行并落库 + 通知。
pub async fn run_graph_full(
    app: &AppHandle,
    run_id: &str,
    graph: WorkflowGraph,
    inputs: HashMap<String, String>,
    cancel: Arc<AtomicBool>,
) {
    // 并发上限：超出排队等待
    let sem = {
        let st = app.state::<AppState>();
        st.workflow_sem.clone()
    };
    let _permit = if let Ok(p) = sem.clone().try_acquire_owned() {
        Some(p)
    } else {
        let _ = app.emit("run:queued", json!({ "runId": run_id, "name": graph.name }));
        sem.acquire_owned().await.ok()
    };

    let app2 = app.clone();
    let rid = run_id.to_string();
    let on_status: Arc<dyn Fn(&str, &str) + Send + Sync> = Arc::new(move |id: &str, status: &str| {
        let _ = app2.emit("run:status", json!({ "runId": rid, "id": id, "status": status }));
    });

    let outcome = crate::workflow::runner::run_graph(app, run_id, graph.clone(), inputs.clone(), cancel.clone(), on_status).await;

    // 组装步骤（顶层 + 迭代子流程体）
    let mut steps: Vec<StepRecord> = graph
        .nodes
        .iter()
        .map(|n| StepRecord {
            title: node_title(n),
            status: outcome.status.get(&n.id).cloned().unwrap_or_else(|| "pending".into()),
            output: outcome.outputs.get(&n.id).cloned(),
            depth: 0,
            kind: Some(n.node_type.as_str().to_string()),
            parent: None,
            id: Some(n.id.clone()),
        })
        .collect();
    for n in &graph.nodes {
        if let Some(sub) = graph.subgraphs.get(&n.id) {
            if sub.nodes.is_empty() {
                continue;
            }
            for b in &sub.nodes {
                steps.push(StepRecord {
                    title: node_title(b),
                    status: outcome.status.get(&b.id).cloned().unwrap_or_else(|| "pending".into()),
                    output: None,
                    depth: 1,
                    kind: Some(b.node_type.as_str().to_string()),
                    parent: Some(n.id.clone()),
                    id: Some(b.id.clone()),
                });
            }
        }
    }

    let cancelled = outcome.cancelled && cancel.load(Ordering::Relaxed);
    let status = if cancelled {
        "cancelled"
    } else if outcome.error.is_some() {
        "error"
    } else {
        "done"
    };
    let input_summary = graph
        .inputs
        .iter()
        .map(|i| {
            let label = if i.label.is_empty() { i.key.clone() } else { i.label.clone() };
            format!("{label}：{}", inputs.get(&i.key).cloned().unwrap_or_default())
        })
        .collect::<Vec<_>>()
        .join("\n");

    let artifacts = if cancelled {
        crate::workflow::artifacts::discard(run_id);
        Vec::new()
    } else {
        let list = crate::workflow::artifacts::list(run_id);
        crate::workflow::artifacts::discard(run_id);
        list
    };

    let rec = WorkflowRunRecord {
        id: run_id.to_string(),
        workflow_id: graph.id.clone(),
        name: graph.name.clone(),
        started_at: crate::util::time::now_epoch(),
        finished_at: crate::util::time::now_epoch(),
        status: status.to_string(),
        input_summary,
        final_output: if cancelled { String::new() } else { outcome.final_output.clone() },
        steps,
        artifacts,
        graph: Some(graph.clone()),
    };
    {
        let st = app.state::<AppState>();
        let db = st.db.clone();
        let _ = run_store::save(&db, &rec);
        st.workflow_cancels.lock().unwrap().remove(run_id);
    }

    let _ = app.emit("run:end", json!({ "runId": run_id, "ok": outcome.error.is_none(), "status": status }));
    if !cancelled {
        let msg = if outcome.error.is_none() {
            format!("工作流《{}》已完成", graph.name)
        } else {
            format!("工作流《{}》失败", graph.name)
        };
        let _ = app.emit("notice://show", json!({ "message": msg }));
    }
}

fn node_title(n: &GraphNode) -> String {
    if n.title.is_empty() {
        n.node_type.display_name().to_string()
    } else {
        n.title.clone()
    }
}
