//! OpenAI 兼容接口的 SSE 客户端：解析 `data:` / `[DONE]` / 心跳，
//! 兼容 reasoning_content / reasoning / thinking，累积工具调用，末尾回 usage。

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use tokio::sync::mpsc;

use crate::error::{AppError, AppResult};
use crate::llm::types::*;
use crate::store::models::ToolCall;

/// SSE 空闲超时（秒）：长时间收不到任何字节视为停滞。可由设置覆盖。
static IDLE_SECS: AtomicU64 = AtomicU64::new(180);

/// 设置 SSE 空闲超时（秒，≥30）。
pub fn set_idle_timeout_secs(secs: u64) {
    IDLE_SECS.store(secs.clamp(30, 1800), Ordering::Relaxed);
}
fn idle_timeout() -> Duration {
    Duration::from_secs(IDLE_SECS.load(Ordering::Relaxed).clamp(30, 1800))
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        crate::platform::proxy::client_builder()
            .connect_timeout(Duration::from_secs(30))
            .build()
            .expect("build reqwest client")
    })
}

/// 发起流式对话请求，返回事件接收端；内部 spawn 任务，支持 drop 取消。
pub fn stream_chat(params: StreamParams) -> mpsc::Receiver<StreamResult> {
    let (tx, rx) = mpsc::channel(256);
    tokio::spawn(async move {
        if let Err(e) = do_stream(params, &tx).await {
            let _ = tx.send(Err(e)).await;
        }
    });
    rx
}

/// 已知不支持 stream_options 的 endpoint 集合（避免每次都多一次往返）。
fn no_usage_endpoints() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

async fn do_stream(params: StreamParams, tx: &mpsc::Sender<StreamResult>) -> AppResult<()> {
    if params.api_key.is_empty() {
        return Err(AppError::msg("未配置 API Key，请在设置中填写并保存"));
    }
    let include_usage = !no_usage_endpoints()
        .lock()
        .unwrap()
        .contains(&params.endpoint);
    tracing::info!(target: "verba_lib::llm", "LLM 请求 model={} msgs={} tools={}",
        params.model, params.messages.len(), params.tools.as_ref().map(|t| t.len()).unwrap_or(0));
    let mut resp = send_request(&params, include_usage).await?;

    // 个别服务商不支持 stream_options：400 且提到该字段时去掉重试一次，并记住
    if resp.status() == reqwest::StatusCode::BAD_REQUEST {
        let body = resp.text().await.unwrap_or_default();
        if body.contains("stream_options") || body.contains("include_usage") {
            tracing::info!(target: "verba_lib::llm", "服务商不支持 stream_options，改无 usage 重试");
            no_usage_endpoints()
                .lock()
                .unwrap()
                .insert(params.endpoint.clone());
            resp = send_request(&params, false).await?;
        } else {
            return Err(AppError::msg(format!("服务器返回错误（HTTP 400）：{body}")));
        }
    }

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let detail = if body.is_empty() {
            String::new()
        } else {
            format!("：{}", truncate(&body, 500))
        };
        return Err(AppError::msg(format!(
            "服务器返回错误（HTTP {}）{}",
            status.as_u16(),
            detail
        )));
    }

    // 兼容「不流式 / 缓冲型」服务商：若响应不是 SSE，整段读回按非流式解析
    let is_sse = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_ascii_lowercase().contains("event-stream"))
        .unwrap_or(false);
    if !is_sse {
        let body = resp.text().await.unwrap_or_default();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) else {
            return Err(AppError::msg(format!(
                "生成失败：响应非流式且无法解析：{}",
                truncate(&body, 300)
            )));
        };
        if let Some(err) = v.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
            return Err(AppError::msg(format!("服务器返回错误：{err}")));
        }
        let msg = v.pointer("/choices/0/message");
        if let Some(content) = msg.and_then(|m| m.get("content")).and_then(|c| c.as_str()) {
            if !content.is_empty() {
                let _ = tx.send(Ok(StreamEvent::Content(content.to_string()))).await;
            }
        }
        if let Some(calls) = msg.and_then(|m| m.get("tool_calls")).and_then(|c| c.as_array()) {
            for c in calls {
                let id = c.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let name = c.pointer("/function/name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let arguments = c.pointer("/function/arguments").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if !name.is_empty() {
                    let _ = tx.send(Ok(StreamEvent::ToolCall(ToolCall { id, name, arguments }))).await;
                }
            }
        }
        let _ = tx.send(Ok(StreamEvent::Finished { reason: None })).await;
        return Ok(());
    }

    let mut stream = resp.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();
    let mut tool_acc: BTreeMap<i64, (String, String, String)> = BTreeMap::new();
    let mut last_finish: Option<String> = None;
    // 总上限兜底（空闲超时 ×16），避免永久挂死
    let deadline = Instant::now() + idle_timeout() * 16;

    'outer: loop {
        if Instant::now() > deadline {
            return Err(AppError::msg("生成超时：总时长超限"));
        }
        // 空闲超时：长时间收不到任何数据视为连接停滞，避免永久卡死
        let next = tokio::time::timeout(idle_timeout(), stream.next()).await;
        let chunk = match next {
            Ok(Some(c)) => c?,
            Ok(None) => break 'outer,
            Err(_) => {
                return Err(AppError::msg(format!(
                    "生成超时：{} 秒未收到数据（可在设置中调大请求超时，或检查网络/代理/中转是否缓冲了流式响应）",
                    idle_timeout().as_secs()
                )))
            }
        };
        buffer.extend_from_slice(&chunk);
        while let Some(pos) = buffer.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = buffer.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line_bytes);
            let line = line.trim_end_matches(['\n', '\r']);
            if !line.starts_with("data:") {
                continue;
            }
            let data = line[5..].trim();
            if data.is_empty() {
                continue;
            }
            if data == "[DONE]" {
                break 'outer;
            }
            let Ok(parsed) = serde_json::from_str::<StreamChunk>(data) else {
                continue;
            };
            if let Some(err) = parsed.error {
                let msg = err
                    .message
                    .or(err.r#type)
                    .unwrap_or_else(|| "未知错误".to_string());
                return Err(AppError::msg(format!("模型返回错误：{msg}")));
            }
            if let Some(usage) = &parsed.usage {
                if usage.prompt_tokens.is_some() || usage.completion_tokens.is_some() {
                    // 前缀缓存观测：DeepSeek prompt_cache_hit_tokens 优先，OpenAI 走 prompt_tokens_details.cached_tokens
                    let cache_hit = usage
                        .prompt_cache_hit_tokens
                        .or_else(|| usage.prompt_tokens_details.as_ref().and_then(|d| d.cached_tokens));
                    let _ = tx
                        .send(Ok(StreamEvent::Usage {
                            prompt_tokens: usage.prompt_tokens.unwrap_or(0),
                            completion_tokens: usage.completion_tokens.unwrap_or(0),
                            reasoning_tokens: usage
                                .completion_tokens_details
                                .as_ref()
                                .and_then(|d| d.reasoning_tokens),
                            cache_hit_tokens: cache_hit,
                        }))
                        .await;
                }
            }
            if let Some(choice) = parsed.choices.first() {
                if let Some(reason) = &choice.finish_reason {
                    last_finish = Some(reason.clone());
                }
                if let Some(delta) = &choice.delta {
                    if let Some(content) = &delta.content {
                        if !content.is_empty() {
                            let _ = tx.send(Ok(StreamEvent::Content(content.clone()))).await;
                        }
                    }
                    let reasoning = delta
                        .reasoning_content
                        .as_ref()
                        .or(delta.reasoning.as_ref())
                        .or(delta.thinking.as_ref());
                    if let Some(r) = reasoning {
                        if !r.is_empty() {
                            let _ = tx.send(Ok(StreamEvent::Reasoning(r.clone()))).await;
                        }
                    }
                    if let Some(calls) = &delta.tool_calls {
                        for call in calls {
                            let entry = tool_acc.entry(call.index).or_default();
                            if let Some(id) = &call.id {
                                entry.0 = id.clone();
                            }
                            if let Some(f) = &call.function {
                                if let Some(name) = &f.name {
                                    entry.1.push_str(name);
                                }
                                if let Some(args) = &f.arguments {
                                    entry.2.push_str(args);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for (_, (id, name, arguments)) in tool_acc {
        let _ = tx
            .send(Ok(StreamEvent::ToolCall(ToolCall {
                id,
                name,
                arguments,
            })))
            .await;
    }
    tracing::info!(target: "verba_lib::llm", "LLM 流结束 finish={:?}", last_finish);
    let _ = tx
        .send(Ok(StreamEvent::Finished { reason: last_finish }))
        .await;
    Ok(())
}

async fn send_request(params: &StreamParams, include_usage: bool) -> AppResult<reqwest::Response> {
    let request = ChatRequest {
        model: params.model.clone(),
        messages: params.messages.iter().map(request_message).collect(),
        stream: true,
        temperature: params.temperature,
        max_tokens: params.max_tokens,
        top_p: params.top_p,
        tools: params.tools.clone(),
        stream_options: include_usage.then_some(StreamOptions {
            include_usage: true,
        }),
    };
    let resp = client()
        .post(&params.endpoint)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .header("Cache-Control", "no-cache")
        .header("X-Accel-Buffering", "no")
        .header("Authorization", format!("Bearer {}", params.api_key))
        .json(&request)
        .send()
        .await?;
    Ok(resp)
}

/// 非流式补全：一次性返回助手文本（用于摘要等内部调用）。
pub async fn complete(
    endpoint: &str,
    api_key: &str,
    model: &str,
    messages: &[crate::store::models::Message],
    temperature: Option<f64>,
    max_tokens: Option<i64>,
    top_p: Option<f64>,
) -> AppResult<String> {
    if api_key.is_empty() {
        return Err(AppError::msg("未配置 API Key，请在设置中填写并保存"));
    }
    #[derive(serde::Serialize)]
    struct NonStreamRequest<'a> {
        model: &'a str,
        messages: Vec<RequestMessage>,
        stream: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        temperature: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max_tokens: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        top_p: Option<f64>,
    }
    #[derive(serde::Deserialize)]
    struct NonStreamResponse {
        #[serde(default)]
        choices: Vec<NonStreamChoice>,
    }
    #[derive(serde::Deserialize)]
    struct NonStreamChoice {
        #[serde(default)]
        message: NonStreamMessage,
    }
    #[derive(Default, serde::Deserialize)]
    struct NonStreamMessage {
        #[serde(default)]
        content: Option<String>,
    }

    let resp = client()
        .post(endpoint)
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {api_key}"))
        .json(&NonStreamRequest {
            model,
            messages: messages.iter().map(request_message).collect(),
            stream: false,
            temperature,
            max_tokens,
            top_p,
        })
        .send()
        .await?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::msg(format!(
            "服务器返回错误（HTTP {}）：{}",
            status.as_u16(),
            truncate(&body, 500)
        )));
    }
    let parsed: NonStreamResponse = resp.json().await?;
    let content = parsed
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .unwrap_or_default();
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// 真实服务商端到端冒烟（需 VERBA_DATA 指向应用数据目录，且已配置 Key）。
    #[test]
    #[ignore]
    fn real_llm_smoke() {
        use crate::providers::store::{chat_endpoint, ProvidersStore};
        use crate::store::db::VerbaDb;
        use crate::store::models::{Message, MessageRole, ModelKind};
        use std::sync::Arc;

        let dir = std::env::var("VERBA_DATA").expect("需设置 VERBA_DATA");
        let path = std::path::Path::new(&dir).join("verba.sqlite");
        let db = VerbaDb::open(&path).unwrap();
        let store = ProvidersStore::new(Arc::new(db), std::path::PathBuf::from(&dir));
        let model = store
            .models
            .iter()
            .find(|m| m.kind == ModelKind::Chat)
            .expect("无对话模型")
            .clone();
        let provider = store.provider(&model.provider_id).expect("无服务商").clone();
        let key = store.get_key(&provider).unwrap_or_default();
        assert!(!key.is_empty(), "未读取到 API Key");
        println!("provider={} model={}", provider.name, model.model_id);

        let rt = tokio::runtime::Runtime::new().unwrap();
        let params = StreamParams {
            endpoint: chat_endpoint(&provider),
            api_key: key,
            model: model.model_id.clone(),
            messages: vec![Message::new(MessageRole::User, "只回复两个字：你好")],
            temperature: Some(0.0),
            max_tokens: Some(256),
            top_p: None,
            tools: None,
        };
        let (text, reasoning) = rt.block_on(async move {
            let mut rx = stream_chat(params);
            let mut text = String::new();
            let mut reasoning = String::new();
            while let Some(ev) = rx.recv().await {
                match ev {
                    Ok(StreamEvent::Content(t)) => text.push_str(&t),
                    Ok(StreamEvent::Reasoning(t)) => reasoning.push_str(&t),
                    Ok(_) => {}
                    Err(e) => println!("stream err: {e}"),
                }
            }
            (text, reasoning)
        });
        println!("回复：{text}\n推理：{reasoning}");
        assert!(!text.is_empty() || !reasoning.is_empty());
    }

    /// 真实服务商工具调用冒烟（需 VERBA_DATA）。
    #[test]
    #[ignore]
    fn real_tool_call_smoke() {
        use crate::providers::store::{chat_endpoint, ProvidersStore};
        use crate::store::db::VerbaDb;
        use crate::store::models::{Message, MessageRole, ModelKind};
        use crate::tools::builtin::Builtin;
        use std::sync::Arc;

        let dir = std::env::var("VERBA_DATA").expect("需设置 VERBA_DATA");
        let db = VerbaDb::open(&std::path::Path::new(&dir).join("verba.sqlite")).unwrap();
        let store = ProvidersStore::new(Arc::new(db), std::path::PathBuf::from(&dir));
        let model = store
            .models
            .iter()
            .find(|m| m.kind == ModelKind::Chat)
            .expect("无对话模型")
            .clone();
        let provider = store.provider(&model.provider_id).expect("无服务商").clone();
        let key = store.get_key(&provider).unwrap_or_default();
        assert!(!key.is_empty());

        let rt = tokio::runtime::Runtime::new().unwrap();
        let tool_calls = rt.block_on(async move {
            let params = StreamParams {
                endpoint: chat_endpoint(&provider),
                api_key: key,
                model: model.model_id.clone(),
                messages: vec![Message::new(
                    MessageRole::User,
                    "请用 calculate 工具计算 12*8，不要心算。",
                )],
                temperature: Some(0.0),
                max_tokens: Some(256),
                top_p: None,
                tools: Some(vec![Builtin::Calculate.definition()]),
            };
            let mut rx = stream_chat(params);
            let mut calls = Vec::new();
            while let Some(ev) = rx.recv().await {
                if let Ok(StreamEvent::ToolCall(c)) = ev {
                    calls.push(c);
                }
            }
            calls
        });
        println!("工具调用：{tool_calls:?}");
        assert!(!tool_calls.is_empty(), "模型未触发工具调用");
        assert_eq!(tool_calls[0].name, "calculate");
    }

    #[tokio::test]
    async fn parses_sse_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"},\"finish_reason\":null}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n",
                "data: [DONE]\n\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.flush().await;
        });

        let params = StreamParams {
            endpoint: format!("http://{addr}/v1/chat/completions"),
            api_key: "k".into(),
            model: "m".into(),
            messages: vec![],
            temperature: None,
            max_tokens: None,
            top_p: None,
            tools: None,
        };
        let mut rx = stream_chat(params);
        let mut text = String::new();
        let mut reasoning = String::new();
        let mut finished: Option<Option<String>> = None;
        let mut usage = None;
        while let Some(ev) = rx.recv().await {
            match ev.unwrap() {
                StreamEvent::Content(t) => text.push_str(&t),
                StreamEvent::Reasoning(t) => reasoning.push_str(&t),
                StreamEvent::Usage {
                    prompt_tokens,
                    completion_tokens,
                    ..
                } => usage = Some((prompt_tokens, completion_tokens)),
                StreamEvent::Finished { reason } => finished = Some(reason),
                StreamEvent::ToolCall(_) => {}
            }
        }
        assert_eq!(text, "Hello");
        assert_eq!(reasoning, "think");
        assert_eq!(finished, Some(Some("stop".to_string())));
        assert_eq!(usage, Some((3, 2)));
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}
