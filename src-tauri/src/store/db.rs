//! verba.sqlite：会话 / 消息 / 用量 / 轨迹 / 冷配置 kv。
//! schema 与旧版完全一致（见 CONTRACTS.md）。

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppResult;
use crate::store::models::{
    Conversation, ConversationKind, DerivationKind, Message, MessageRole, MessageStatus,
    UsageRecord,
};

pub struct VerbaDb {
    conn: Mutex<Connection>,
}

impl VerbaDb {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA busy_timeout=5000;",
        )?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.create_schema()?;
        Ok(db)
    }

    fn create_schema(&self) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS kv(store TEXT PRIMARY KEY, data BLOB);

            CREATE TABLE IF NOT EXISTS conversations(
              id TEXT PRIMARY KEY, title TEXT, kind TEXT, model_config_id TEXT,
              created_at REAL, updated_at REAL, summary TEXT, summary_cutoff_message_id TEXT,
              agent_mode INTEGER, agent_id TEXT, workspace_path TEXT, knowledge_enabled INTEGER,
              workspace_mode TEXT);

            CREATE TABLE IF NOT EXISTS messages(
              id TEXT PRIMARY KEY, conversation_id TEXT, ord INTEGER, role TEXT, content TEXT,
              tool_calls BLOB, tool_call_id TEXT, name TEXT, created_at REAL,
              image_local_path TEXT, image_width INTEGER, image_height INTEGER, status TEXT,
              duration REAL, derived_from_message_id TEXT, derivation TEXT, trace_run_id TEXT,
              tool_detail TEXT, reasoning TEXT, reasoning_tokens INTEGER,
              knowledge_sources BLOB, knowledge_scores BLOB, knowledge_images BLOB, knowledge_source_names BLOB);
            CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, ord);

            CREATE TABLE IF NOT EXISTS usage(
              id TEXT PRIMARY KEY, day REAL, provider_id TEXT, provider_name TEXT,
              model_config_id TEXT, model_name TEXT, prompt_tokens INTEGER, completion_tokens INTEGER, estimated INTEGER);
            CREATE INDEX IF NOT EXISTS idx_usage_day ON usage(day);

            CREATE TABLE IF NOT EXISTS traces(
              id TEXT PRIMARY KEY, conversation_id TEXT, started_at REAL, finished_at REAL, data BLOB);
            CREATE INDEX IF NOT EXISTS idx_traces_conv ON traces(conversation_id, started_at);

            CREATE TABLE IF NOT EXISTS workflow_runs(
              id TEXT PRIMARY KEY, workflow_id TEXT, name TEXT,
              started_at REAL, finished_at REAL, status TEXT,
              input_json TEXT, steps_json TEXT, final_output TEXT, artifacts_json TEXT, graph_json TEXT);
            CREATE INDEX IF NOT EXISTS idx_wfrun_wf ON workflow_runs(workflow_id, started_at);
            "#,
        )?;
        // 旧库补齐新增列
        ensure_column(&conn, "messages", "knowledge_images", "BLOB")?;
        ensure_column(&conn, "messages", "knowledge_source_names", "BLOB")?;
        ensure_column(&conn, "workflow_runs", "artifacts_json", "TEXT")?;
        ensure_column(&conn, "workflow_runs", "graph_json", "TEXT")?;
        ensure_column(&conn, "conversations", "workspace_mode", "TEXT")?;
        Ok(())
    }

    // ---------- kv ----------

    pub fn kv_get(&self, store: &str) -> AppResult<Option<Vec<u8>>> {
        let conn = self.conn.lock().unwrap();
        let data: Option<Vec<u8>> = conn
            .query_row("SELECT data FROM kv WHERE store=?1;", params![store], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(data)
    }

    pub fn kv_set(&self, store: &str, data: Option<&[u8]>) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO kv(store, data) VALUES(?1, ?2);",
            params![store, data],
        )?;
        Ok(())
    }

    // ---------- 会话 ----------

    pub fn load_conversations(&self) -> AppResult<Vec<Conversation>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, kind, model_config_id, created_at, updated_at, summary, summary_cutoff_message_id, agent_mode, agent_id, workspace_path, knowledge_enabled, workspace_mode FROM conversations;",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Conversation {
                id: row.get::<_, String>(0)?,
                title: row.get::<_, Option<String>>(1)?.unwrap_or_else(|| "新对话".into()),
                messages: Vec::new(),
                kind: match row.get::<_, Option<String>>(2)?.as_deref() {
                    Some("image") => ConversationKind::Image,
                    _ => ConversationKind::Chat,
                },
                model_config_id: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                created_at: row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                updated_at: row.get::<_, Option<f64>>(5)?.unwrap_or(0.0),
                summary: row.get(6)?,
                summary_cutoff_message_id: row.get(7)?,
                agent_mode: row.get::<_, Option<i64>>(8)?.unwrap_or(0) != 0,
                agent_id: row.get(9)?,
                workspace_path: row.get(10)?,
                knowledge_enabled: row
                    .get::<_, Option<i64>>(11)?
                    .map(|v| v != 0),
                workspace_mode: row.get(12)?,
            })
        })?;
        let mut conversations: Vec<Conversation> = rows.collect::<Result<_, _>>()?;
        for c in conversations.iter_mut() {
            c.messages = load_messages(&conn, &c.id)?;
        }
        drop(stmt);
        conversations.sort_by(|a, b| b.updated_at.partial_cmp(&a.updated_at).unwrap());
        Ok(conversations)
    }

    pub fn conversation_by_id(&self, id: &str) -> AppResult<Option<Conversation>> {
        let all = self.load_conversations()?;
        Ok(all.into_iter().find(|c| c.id == id))
    }

    pub fn upsert_conversation(&self, c: &Conversation) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO conversations(id, title, kind, model_config_id, created_at, updated_at, summary, summary_cutoff_message_id, agent_mode, agent_id, workspace_path, knowledge_enabled, workspace_mode) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13);",
            params![
                c.id,
                c.title,
                kind_str(c.kind),
                c.model_config_id,
                c.created_at,
                c.updated_at,
                c.summary,
                c.summary_cutoff_message_id,
                c.agent_mode as i64,
                c.agent_id,
                c.workspace_path,
                c.knowledge_enabled.map(|v| v as i64),
                c.workspace_mode,
            ],
        )?;
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM messages WHERE conversation_id=?1;", params![id])?;
        conn.execute("DELETE FROM traces WHERE conversation_id=?1;", params![id])?;
        conn.execute("DELETE FROM conversations WHERE id=?1;", params![id])?;
        Ok(())
    }

    pub fn delete_all_conversations(&self) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch("DELETE FROM messages; DELETE FROM traces; DELETE FROM conversations;")?;
        Ok(())
    }

    pub fn upsert_message(&self, m: &Message, conversation_id: &str, ord: i64) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        let tool_calls = m
            .tool_calls
            .as_ref()
            .map(|v| serde_json::to_vec(v).unwrap_or_default());
        let ks = m
            .knowledge_sources
            .as_ref()
            .map(|v| serde_json::to_vec(v).unwrap_or_default());
        let ksc = m
            .knowledge_scores
            .as_ref()
            .map(|v| serde_json::to_vec(v).unwrap_or_default());
        let ki = m
            .knowledge_images
            .as_ref()
            .map(|v| serde_json::to_vec(v).unwrap_or_default());
        let ksn = m
            .knowledge_source_names
            .as_ref()
            .map(|v| serde_json::to_vec(v).unwrap_or_default());
        conn.execute(
            "INSERT OR REPLACE INTO messages(id, conversation_id, ord, role, content, tool_calls, tool_call_id, name, created_at, image_local_path, image_width, image_height, status, duration, derived_from_message_id, derivation, trace_run_id, tool_detail, reasoning, reasoning_tokens, knowledge_sources, knowledge_scores, knowledge_images, knowledge_source_names) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24);",
            params![
                m.id,
                conversation_id,
                ord,
                role_str(m.role),
                m.content,
                tool_calls,
                m.tool_call_id,
                m.name,
                m.created_at,
                m.image_local_path,
                m.image_width,
                m.image_height,
                m.status.map(status_str),
                m.duration,
                m.derived_from_message_id,
                m.derivation.map(derivation_str),
                m.trace_run_id,
                m.tool_detail,
                m.reasoning,
                m.reasoning_tokens,
                ks,
                ksc,
                ki,
                ksn,
            ],
        )?;
        Ok(())
    }

    pub fn update_message_content(
        &self,
        id: &str,
        content: &str,
        status: Option<MessageStatus>,
    ) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE messages SET content=?1, status=?2 WHERE id=?3;",
            params![content, status.map(status_str), id],
        )?;
        Ok(())
    }

    pub fn delete_message(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM messages WHERE id=?1;", params![id])?;
        Ok(())
    }

    pub fn message_count(&self, conversation_id: &str) -> AppResult<i64> {
        let conn = self.conn.lock().unwrap();
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM messages WHERE conversation_id=?1;",
            params![conversation_id],
            |row| row.get(0),
        )?;
        Ok(n)
    }

    // ---------- 用量 ----------

    pub fn load_usage(&self) -> AppResult<Vec<UsageRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, day, provider_id, provider_name, model_config_id, model_name, prompt_tokens, completion_tokens, estimated FROM usage;",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(UsageRecord {
                id: row.get(0)?,
                day: row.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
                provider_id: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                provider_name: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                model_config_id: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                model_name: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                prompt_tokens: row.get::<_, Option<i64>>(6)?.unwrap_or(0),
                completion_tokens: row.get::<_, Option<i64>>(7)?.unwrap_or(0),
                estimated: row.get::<_, Option<i64>>(8)?.unwrap_or(0) != 0,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn upsert_usage(&self, r: &UsageRecord) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO usage(id, day, provider_id, provider_name, model_config_id, model_name, prompt_tokens, completion_tokens, estimated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9);",
            params![
                r.id,
                r.day,
                r.provider_id,
                r.provider_name,
                r.model_config_id,
                r.model_name,
                r.prompt_tokens,
                r.completion_tokens,
                r.estimated as i64,
            ],
        )?;
        Ok(())
    }

    // ---------- 运行轨迹 ----------

    pub fn save_trace(
        &self,
        id: &str,
        conversation_id: &str,
        started_at: f64,
        finished_at: Option<f64>,
        data: &[u8],
    ) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO traces(id, conversation_id, started_at, finished_at, data) VALUES(?1,?2,?3,?4,?5);",
            params![id, conversation_id, started_at, finished_at, data],
        )?;
        Ok(())
    }

    pub fn trace_data(&self, id: &str) -> AppResult<Option<Vec<u8>>> {
        let conn = self.conn.lock().unwrap();
        let data: Option<Vec<u8>> = conn
            .query_row("SELECT data FROM traces WHERE id=?1;", params![id], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(data)
    }

    /// 每个会话仅保留最近 keep 条轨迹
    pub fn prune_traces(&self, conversation_id: &str, keep: i64) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM traces WHERE conversation_id=?1
               AND id NOT IN (SELECT id FROM traces WHERE conversation_id=?1
                              ORDER BY started_at DESC, rowid DESC LIMIT ?2);",
            params![conversation_id, keep],
        )?;
        Ok(())
    }

    pub fn trace_count(&self, conversation_id: &str) -> AppResult<i64> {
        let conn = self.conn.lock().unwrap();
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM traces WHERE conversation_id=?1;",
            params![conversation_id],
            |row| row.get(0),
        )?;
        Ok(n)
    }

    pub fn has_conversations(&self) -> AppResult<bool> {
        let conn = self.conn.lock().unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM conversations;", [], |row| row.get(0))?;
        Ok(n > 0)
    }

    pub fn has_usage(&self) -> AppResult<bool> {
        let conn = self.conn.lock().unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM usage;", [], |row| row.get(0))?;
        Ok(n > 0)
    }

    // ---------- 工作流运行历史（workflow_runs 表） ----------

    pub fn save_workflow_run(&self, r: &WorkflowRunRow) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO workflow_runs(id, workflow_id, name, started_at, finished_at, status, input_json, steps_json, final_output, artifacts_json, graph_json) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11);",
            params![
                r.id, r.workflow_id, r.name, r.started_at, r.finished_at, r.status,
                r.input_json, r.steps_json, r.final_output, r.artifacts_json, r.graph_json
            ],
        )?;
        Ok(())
    }

    pub fn load_workflow_runs(&self, limit: i64) -> AppResult<Vec<WorkflowRunRow>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, workflow_id, name, started_at, finished_at, status, input_json, steps_json, final_output, artifacts_json, graph_json FROM workflow_runs ORDER BY started_at DESC LIMIT ?1;",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(WorkflowRunRow {
                id: row.get(0)?,
                workflow_id: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                name: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                started_at: row.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                finished_at: row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                status: row.get::<_, Option<String>>(5)?.unwrap_or_else(|| "done".into()),
                input_json: row.get::<_, Option<String>>(6)?.unwrap_or_else(|| "{}".into()),
                steps_json: row.get::<_, Option<String>>(7)?.unwrap_or_else(|| "[]".into()),
                final_output: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
                artifacts_json: row.get::<_, Option<String>>(9)?.unwrap_or_else(|| "[]".into()),
                graph_json: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn delete_workflow_run(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM workflow_runs WHERE id=?1;", params![id])?;
        Ok(())
    }

    pub fn clear_workflow_runs(&self) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM workflow_runs;", [])?;
        Ok(())
    }

    pub fn workflow_runs_count(&self) -> AppResult<i64> {
        let conn = self.conn.lock().unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM workflow_runs;", [], |row| row.get(0))?;
        Ok(n)
    }
}

/// workflow_runs 表行。
#[derive(Debug, Clone)]
pub struct WorkflowRunRow {
    pub id: String,
    pub workflow_id: String,
    pub name: String,
    pub started_at: f64,
    pub finished_at: f64,
    pub status: String,
    pub input_json: String,
    pub steps_json: String,
    pub final_output: String,
    pub artifacts_json: String,
    pub graph_json: String,
}

fn load_messages(conn: &Connection, conversation_id: &str) -> AppResult<Vec<Message>> {
    let mut stmt = conn.prepare(
        "SELECT id, role, content, tool_calls, tool_call_id, name, created_at, image_local_path, image_width, image_height, status, duration, derived_from_message_id, derivation, trace_run_id, tool_detail, reasoning, reasoning_tokens, knowledge_sources, knowledge_scores, knowledge_images, knowledge_source_names FROM messages WHERE conversation_id=?1 ORDER BY ord;",
    )?;
    let rows = stmt.query_map(params![conversation_id], |row| {
        Ok(Message {
            id: row.get(0)?,
            role: match row.get::<_, Option<String>>(1)?.as_deref() {
                Some("system") => MessageRole::System,
                Some("user") => MessageRole::User,
                Some("tool") => MessageRole::Tool,
                _ => MessageRole::Assistant,
            },
            content: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            tool_calls: row
                .get::<_, Option<Vec<u8>>>(3)?
                .and_then(|b| serde_json::from_slice(&b).ok()),
            tool_call_id: row.get(4)?,
            name: row.get(5)?,
            created_at: row.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
            image_local_path: row.get(7)?,
            image_width: row.get(8)?,
            image_height: row.get(9)?,
            status: row.get::<_, Option<String>>(10)?.and_then(|s| match s.as_str() {
                "done" => Some(MessageStatus::Done),
                "generating" => Some(MessageStatus::Generating),
                "failed" => Some(MessageStatus::Failed),
                _ => None,
            }),
            duration: row.get(11)?,
            derived_from_message_id: row.get(12)?,
            derivation: row.get::<_, Option<String>>(13)?.and_then(|s| match s.as_str() {
                "edit" => Some(DerivationKind::Edit),
                "reask" => Some(DerivationKind::Reask),
                _ => None,
            }),
            trace_run_id: row.get(14)?,
            tool_detail: row.get(15)?,
            reasoning: row.get(16)?,
            reasoning_tokens: row.get(17)?,
            knowledge_sources: row
                .get::<_, Option<Vec<u8>>>(18)?
                .and_then(|b| serde_json::from_slice(&b).ok()),
            knowledge_scores: row
                .get::<_, Option<Vec<u8>>>(19)?
                .and_then(|b| serde_json::from_slice(&b).ok()),
            knowledge_images: row
                .get::<_, Option<Vec<u8>>>(20)?
                .and_then(|b| serde_json::from_slice(&b).ok()),
            knowledge_source_names: row
                .get::<_, Option<Vec<u8>>>(21)?
                .and_then(|b| serde_json::from_slice(&b).ok()),
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn ensure_column(conn: &Connection, table: &str, column: &str, def: &str) -> AppResult<()> {
    let mut exists = false;
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table});"))?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    for name in rows {
        if name? == column {
            exists = true;
            break;
        }
    }
    if !exists {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {def};"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::models::{Message, MessageRole};

    fn temp_db() -> VerbaDb {
        let mut p = std::env::temp_dir();
        p.push(format!("verba-test-{}.sqlite", uuid::Uuid::new_v4()));
        VerbaDb::open(&p).unwrap()
    }

    #[test]
    fn conversation_and_message_roundtrip() {
        let db = temp_db();
        let mut conv = Conversation::new("model-1".into());
        conv.title = "测试".into();
        db.upsert_conversation(&conv).unwrap();

        let msg = Message::new(MessageRole::User, "你好");
        db.upsert_message(&msg, &conv.id, 0).unwrap();
        let asst = Message::new(MessageRole::Assistant, "世界");
        db.upsert_message(&asst, &conv.id, 1).unwrap();

        let loaded = db.load_conversations().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title, "测试");
        assert_eq!(loaded[0].messages.len(), 2);
        assert_eq!(loaded[0].messages[0].content, "你好");
        assert_eq!(loaded[0].messages[1].role, MessageRole::Assistant);
    }

    /// 兼容性验证：读取旧版真实数据库（需设置 VERBA_DB 环境变量）。
    #[test]
    #[ignore]
    fn inspect_real_db() {
        let path = std::env::var("VERBA_DB").expect("需设置 VERBA_DB");
        let db = VerbaDb::open(std::path::Path::new(&path)).unwrap();
        let convs = db.load_conversations().unwrap();
        let msgs: usize = convs.iter().map(|c| c.messages.len()).sum();
        println!("conversations={} messages={msgs}", convs.len());
        assert!(!convs.is_empty());
        let _ = db.load_usage().unwrap();
    }

    #[test]
    fn kv_roundtrip() {
        let db = temp_db();
        db.kv_set("demo", Some(b"hello")).unwrap();
        assert_eq!(db.kv_get("demo").unwrap().unwrap(), b"hello".to_vec());
        db.kv_set("demo", Some(b"world")).unwrap();
        assert_eq!(db.kv_get("demo").unwrap().unwrap(), b"world".to_vec());
    }

    #[test]
    fn usage_roundtrip() {
        let db = temp_db();
        let r = UsageRecord {
            id: uuid::Uuid::new_v4().to_string(),
            day: 0.0,
            provider_id: "p".into(),
            provider_name: "P".into(),
            model_config_id: "m".into(),
            model_name: "M".into(),
            prompt_tokens: 10,
            completion_tokens: 20,
            estimated: false,
        };
        db.upsert_usage(&r).unwrap();
        let all = db.load_usage().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].prompt_tokens, 10);
        assert!(db.has_usage().unwrap());
    }
}

fn kind_str(k: ConversationKind) -> &'static str {
    match k {
        ConversationKind::Chat => "chat",
        ConversationKind::Image => "image",
    }
}
fn role_str(r: MessageRole) -> &'static str {
    match r {
        MessageRole::System => "system",
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::Tool => "tool",
    }
}
fn status_str(s: MessageStatus) -> &'static str {
    match s {
        MessageStatus::Done => "done",
        MessageStatus::Generating => "generating",
        MessageStatus::Failed => "failed",
    }
}
fn derivation_str(d: DerivationKind) -> &'static str {
    match d {
        DerivationKind::Edit => "edit",
        DerivationKind::Reask => "reask",
    }
}
