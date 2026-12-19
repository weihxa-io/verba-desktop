//! 工作流运行产物仓库：内存中按 runID 归集本次运行生成/保存的文件。
//! 移植自 Verba/Services/ArtifactStore.swift。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::workflow::run_store::{ArtifactKind, WorkflowArtifact};

fn map() -> &'static Mutex<HashMap<String, Vec<WorkflowArtifact>>> {
    static M: OnceLock<Mutex<HashMap<String, Vec<WorkflowArtifact>>>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 记录一个产物（同一路径在一次运行内只记一次）。
pub fn record(run_id: &str, path: &str, name: &str, kind: ArtifactKind) {
    if run_id.is_empty() || path.is_empty() {
        return;
    }
    let mut m = map().lock().unwrap();
    let list = m.entry(run_id.to_string()).or_default();
    if list.iter().any(|a| a.path == path) {
        return;
    }
    list.push(WorkflowArtifact {
        id: uuid::Uuid::new_v4().to_string(),
        path: path.to_string(),
        name: name.to_string(),
        kind,
        created_at: crate::util::time::now_epoch(),
    });
}

pub fn list(run_id: &str) -> Vec<WorkflowArtifact> {
    map().lock().unwrap().get(run_id).cloned().unwrap_or_default()
}

/// 丢弃某次运行的全部产物（用于终止运行）。
pub fn discard(run_id: &str) {
    map().lock().unwrap().remove(run_id);
}
