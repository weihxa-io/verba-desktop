//! 工具执行上下文：会话工作区根目录、全局开关，以及当前运行环境（供子代理/工作流复用）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::i18n::t;

/// 一次运行的模型/服务商环境，供 delegate 子代理与 run_workflow 复用。
#[derive(Debug, Clone)]
pub struct RunEnv {
    pub endpoint: String,
    pub api_key: String,
    pub model_id: String,
    pub model_config_id: String,
    pub provider_id: String,
    pub provider_name: String,
    pub max_loops: i64,
    /// 是否处于子代理内部（禁止再次委派，避免无限递归）
    pub is_sub: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ToolContext {
    pub workspace_root: Option<PathBuf>,
    pub allow_write: bool,
    pub allow_shell: bool,
    pub run: Option<Arc<RunEnv>>,
}

impl ToolContext {
    pub fn require_root(&self) -> Result<&Path, String> {
        self.workspace_root.as_deref().ok_or_else(|| {
            t(
                "尚未选择工作区。请先在输入栏选择要操作的文件夹。",
                "No workspace selected. Choose a folder first.",
            )
            .to_string()
        })
    }
}
