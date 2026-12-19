//! MCP 服务器管理：连接、拉取工具、转发调用。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::error::AppResult;
use crate::i18n::t;
use crate::mcp::http::McpHttpClient;
use crate::mcp::model::{exposed_name, is_mcp_tool, McpServerConfig, McpTransport};
use crate::mcp::stdio::McpStdioClient;
use crate::store::db::VerbaDb;
use crate::store::kv;

enum ClientKind {
    Stdio(McpStdioClient),
    Http(McpHttpClient),
}

impl ClientKind {
    async fn list_tools(&mut self) -> Result<Vec<crate::mcp::stdio::RemoteTool>, String> {
        match self {
            ClientKind::Stdio(c) => c.list_tools().await,
            ClientKind::Http(c) => c.list_tools().await,
        }
    }
    async fn call_tool(&mut self, name: &str, arguments: Value) -> Result<String, String> {
        match self {
            ClientKind::Stdio(c) => c.call_tool(name, arguments).await,
            ClientKind::Http(c) => c.call_tool(name, arguments).await,
        }
    }
    fn stop(&mut self) {
        match self {
            ClientKind::Stdio(c) => c.stop(),
            ClientKind::Http(c) => c.stop(),
        }
    }
    fn running(&self) -> bool {
        match self {
            ClientKind::Stdio(c) => c.running,
            ClientKind::Http(c) => c.running,
        }
    }
}

#[derive(Clone)]
pub struct ExposedTool {
    pub exposed_name: String,
    pub server_id: String,
    pub server_name: String,
    pub tool_name: String,
    pub description: String,
    pub definition: Value,
}

pub struct McpManager {
    db: Arc<VerbaDb>,
    data_dir: PathBuf,
    pub servers: Vec<McpServerConfig>,
    pub tools: Vec<ExposedTool>,
    pub statuses: HashMap<String, String>,
    clients: HashMap<String, ClientKind>,
}

impl McpManager {
    pub fn new(db: Arc<VerbaDb>, data_dir: PathBuf) -> Self {
        let legacy = data_dir.join("mcp.json");
        let servers = kv::load::<Vec<McpServerConfig>>(&db, "mcp", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default();
        Self {
            db,
            data_dir,
            servers,
            tools: Vec::new(),
            statuses: HashMap::new(),
            clients: HashMap::new(),
        }
    }

    pub fn save(&self) -> AppResult<()> {
        let _ = &self.data_dir;
        kv::save(&self.db, &self.servers, "mcp")
    }

    pub fn definitions(&self, enabled: bool) -> Vec<Value> {
        if !enabled {
            return Vec::new();
        }
        self.tools.iter().map(|t| t.definition.clone()).collect()
    }

    pub fn is_mcp_tool(name: &str) -> bool {
        is_mcp_tool(name)
    }

    pub async fn refresh(&mut self, enabled: bool) {
        if !enabled {
            for (_, c) in self.clients.iter_mut() {
                c.stop();
            }
            self.clients.clear();
            self.tools.clear();
            for s in &self.servers {
                self.statuses.insert(s.id.clone(), t("未启用", "Disabled").to_string());
            }
            return;
        }

        for s in &self.servers {
            if !s.enabled {
                if let Some(c) = self.clients.get_mut(&s.id) {
                    c.stop();
                }
                self.clients.remove(&s.id);
                self.statuses.insert(s.id.clone(), t("已停用", "Stopped").to_string());
            }
        }

        let mut exposed = Vec::new();
        for server in self.servers.clone() {
            if !server.enabled {
                continue;
            }
            match server.transport {
                McpTransport::Stdio if server.command.trim().is_empty() => {
                    self.statuses.insert(server.id.clone(), t("未配置命令", "No command").to_string());
                    continue;
                }
                McpTransport::Http if server.url.trim().is_empty() => {
                    self.statuses.insert(server.id.clone(), t("未配置 URL", "No URL").to_string());
                    continue;
                }
                _ => {}
            }

            let needs_connect = !self
                .clients
                .get(&server.id)
                .map(|c| c.running())
                .unwrap_or(false);
            if needs_connect {
                self.statuses.insert(server.id.clone(), t("连接中…", "Connecting…").to_string());
                let client = match server.transport {
                    McpTransport::Stdio => McpStdioClient::start(&server)
                        .await
                        .map(ClientKind::Stdio),
                    McpTransport::Http => {
                        let mut c = McpHttpClient::new(server.clone());
                        c.start().await.map(|_| ClientKind::Http(c))
                    }
                };
                match client {
                    Ok(c) => {
                        self.clients.insert(server.id.clone(), c);
                    }
                    Err(e) => {
                        self.statuses.insert(server.id.clone(), format!("{}：{}", t("错误", "Error"), e));
                        continue;
                    }
                }
            }

            if let Some(client) = self.clients.get_mut(&server.id) {
                match client.list_tools().await {
                    Ok(remote) => {
                        self.statuses.insert(
                            server.id.clone(),
                            format!("{} · {} {}", t("已连接", "Connected"), remote.len(), t("个工具", "tools")),
                        );
                        for tool in remote {
                            let name = exposed_name(&server, &tool.name);
                            exposed.push(ExposedTool {
                                exposed_name: name.clone(),
                                server_id: server.id.clone(),
                                server_name: server.name.clone(),
                                tool_name: tool.name.clone(),
                                description: tool.description.clone(),
                                definition: json!({
                                    "type": "function",
                                    "function": {
                                        "name": name,
                                        "description": format!("[MCP·{}] {}", server.name, tool.description),
                                        "parameters": tool.input_schema,
                                    }
                                }),
                            });
                        }
                    }
                    Err(e) => {
                        self.statuses.insert(server.id.clone(), format!("{}：{}", t("错误", "Error"), e));
                    }
                }
            }
        }
        self.tools = exposed;
    }

    pub async fn call_tool(&mut self, exposed: &str, arguments_json: &str) -> String {
        let Some(tool) = self.tools.iter().find(|t| t.exposed_name == exposed).cloned() else {
            return format!("{}：{}", t("未知的 MCP 工具", "Unknown MCP tool"), exposed);
        };
        let Some(client) = self.clients.get_mut(&tool.server_id) else {
            return format!("{}《{}》。", t("MCP 服务器未连接", "MCP server not connected"), tool.server_name);
        };
        let arguments: Value = serde_json::from_str(arguments_json).unwrap_or(json!({}));
        match client.call_tool(&tool.tool_name, arguments).await {
            Ok(out) => out,
            Err(e) => format!("{}：{}", t("MCP 调用失败", "MCP call failed"), e),
        }
    }

    pub fn add(&mut self, server: McpServerConfig) -> AppResult<()> {
        self.servers.push(server);
        self.save()
    }
    pub fn update(&mut self, server: McpServerConfig) -> AppResult<()> {
        if let Some(i) = self.servers.iter().position(|s| s.id == server.id) {
            self.servers[i] = server.clone();
        }
        if let Some(c) = self.clients.get_mut(&server.id) {
            c.stop();
        }
        self.clients.remove(&server.id);
        self.save()
    }
    pub fn remove(&mut self, id: &str) -> AppResult<()> {
        if let Some(c) = self.clients.get_mut(id) {
            c.stop();
        }
        self.clients.remove(id);
        self.statuses.remove(id);
        self.servers.retain(|s| s.id != id);
        self.tools.retain(|t| t.server_id != id);
        self.save()
    }
}
