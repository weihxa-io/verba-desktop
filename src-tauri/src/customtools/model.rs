//! 自定义工具模型。移植自 CustomTool.swift。

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum CustomToolKind {
    Http,
    Shell,
}
impl Default for CustomToolKind {
    fn default() -> Self {
        CustomToolKind::Http
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum CustomWorkingDirMode {
    FollowWorkspace,
    Fixed,
    Home,
}
impl Default for CustomWorkingDirMode {
    fn default() -> Self {
        CustomWorkingDirMode::FollowWorkspace
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CustomTool {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub kind: CustomToolKind,
    #[serde(default = "default_schema")]
    pub parameters_schema: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_method")]
    pub method: String,
    #[serde(default)]
    pub url_template: String,
    #[serde(default)]
    pub headers: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub body_template: String,
    #[serde(default)]
    pub response_path: String,
    #[serde(default = "default_limit")]
    pub response_limit: i64,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args_template: Vec<String>,
    #[serde(default)]
    pub working_dir_mode: CustomWorkingDirMode,
    #[serde(default)]
    pub fixed_working_dir: String,
    #[serde(default)]
    pub use_shell: bool,
    #[serde(default = "default_timeout")]
    pub timeout: i64,
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn default_true() -> bool {
    true
}
fn default_method() -> String {
    "GET".to_string()
}
fn default_schema() -> String {
    "{\n  \"type\": \"object\",\n  \"properties\": {}\n}".to_string()
}
fn default_limit() -> i64 {
    8000
}
fn default_timeout() -> i64 {
    60
}

impl CustomTool {
    pub fn exposed_name(&self) -> String {
        format!("custom__{}", sanitized_name(&self.name))
    }
}

pub fn sanitized_name(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
            out.push(c);
        } else if c == ' ' || c == '-' {
            out.push('_');
        }
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    let out = if out.is_empty() { "tool".to_string() } else { out };
    out.chars().take(40).collect()
}
