//! 核心领域模型。字段 JSON 命名与旧版 Swift Codable 保持一致（camelCase），
//! 时间统一以 ISO8601 字符串序列化、并容错读取 ISO/数字。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::util::time::{de_iso, ser_iso};

fn now() -> f64 {
    crate::util::time::now_epoch()
}
fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn def_true() -> bool {
    true
}

// ---------- 枚举 ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
}
impl Default for MessageRole {
    fn default() -> Self {
        MessageRole::Assistant
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum MessageStatus {
    Done,
    Generating,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum DerivationKind {
    Edit,
    Reask,
}
impl DerivationKind {
    pub fn display_name(self) -> &'static str {
        match self {
            DerivationKind::Edit => "编辑",
            DerivationKind::Reask => "重新回答",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ConversationKind {
    Chat,
    Image,
}
impl Default for ConversationKind {
    fn default() -> Self {
        ConversationKind::Chat
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    Chat,
    Image,
    Embedding,
}
impl Default for ModelKind {
    fn default() -> Self {
        ModelKind::Chat
    }
}

// ---------- 工具调用 ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

// ---------- 服务商 / 模型 ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "baseURL", default)]
    pub base_url: String,
    #[serde(default)]
    pub keychain_account: String,
    #[specta(type = String)]
    #[serde(default = "now", serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub created_at: f64,
}

impl Provider {
    pub fn new(name: String, base_url: String) -> Self {
        let id = new_uuid();
        Self {
            keychain_account: format!("provider.{id}"),
            id,
            name,
            base_url,
            created_at: now(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfig {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(rename = "providerID", default)]
    pub provider_id: String,
    #[serde(rename = "modelID", default)]
    pub model_id: String,
    #[serde(default)]
    pub kind: ModelKind,
    #[serde(default = "def_true")]
    pub supports_tools: bool,
    #[specta(type = String)]
    #[serde(default = "now", serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub created_at: f64,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub top_p: Option<f64>,
    #[serde(default)]
    pub max_tokens: Option<i64>,
    #[serde(default = "def_max_ctx")]
    pub max_context_characters: i64,
    #[serde(default)]
    pub settings_initialized: bool,
    /// 是否支持图片输入（多模态）
    #[serde(default)]
    pub supports_vision: bool,
    /// 图片模型默认尺寸（如 "1024x1024"）
    #[serde(default)]
    pub image_size: Option<String>,
}

fn def_max_ctx() -> i64 {
    8000
}

// ---------- 消息 / 会话 ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default)]
    pub role: MessageRole,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(rename = "toolCallID", default)]
    pub tool_call_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[specta(type = String)]
    #[serde(default = "now", serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub created_at: f64,
    #[serde(default)]
    pub image_local_path: Option<String>,
    #[serde(default)]
    pub image_width: Option<i64>,
    #[serde(default)]
    pub image_height: Option<i64>,
    #[serde(default)]
    pub status: Option<MessageStatus>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(rename = "derivedFromMessageID", default)]
    pub derived_from_message_id: Option<String>,
    #[serde(default)]
    pub derivation: Option<DerivationKind>,
    #[serde(rename = "traceRunID", default)]
    pub trace_run_id: Option<String>,
    #[serde(default)]
    pub tool_detail: Option<String>,
    #[serde(default)]
    pub reasoning: Option<String>,
    #[serde(default)]
    pub reasoning_tokens: Option<i64>,
    #[serde(default)]
    pub knowledge_sources: Option<Vec<String>>,
    #[serde(default)]
    pub knowledge_scores: Option<Vec<f32>>,
    #[serde(default)]
    pub knowledge_images: Option<Vec<String>>,
    #[serde(default)]
    pub knowledge_source_names: Option<Vec<String>>,
}

impl Message {
    pub fn new(role: MessageRole, content: impl Into<String>) -> Self {
        Self {
            id: new_uuid(),
            role,
            content: content.into(),
            tool_calls: None,
            tool_call_id: None,
            name: None,
            created_at: now(),
            image_local_path: None,
            image_width: None,
            image_height: None,
            status: None,
            duration: None,
            derived_from_message_id: None,
            derivation: None,
            trace_run_id: None,
            tool_detail: None,
            reasoning: None,
            reasoning_tokens: None,
            knowledge_sources: None,
            knowledge_scores: None,
            knowledge_images: None,
            knowledge_source_names: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default = "def_title")]
    pub title: String,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub kind: ConversationKind,
    #[serde(rename = "modelConfigID", default)]
    pub model_config_id: String,
    #[specta(type = String)]
    #[serde(default = "now", serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub created_at: f64,
    #[specta(type = String)]
    #[serde(default = "now", serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub updated_at: f64,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(rename = "summaryCutoffMessageID", default)]
    pub summary_cutoff_message_id: Option<String>,
    #[serde(default)]
    pub agent_mode: bool,
    #[serde(rename = "agentID", default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub workspace_path: Option<String>,
    #[serde(default)]
    pub knowledge_enabled: Option<bool>,
    /// 工作区模式："plan" / "work" / None（None 视为 work）
    #[serde(default)]
    pub workspace_mode: Option<String>,
}

fn def_title() -> String {
    "新对话".to_string()
}

impl Conversation {
    pub fn new(model_config_id: String) -> Self {
        Self {
            id: new_uuid(),
            title: def_title(),
            messages: Vec::new(),
            kind: ConversationKind::Chat,
            model_config_id,
            created_at: now(),
            updated_at: now(),
            summary: None,
            summary_cutoff_message_id: None,
            agent_mode: false,
            agent_id: None,
            workspace_path: None,
            knowledge_enabled: None,
            workspace_mode: None,
        }
    }
}

// ---------- 用量 ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UsageRecord {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[specta(type = String)]
    #[serde(default = "now", serialize_with = "ser_iso", deserialize_with = "de_iso")]
    pub day: f64,
    #[serde(rename = "providerID", default)]
    pub provider_id: String,
    #[serde(default)]
    pub provider_name: String,
    #[serde(rename = "modelConfigID", default)]
    pub model_config_id: String,
    #[serde(default)]
    pub model_name: String,
    #[serde(default)]
    pub prompt_tokens: i64,
    #[serde(default)]
    pub completion_tokens: i64,
    #[serde(default)]
    pub estimated: bool,
}
