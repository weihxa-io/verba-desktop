//! MCP stdio 客户端：JSON-RPC 2.0 over 子进程标准输入输出。

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex};

use crate::mcp::model::McpServerConfig;

type Pending = Arc<Mutex<HashMap<i64, oneshot::Sender<Result<Value, String>>>>>;

pub struct McpStdioClient {
    child: Child,
    stdin: ChildStdin,
    pending: Pending,
    next_id: i64,
    pub running: bool,
}

pub struct RemoteTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

impl McpStdioClient {
    pub async fn start(config: &McpServerConfig) -> Result<Self, String> {
        // Windows：绝对路径（含盘符/反斜杠）直接 spawn；npx/uvx 等是 .cmd shim，必须经 cmd /C 包装。
        // Unix：绝对路径直接 spawn，其余经 /usr/bin/env 解析。
        let is_absolute = config.command.starts_with('/')
            || config.command.contains('\\')
            || (config.command.len() >= 2 && config.command.as_bytes()[1] == b':');
        #[cfg(windows)]
        let mut cmd = {
            let mut c = if is_absolute {
                Command::new(&config.command)
            } else {
                let mut c = Command::new("cmd");
                c.arg("/C").arg(&config.command);
                c
            };
            c.args(&config.args);
            c
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = if is_absolute {
                Command::new(&config.command)
            } else {
                let mut c = Command::new("/usr/bin/env");
                c.arg(&config.command);
                c
            };
            c.args(&config.args);
            c
        };
        for (k, v) in &config.env {
            cmd.env(k, v);
        }
        crate::platform::no_window(&mut cmd);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| format!("MCP 启动失败：{e}"))?;
        let stdin = child.stdin.take().ok_or("MCP stdin 不可用")?;
        let stdout = child.stdout.take().ok_or("MCP stdout 不可用")?;
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::debug!(target: "mcp", "{}", line);
                }
            });
        }

        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let pending_reader = pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(value) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let Some(id) = value.get("id").and_then(|v| v.as_i64()) else {
                    continue;
                };
                let sender = pending_reader.lock().await.remove(&id);
                if let Some(tx) = sender {
                    if let Some(err) = value.get("error") {
                        let message = err
                            .get("message")
                            .and_then(|m| m.as_str())
                            .unwrap_or("未知错误");
                        let _ = tx.send(Err(message.to_string()));
                    } else {
                        let _ = tx.send(Ok(value.get("result").cloned().unwrap_or(Value::Null)));
                    }
                }
            }
        });

        let mut client = Self {
            child,
            stdin,
            pending,
            next_id: 1,
            running: true,
        };
        client.initialize().await?;
        Ok(client)
    }

    async fn initialize(&mut self) -> Result<(), String> {
        self.request(
            "initialize",
            Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "Verba", "version": "1.0" }
            })),
        )
        .await?;
        self.notify("notifications/initialized", None).await?;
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
        if !self.running {
            return Err("MCP 服务器未启动".to_string());
        }
        let id = self.next_id;
        self.next_id += 1;
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);

        let mut msg = json!({ "jsonrpc": "2.0", "id": id, "method": method });
        if let Some(p) = params {
            msg["params"] = p;
        }
        let mut line = serde_json::to_string(&msg).map_err(|e| e.to_string())?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        self.stdin.flush().await.map_err(|e| e.to_string())?;

        match tokio::time::timeout(std::time::Duration::from_secs(30), rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("MCP 连接中断".to_string()),
            Err(_) => Err("MCP 请求超时".to_string()),
        }
    }

    async fn notify(&mut self, method: &str, params: Option<Value>) -> Result<(), String> {
        let mut msg = json!({ "jsonrpc": "2.0", "method": method });
        if let Some(p) = params {
            msg["params"] = p;
        }
        let mut line = serde_json::to_string(&msg).map_err(|e| e.to_string())?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        self.stdin.flush().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn stop(&mut self) {
        self.running = false;
        let _ = self.child.start_kill();
    }
}

pub fn parse_tools(result: &Value) -> Vec<RemoteTool> {
    let mut out = Vec::new();
    if let Some(arr) = result.get("tools").and_then(|t| t.as_array()) {
        for t in arr {
            let Some(name) = t.get("name").and_then(|n| n.as_str()) else {
                continue;
            };
            let description = t
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .to_string();
            let input_schema = t
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| json!({"type":"object","properties":{}}));
            out.push(RemoteTool {
                name: name.to_string(),
                description,
                input_schema,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::model::{McpServerConfig, McpTransport};

    #[test]
    #[ignore]
    fn real_mcp_stdio() {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/mock_mcp.py");
        let config = McpServerConfig {
            id: "t".into(),
            name: "mock".into(),
            transport: McpTransport::Stdio,
            command: "python3".into(),
            args: vec![script.to_string()],
            env: Default::default(),
            url: String::new(),
            headers: Default::default(),
            enabled: true,
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let mut client = McpStdioClient::start(&config).await.unwrap();
            let tools = client.list_tools().await.unwrap();
            assert_eq!(tools.len(), 1);
            assert_eq!(tools[0].name, "echo");
            let out = client
                .call_tool("echo", serde_json::json!({"text": "hi"}))
                .await
                .unwrap();
            assert_eq!(out, "echo:hi");
            client.stop();
        });
    }
}

pub fn render_result(result: &Value) -> String {
    let Some(content) = result.get("content").and_then(|c| c.as_array()) else {
        return serde_json::to_string(result).unwrap_or_default();
    };
    let mut parts = Vec::new();
    for item in content {
        let ty = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if ty == "text" {
            if let Some(text) = item.get("text").and_then(|t| t.as_str()) {
                parts.push(text.to_string());
            }
        } else {
            parts.push(format!("[{ty}]"));
        }
    }
    let is_error = result.get("isError").and_then(|e| e.as_bool()).unwrap_or(false);
    let text = parts.join("\n").trim().to_string();
    let prefix = if is_error { "MCP 工具返回错误：\n" } else { "" };
    let text = if text.is_empty() { "(空)".to_string() } else { text };
    format!("{prefix}{text}")
}
