//! MCP 配置与命名。移植自 MCPServerConfig.swift。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum McpTransport {
    Stdio,
    Http,
}
impl Default for McpTransport {
    fn default() -> Self {
        McpTransport::Stdio
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct McpServerConfig {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub transport: McpTransport,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn default_true() -> bool {
    true
}

impl McpServerConfig {
    pub fn slug(&self) -> String {
        let mut out = String::new();
        for c in self.name.to_lowercase().chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                out.push(c);
            } else if c == ' ' || c == '-' || c == '_' {
                out.push('-');
            }
        }
        while out.contains("--") {
            out = out.replace("--", "-");
        }
        let out = out.trim_matches('-').to_string();
        if out.is_empty() {
            format!("srv-{:08x}", stable_hash(&self.name))
        } else {
            out.chars().take(24).collect()
        }
    }
}

fn stable_hash(s: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for byte in s.bytes() {
        hash = (hash ^ byte as u32).wrapping_mul(16_777_619);
    }
    hash
}

pub fn exposed_name(server: &McpServerConfig, tool: &str) -> String {
    format!("mcp__{}__{}", server.slug(), tool)
}

pub fn is_mcp_tool(name: &str) -> bool {
    name.starts_with("mcp__")
}
