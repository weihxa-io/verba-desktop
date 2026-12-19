//! 自定义工具仓库：持久化、暴露给模型、执行 HTTP / 本地命令。

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde_json::Value;

use crate::customtools::exec;
use crate::customtools::model::{CustomTool, CustomToolKind};
use crate::customtools::secret;
use crate::error::AppResult;
use crate::i18n::t;
use crate::progress::Reporter;
use crate::store::db::VerbaDb;
use crate::store::kv;
use crate::tools::context::ToolContext;

pub struct CustomToolStore {
    db: Arc<VerbaDb>,
    data_dir: PathBuf,
    pub tools: Vec<CustomTool>,
}

impl CustomToolStore {
    pub fn new(db: Arc<VerbaDb>, data_dir: PathBuf) -> Self {
        let legacy = data_dir.join("customtools.json");
        let tools = kv::load::<Vec<CustomTool>>(&db, "customtools", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default();
        Self {
            db,
            data_dir,
            tools,
        }
    }

    fn save(&self) -> AppResult<()> {
        let _ = &self.data_dir;
        kv::save(&self.db, &self.tools, "customtools")
    }

    pub fn find(&self, exposed: &str) -> Option<&CustomTool> {
        self.tools.iter().find(|t| t.exposed_name() == exposed)
    }

    pub fn is_custom(&self, exposed: &str) -> bool {
        self.find(exposed).is_some()
    }

    /// 供模型使用的工具定义。
    pub fn definitions(&self, is_enabled: bool, allow_shell: bool) -> Vec<Value> {
        if !is_enabled {
            return Vec::new();
        }
        self.tools
            .iter()
            .filter(|t| t.enabled && (t.kind == CustomToolKind::Http || allow_shell))
            .map(|tool| {
                let schema: Value = serde_json::from_str(&tool.parameters_schema)
                    .unwrap_or_else(|_| serde_json::json!({"type":"object","properties":{}}));
                let desc = if tool.description.is_empty() {
                    tool.name.clone()
                } else {
                    tool.description.clone()
                };
                serde_json::json!({
                    "type": "function",
                    "function": { "name": tool.exposed_name(), "description": desc, "parameters": schema }
                })
            })
            .collect()
    }

    pub async fn call(
        &self,
        exposed: &str,
        arguments_json: &str,
        context: &ToolContext,
        reporter: &Reporter,
        cancel: Arc<AtomicBool>,
        is_enabled: bool,
        allow_shell: bool,
    ) -> String {
        let Some(tool) = self.find(exposed).cloned() else {
            return format!("{}：{}", t("未找到自定义工具", "Custom tool not found"), exposed);
        };
        if !tool.enabled {
            return format!("{}《{}》。", t("自定义工具已停用", "Custom tool disabled"), tool.name);
        }
        let args = match serde_json::from_str::<Value>(arguments_json) {
            Ok(Value::Object(map)) => map,
            _ => serde_json::Map::new(),
        };
        let db = self.db.clone();
        let secret_lookup = move |name: &str| secret::value(name);
        let _ = db;
        match tool.kind {
            CustomToolKind::Http => {
                if !is_enabled {
                    return t("HTTP 自定义工具未启用。", "HTTP custom tools are disabled.").to_string();
                }
                exec::run_http(&tool, &args, context, &secret_lookup).await
            }
            CustomToolKind::Shell => {
                if !allow_shell {
                    return t("本地命令工具未启用（可在「工具」中开启）。", "Local command tools are disabled.").to_string();
                }
                exec::run_shell(&tool, &args, context, reporter, cancel, &secret_lookup).await
            }
        }
    }

    pub async fn test_http(&self, tool: &CustomTool) -> String {
        let lookup = |name: &str| secret::value(name);
        exec::run_http(tool, &serde_json::Map::new(), &ToolContext::default(), &lookup).await
    }

    pub fn add(&mut self, tool: CustomTool) -> AppResult<()> {
        self.tools.push(tool);
        self.save()
    }
    pub fn update(&mut self, tool: CustomTool) -> AppResult<()> {
        if let Some(i) = self.tools.iter().position(|t| t.id == tool.id) {
            self.tools[i] = tool;
        }
        self.save()
    }
    pub fn remove(&mut self, id: &str) -> AppResult<()> {
        self.tools.retain(|t| t.id != id);
        self.save()
    }
}
