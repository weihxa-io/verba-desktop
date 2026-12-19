//! MCP Streamable HTTP 客户端：POST JSON-RPC，响应为 JSON 或 SSE。

use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::mcp::model::McpServerConfig;
use crate::mcp::stdio::{parse_tools, render_result, RemoteTool};

pub struct McpHttpClient {
    config: McpServerConfig,
    session_id: Mutex<Option<String>>,
    next_id: i64,
    pub running: bool,
}

impl McpHttpClient {
    pub fn new(config: McpServerConfig) -> Self {
        Self {
            config,
            session_id: Mutex::new(None),
            next_id: 1,
            running: false,
        }
    }

    pub async fn start(&mut self) -> Result<(), String> {
        self.request(
            "initialize",
            Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "Verba", "version": "1.0" }
            })),
        )
        .await?;
        self.notify("notifications/initialized").await?;
        self.running = true;
        Ok(())
    }

    pub async fn list_tools(&mut self) -> Result<Vec<RemoteTool>, String> {
        let result = self.request("tools/list", None).await?;
        Ok(parse_tools(&result))
    }

    pub async fn call_tool(&mut self, name: &str, arguments: Value) -> Result<String, String> {
        let result = self
            .request("tools/call", Some(json!({ "name": name, "arguments": arguments })))
            .await?;
        Ok(render_result(&result))
    }

    async fn request(&mut self, method: &str, params: Option<Value>) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let mut msg = json!({ "jsonrpc": "2.0", "id": id, "method": method });
        if let Some(p) = params {
            msg["params"] = p;
        }
        let text = self.post(&msg).await?;
        let obj = first_response(&text, id).ok_or_else(|| "未收到匹配的响应".to_string())?;
        if let Some(err) = obj.get("error") {
            let message = err.get("message").and_then(|m| m.as_str()).unwrap_or("未知错误");
            return Err(message.to_string());
        }
        Ok(obj.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn notify(&mut self, method: &str) -> Result<(), String> {
        let msg = json!({ "jsonrpc": "2.0", "method": method });
        let _ = self.post(&msg).await?;
        Ok(())
    }

    async fn post(&self, body: &Value) -> Result<String, String> {
        if self.config.url.is_empty() {
            return Err(format!("URL 无效：{}", self.config.url));
        }
        let client = crate::platform::proxy::client_builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        let mut req = client
            .post(&self.config.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        for (k, v) in &self.config.headers {
            req = req.header(k, v);
        }
        if let Some(sid) = self.session_id.lock().await.clone() {
            req = req.header("Mcp-Session-Id", sid);
        }
        let resp = req.json(body).send().await.map_err(|e| e.to_string())?;
        if let Some(new_sid) = resp.headers().get("Mcp-Session-Id") {
            if let Ok(s) = new_sid.to_str() {
                *self.session_id.lock().await = Some(s.to_string());
            }
        }
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("HTTP {}：{}", status.as_u16(), &text.chars().take(200).collect::<String>()));
        }
        Ok(text)
    }

    pub fn stop(&mut self) {
        self.running = false;
    }
}

fn first_response(text: &str, id: i64) -> Option<Value> {
    let candidates = json_objects(text);
    for obj in &candidates {
        if obj.get("id").and_then(|v| v.as_i64()) == Some(id) {
            return Some(obj.clone());
        }
    }
    candidates.into_iter().next()
}

fn json_objects(text: &str) -> Vec<Value> {
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        if value.is_object() {
            return vec![value];
        }
    }
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(payload) = line.strip_prefix("data:") {
            let payload = payload.trim();
            if !payload.is_empty() {
                if let Ok(v) = serde_json::from_str::<Value>(payload) {
                    if v.is_object() {
                        out.push(v);
                    }
                }
            }
        }
    }
    out
}
