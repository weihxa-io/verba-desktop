//! 运行轨迹：一次生成的可观测时间线，完成后持久化到 verba.sqlite（每会话保留最近 20 条）。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::AppResult;
use crate::store::db::VerbaDb;
use crate::util::time::{de_iso, now_epoch, ser_iso};

pub const KEEP_PER_CONVERSATION: i64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TraceKind {
    RunStart,
    ModelRequest,
    ModelResponse,
    ToolCall,
    ToolResult,
    Todo,
    Handoff,
    Guardrail,
    SubAgent,
    Error,
    RunEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum TraceStatus {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TraceEvent {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[specta(type = String)]
    #[serde(serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub at: f64,
    pub kind: TraceKind,
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub status: TraceStatus,
    #[serde(rename = "durationMs", default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub tokens: Option<i64>,
}

impl TraceEvent {
    pub fn new(kind: TraceKind, title: impl Into<String>) -> Self {
        Self {
            id: new_uuid(),
            at: now_epoch(),
            kind,
            title: title.into(),
            detail: None,
            status: TraceStatus::Done,
            duration_ms: None,
            tokens: None,
        }
    }
    pub fn status(mut self, s: TraceStatus) -> Self {
        self.status = s;
        self
    }
    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = Some(d.into());
        self
    }
    pub fn duration_ms(mut self, ms: i64) -> Self {
        self.duration_ms = Some(ms);
        self
    }
    pub fn tokens(mut self, t: i64) -> Self {
        self.tokens = Some(t);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RunTrace {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(rename = "conversationID")]
    pub conversation_id: String,
    #[specta(type = String)]
    #[serde(serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub started_at: f64,
    #[specta(type = Option<String>)]
    #[serde(default, serialize_with = "ser_iso_opt", deserialize_with = "de_iso_opt")]
    pub finished_at: Option<f64>,
    #[serde(default)]
    pub events: Vec<TraceEvent>,
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

impl RunTrace {
    pub fn begin(conversation_id: &str) -> Self {
        Self {
            id: new_uuid(),
            conversation_id: conversation_id.to_string(),
            started_at: now_epoch(),
            finished_at: None,
            events: Vec::new(),
        }
    }
    pub fn push(&mut self, event: TraceEvent) {
        self.events.push(event);
    }
    pub fn total_tokens(&self) -> i64 {
        self.events.iter().filter_map(|e| e.tokens).sum()
    }
    pub fn finish(&mut self) {
        self.finished_at = Some(now_epoch());
    }
}

/// 持久化并裁剪。
pub fn persist(db: &VerbaDb, run: &RunTrace) -> AppResult<()> {
    let data = serde_json::to_vec(run)?;
    db.save_trace(
        &run.id,
        &run.conversation_id,
        run.started_at,
        run.finished_at,
        &data,
    )?;
    db.prune_traces(&run.conversation_id, KEEP_PER_CONVERSATION)?;
    Ok(())
}

pub fn load(db: &VerbaDb, id: &str) -> AppResult<Option<RunTrace>> {
    match db.trace_data(id)? {
        Some(data) => Ok(serde_json::from_slice(&data).ok()),
        None => Ok(None),
    }
}

// ser_iso_opt / de_iso_opt 由 util::time 提供
use crate::util::time::{de_iso_opt, ser_iso_opt};

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> VerbaDb {
        let mut p = std::env::temp_dir();
        p.push(format!("verba-trace-{}.sqlite", uuid::Uuid::new_v4()));
        VerbaDb::open(&p).unwrap()
    }

    #[test]
    fn persist_and_load_roundtrip() {
        let db = temp_db();
        let mut run = RunTrace::begin("conv-1");
        run.push(TraceEvent::new(TraceKind::RunStart, "开始").detail("gpt"));
        run.push(TraceEvent::new(TraceKind::ModelResponse, "响应").tokens(42));
        run.finish();
        persist(&db, &run).unwrap();

        let loaded = load(&db, &run.id).unwrap().unwrap();
        assert_eq!(loaded.conversation_id, "conv-1");
        assert_eq!(loaded.events.len(), 2);
        assert_eq!(loaded.total_tokens(), 42);
        assert!(loaded.finished_at.is_some());
    }

    #[test]
    fn prune_keeps_recent() {
        let db = temp_db();
        for i in 0..25 {
            let mut run = RunTrace::begin("conv-prune");
            run.started_at = i as f64;
            run.finish();
            persist(&db, &run).unwrap();
        }
        assert_eq!(db.trace_count("conv-prune").unwrap(), 20);
    }
}
