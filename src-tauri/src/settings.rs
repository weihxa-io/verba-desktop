//! 全局设置（工具开关、审批策略、工作区开关、语言等），持久化到 kv "settings"。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::store::db::VerbaDb;
use crate::store::kv;
use crate::tools::builtin::{Builtin, ToolPolicy};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub language_english: bool,
    /// system | zh | en
    pub language_mode: String,
    pub notifications_enabled: bool,
    pub max_concurrent_workflows: i64,
    pub tool_enabled: HashMap<String, bool>,
    pub tool_policy: HashMap<String, ToolPolicy>,
    pub tools_max_loops: i64,
    pub web_search_enabled: bool,
    pub workspace_allow_write: bool,
    pub workspace_allow_shell: bool,
    pub recent_workspace_paths: Vec<String>,
    pub customtools_enabled: bool,
    pub customtools_allow_shell: bool,
    pub mcp_enabled: bool,
    pub summary_model_id: Option<String>,
    pub search_result_count: i64,
    pub search_trigger_mode: String,
    pub command_configs: HashMap<String, crate::workspace::commands::WorkspaceCommandConfig>,
    pub rag_enabled: bool,
    pub rag_embedding_model_id: Option<String>,
    pub rag_ocr_images: bool,
    pub rag_min_score: f64,
    pub theme_accent: String,
    pub theme_mode: String,
    /// 默认图片模型 id（空=未配置）
    pub image_model_id: Option<String>,
    /// 图片生成 / 并行迭代的并发上限（1–8，默认 3）
    pub tools_parallel_limit: i64,
    /// 运行视图是否跟随当前节点居中
    pub workflow_follow_running: bool,
    /// 计划/工作模式切换快捷键
    pub workspace_mode_shortcut_key: String,
    pub workspace_mode_shortcut_mods: Vec<String>,
    pub workspace_mode_shortcut_disabled: bool,
    /// 护栏总开关
    pub guardrails_enabled: bool,
    /// LLM 请求空闲超时（秒）
    pub llm_idle_timeout_secs: u64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language_english: false,
            language_mode: "system".to_string(),
            notifications_enabled: true,
            max_concurrent_workflows: 3,
            tool_enabled: HashMap::new(),
            tool_policy: HashMap::new(),
            tools_max_loops: 4,
            web_search_enabled: true,
            workspace_allow_write: true,
            workspace_allow_shell: false,
            recent_workspace_paths: Vec::new(),
            customtools_enabled: true,
            customtools_allow_shell: false,
            mcp_enabled: false,
            summary_model_id: None,
            search_result_count: 5,
            search_trigger_mode: "auto".to_string(),
            command_configs: HashMap::new(),
            rag_enabled: false,
            rag_embedding_model_id: None,
            rag_ocr_images: true,
            rag_min_score: 0.5,
            theme_accent: "indigo".to_string(),
            theme_mode: "system".to_string(),
            image_model_id: None,
            tools_parallel_limit: 3,
            workflow_follow_running: true,
            workspace_mode_shortcut_key: "p".to_string(),
            workspace_mode_shortcut_mods: vec!["cmd".to_string(), "shift".to_string()],
            workspace_mode_shortcut_disabled: false,
            guardrails_enabled: true,
            llm_idle_timeout_secs: 180,
        }
    }
}

impl AppSettings {
    pub fn load(db: &VerbaDb) -> Self {
        let legacy = std::path::PathBuf::new();
        kv::load::<AppSettings>(db, "settings", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn save(&self, db: &VerbaDb) -> AppResult<()> {
        kv::save(db, self, "settings")
    }

    pub fn is_tool_enabled(&self, tool: Builtin) -> bool {
        self.tool_enabled
            .get(tool.name())
            .copied()
            .unwrap_or_else(|| tool.enabled_by_default())
    }

    pub fn policy(&self, tool: Builtin) -> ToolPolicy {
        self.tool_policy
            .get(tool.name())
            .copied()
            .unwrap_or_else(|| tool.default_policy())
    }

    pub fn max_loops(&self) -> i64 {
        self.tools_max_loops.clamp(1, 50)
    }

    /// 图片生成 / 并行迭代的并发上限。
    pub fn parallel_limit(&self) -> i64 {
        self.tools_parallel_limit.clamp(1, 8)
    }

    /// 按语言模式解析是否使用英文（system 时取系统语言）。
    pub fn effective_english(&self) -> bool {
        match self.language_mode.as_str() {
            "en" => true,
            "zh" => false,
            _ => system_is_english(),
        }
    }
}

/// 系统语言是否为英文（en 开头视为英文，否则中文）。
pub fn system_is_english() -> bool {
    sys_locale::get_locale()
        .map(|l| l.to_ascii_lowercase().starts_with("en"))
        .unwrap_or(false)
}
