//! 工作流运行历史（`workflow_runs` 表）+ 产物类型。
//! 移植自 Verba/Services/Workflow/WorkflowRunStore.swift 与 ArtifactStore.swift。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::AppResult;
use crate::store::db::{VerbaDb, WorkflowRunRow};
use crate::store::kv;
use crate::util::time::{de_iso, ser_iso};

/// 运行保留上限（与 Swift 一致）。
pub const KEEP: i64 = 200;

/// 步骤记录（历史用）。
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct StepRecord {
    pub title: String,
    pub status: String,
    pub output: Option<String>,
    pub depth: i64,
    /// 节点类型（图式运行；旧记录为空）
    pub kind: Option<String>,
    /// 所属迭代节点 id（子流程体步骤；顶层为空）
    pub parent: Option<String>,
    /// 图节点 id（图式运行；供运行视图着色）
    pub id: Option<String>,
}
impl Default for StepRecord {
    fn default() -> Self {
        Self { title: String::new(), status: "done".into(), output: None, depth: 0, kind: None, parent: None, id: None }
    }
}

/// 产物类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactKind {
    Saved,
    Created,
    Edited,
}

/// 工作流运行产物：一次运行中生成或保存的文件。
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkflowArtifact {
    #[serde(default = "new_uuid")]
    pub id: String,
    pub path: String,
    pub name: String,
    pub kind: ArtifactKind,
    #[specta(type = String)]
    #[serde(serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub created_at: f64,
}
impl Default for WorkflowArtifact {
    fn default() -> Self {
        Self { id: new_uuid(), path: String::new(), name: String::new(), kind: ArtifactKind::Saved, created_at: 0.0 }
    }
}

/// 一次工作流运行的历史记录（面向 UI）。
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkflowRunRecord {
    #[serde(default = "new_uuid")]
    pub id: String,
    pub workflow_id: String,
    pub name: String,
    #[specta(type = String)]
    #[serde(serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub started_at: f64,
    #[specta(type = String)]
    #[serde(serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub finished_at: f64,
    /// "done" / "error" / "cancelled"
    pub status: String,
    /// 输入摘要（键：值，换行）
    pub input_summary: String,
    pub final_output: String,
    pub steps: Vec<StepRecord>,
    pub artifacts: Vec<WorkflowArtifact>,
    /// 运行时刻的图快照（图式运行；旧记录为 None）
    #[serde(default)]
    pub graph: Option<crate::workflow::graph::WorkflowGraph>,
}
impl Default for WorkflowRunRecord {
    fn default() -> Self {
        Self {
            id: new_uuid(),
            workflow_id: String::new(),
            name: String::new(),
            started_at: 0.0,
            finished_at: 0.0,
            status: "done".into(),
            input_summary: String::new(),
            final_output: String::new(),
            steps: Vec::new(),
            artifacts: Vec::new(),
            graph: None,
        }
    }
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

// ---------- 读写 ----------

pub fn load(db: &VerbaDb, limit: i64) -> AppResult<Vec<WorkflowRunRecord>> {
    let rows = db.load_workflow_runs(limit)?;
    Ok(rows.into_iter().map(row_to_record).collect())
}

pub fn save(db: &VerbaDb, rec: &WorkflowRunRecord) -> AppResult<()> {
    let steps_json = serde_json::to_string(&rec.steps).unwrap_or_else(|_| "[]".into());
    let artifacts_json = serde_json::to_string(&rec.artifacts).unwrap_or_else(|_| "[]".into());
    let input_json = serde_json::to_string(&summary_to_map(&rec.input_summary)).unwrap_or_else(|_| "{}".into());
    let graph_json = rec.graph.as_ref().map(|g| serde_json::to_string(g).unwrap_or_default()).unwrap_or_default();
    let row = WorkflowRunRow {
        id: rec.id.clone(),
        workflow_id: rec.workflow_id.clone(),
        name: rec.name.clone(),
        started_at: rec.started_at,
        finished_at: rec.finished_at,
        status: rec.status.clone(),
        input_json,
        steps_json,
        final_output: rec.final_output.clone(),
        artifacts_json,
        graph_json,
    };
    db.save_workflow_run(&row)
}

pub fn delete(db: &VerbaDb, id: &str) -> AppResult<()> {
    db.delete_workflow_run(id)
}

pub fn clear(db: &VerbaDb) -> AppResult<()> {
    db.clear_workflow_runs()
}

fn row_to_record(row: WorkflowRunRow) -> WorkflowRunRecord {
    let steps: Vec<StepRecord> = serde_json::from_str(&row.steps_json).unwrap_or_default();
    let artifacts: Vec<WorkflowArtifact> = serde_json::from_str(&row.artifacts_json).unwrap_or_default();
    let map: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&row.input_json).unwrap_or_default();
    let mut lines: Vec<String> = map.iter().map(|(k, v)| format!("{k}：{v}")).collect();
    lines.sort();
    let graph = if row.graph_json.trim().is_empty() {
        None
    } else {
        serde_json::from_str(&row.graph_json).ok()
    };
    WorkflowRunRecord {
        id: row.id,
        workflow_id: row.workflow_id,
        name: row.name,
        started_at: row.started_at,
        finished_at: row.finished_at,
        status: row.status,
        input_summary: lines.join("\n"),
        final_output: row.final_output,
        steps,
        artifacts,
        graph,
    }
}

fn summary_to_map(summary: &str) -> std::collections::BTreeMap<String, String> {
    let mut m = std::collections::BTreeMap::new();
    for line in summary.split('\n') {
        if let Some((k, v)) = line.split_once('：') {
            m.insert(k.to_string(), v.to_string());
        }
    }
    m
}

// ---------- 一次性迁移：KV workflowRuns → workflow_runs 表 ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyRun {
    id: String,
    workflow_id: String,
    name: String,
    ok: bool,
    started_at: f64,
    output: String,
}
impl Default for LegacyRun {
    fn default() -> Self {
        Self { id: new_uuid(), workflow_id: String::new(), name: String::new(), ok: false, started_at: 0.0, output: String::new() }
    }
}

/// 首次启动：若表为空且有旧的 KV `workflowRuns`，迁入表中并删除 KV 键。
pub fn migrate_from_kv(db: &VerbaDb) {
    let count = db.workflow_runs_count().unwrap_or(0);
    if count > 0 {
        return;
    }
    let legacy = std::path::PathBuf::new();
    let old = kv::load::<Vec<LegacyRun>>(db, "workflowRuns", &legacy).ok().flatten();
    let Some(old) = old else { return };
    for r in old {
        let rec = WorkflowRunRecord {
            id: r.id,
            workflow_id: r.workflow_id,
            name: r.name,
            started_at: r.started_at,
            finished_at: r.started_at,
            status: if r.ok { "done".into() } else { "error".into() },
            input_summary: String::new(),
            final_output: r.output,
            steps: Vec::new(),
            artifacts: Vec::new(),
            graph: None,
        };
        let _ = save(db, &rec);
    }
    // 迁移完成：删除旧 KV 键
    let _ = kv::save::<Vec<LegacyRun>>(db, &Vec::new(), "workflowRuns");
}
