//! 工作流共享类型（图式 DAG）：StepConfig / 输入 / 触发器。
//! 引擎与存储分别见 `runner`、`graph`、`run_store`、`artifacts`、`graph_triggers`。

pub mod artifacts;
pub mod graph;
pub mod graph_triggers;
pub mod run_store;
pub mod runner;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use specta::Type;

/// 节点的 kinds 配置（图节点与步骤共用）。
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct StepConfig {
    pub prompt: String,
    #[serde(rename = "agentID")]
    pub agent_id: Option<String>,
    #[serde(rename = "modelConfigID")]
    pub model_config_id: Option<String>,
    pub tool_name: String,
    pub tool_arguments: String,
    pub template: String,
    pub message: String,
    pub items_expression: String,
    pub item_var: String,
    pub condition: String,
}
impl Default for StepConfig {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            agent_id: None,
            model_config_id: None,
            tool_name: String::new(),
            tool_arguments: String::new(),
            template: String::new(),
            message: String::new(),
            items_expression: String::new(),
            item_var: "item".into(),
            condition: String::new(),
        }
    }
}

/// 工作流输入参数。
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkflowInput {
    #[serde(default = "new_uuid")]
    pub id: String,
    pub key: String,
    pub label: String,
    /// text | longText | filePath | dirPath | select
    pub kind: String,
    pub required: bool,
    pub default_value: String,
    pub options: Vec<String>,
    pub description: String,
}
impl Default for WorkflowInput {
    fn default() -> Self {
        Self {
            id: new_uuid(),
            key: String::new(),
            label: String::new(),
            kind: "text".into(),
            required: true,
            default_value: String::new(),
            options: Vec::new(),
            description: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum WorkflowTriggerMode {
    Off,
    Interval,
    Daily,
    Watch,
}
impl Default for WorkflowTriggerMode {
    fn default() -> Self {
        WorkflowTriggerMode::Off
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkflowTrigger {
    pub mode: WorkflowTriggerMode,
    pub interval_minutes: i64,
    pub daily_hour: i64,
    pub daily_minute: i64,
    pub watch_path: String,
    /// 目录变化时把「最新文件路径」写入的输入键（空 = 不写）
    pub input_key: String,
    /// 触发时预填的输入值（键=值）。
    pub input_values: HashMap<String, String>,
    /// 目录变化：等文件写入稳定多少秒后再触发（0 = 立即）
    pub stable_wait_seconds: i64,
}
impl Default for WorkflowTrigger {
    fn default() -> Self {
        Self {
            mode: WorkflowTriggerMode::Off,
            interval_minutes: 60,
            daily_hour: 9,
            daily_minute: 0,
            watch_path: String::new(),
            input_key: String::new(),
            input_values: HashMap::new(),
            stable_wait_seconds: 1,
        }
    }
}

pub fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
