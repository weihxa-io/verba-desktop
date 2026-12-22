//! 滚动摘要：较早对话压缩为持续更新的摘要。移植自 ConversationSummarizer.swift。

use tauri::{AppHandle, Manager};

use crate::providers::store::chat_endpoint;
use crate::state::AppState;
use crate::store::models::{Message, MessageRole, ModelConfig};

const RECENT_RATIO: f64 = 0.5;
const SUMMARY_RATIO: f64 = 0.15;

/// 保证会话摘要已覆盖到合适位置；需要时调用模型压缩旧对话。失败静默。
pub async fn ensure_summary(app: &AppHandle, conversation_id: &str, model: &ModelConfig) {
    let db = app.state::<AppState>().db.clone();
    let Ok(Some(conv)) = db.conversation_by_id(conversation_id) else {
        return;
    };
    let budget = model.max_context_characters.max(2000) as usize;
    let recent_budget = (budget as f64 * RECENT_RATIO) as usize;
    let summary_cap = ((budget as f64 * SUMMARY_RATIO) as usize).max(500);

    let post_cutoff = messages_after(conv.summary_cutoff_message_id.as_deref(), &conv.messages);
    let verbatim: usize = post_cutoff.iter().map(|m| m.content.chars().count()).sum();
    if verbatim <= recent_budget {
        return;
    }

    let to_summarize = prefix_for_summary(&post_cutoff, recent_budget);
    if to_summarize.is_empty() {
        return;
    }

    // 解析摘要模型（优先 settings.summary_model_id，否则当前模型）
    let (endpoint, api_key, chosen_model, summary_max_ctx) = {
        let st = app.state::<AppState>();
        let settings = st.settings.lock().unwrap();
        let store = st.providers.lock().unwrap();
        let chosen = settings
            .summary_model_id
            .as_ref()
            .and_then(|id| store.model(id))
            .filter(|m| m.kind == crate::store::models::ModelKind::Chat)
            .unwrap_or(model);
        let Some(provider) = store.provider(&chosen.provider_id) else {
            return;
        };
        let Some(key) = store.get_key(provider) else {
            return;
        };
        if key.is_empty() {
            return;
        }
        (
            chat_endpoint(provider),
            key,
            chosen.model_id.clone(),
            chosen.max_context_characters.max(2000) as usize,
        )
    };

    let mut transcript = render_transcript(&to_summarize);
    let transcript_cap = ((budget.min(summary_max_ctx) as f64) * 0.7) as usize;
    if transcript.chars().count() > transcript_cap {
        let take = transcript_cap;
        transcript = format!(
            "…{}",
            transcript
                .chars()
                .rev()
                .take(take)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        );
    }

    let prompt = summary_prompt(conv.summary.as_deref().unwrap_or(""), &transcript, summary_cap);
    let messages = vec![
        Message::new(
            MessageRole::System,
            "你是对话摘要器。只输出摘要正文，不要任何前缀、解释或代码围栏。",
        ),
        Message::new(MessageRole::User, prompt),
    ];
    let result = crate::llm::sse::complete(
        &endpoint,
        &api_key,
        &chosen_model,
        &messages,
        Some(0.2),
        Some((summary_cap / 2).max(256) as i64),
        None,
    )
    .await;
    let Ok(text) = result else { return };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let new_summary: String = trimmed.chars().take(summary_cap).collect();
    let cutoff = to_summarize.last().map(|m| m.id.clone());
    if let Ok(Some(mut c)) = db.conversation_by_id(conversation_id) {
        c.summary = Some(new_summary);
        c.summary_cutoff_message_id = cutoff;
        let _ = db.upsert_conversation(&c);
    }
}

pub fn messages_after<'a>(cutoff: Option<&str>, messages: &'a [Message]) -> Vec<Message> {
    match cutoff {
        Some(id) => match messages.iter().position(|m| m.id == id) {
            Some(idx) => messages[idx + 1..].to_vec(),
            None => messages.to_vec(),
        },
        None => messages.to_vec(),
    }
}

fn prefix_for_summary(messages: &[Message], keep_char_budget: usize) -> Vec<Message> {
    let mut keep_count = 0usize;
    let mut used = 0usize;
    for m in messages.iter().rev() {
        let cost = m.content.chars().count();
        if keep_count > 0 && used + cost > keep_char_budget {
            break;
        }
        used += cost;
        keep_count += 1;
    }
    let mut split = messages.len().saturating_sub(keep_count);
    while split < messages.len() && messages[split].role != MessageRole::User {
        split += 1;
    }
    if split == 0 {
        return Vec::new();
    }
    messages[0..split].to_vec()
}

fn render_transcript(messages: &[Message]) -> String {
    messages
        .iter()
        .filter_map(|m| {
            let text = crate::llm::payload::strip_images(m.content.trim());
            let text = text.trim();
            if text.is_empty() {
                return None;
            }
            match m.role {
                MessageRole::User => Some(format!("用户：{text}")),
                MessageRole::Assistant => Some(format!("助手：{text}")),
                _ => None,
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn summary_prompt(existing: &str, transcript: &str, cap: usize) -> String {
    let mut parts = Vec::new();
    if existing.is_empty() {
        parts.push("请将以下对话压缩为简洁摘要，供后续回答时参考。".to_string());
    } else {
        parts.push("以下是此前的对话摘要，请结合新增对话，输出更新后的摘要。".to_string());
        parts.push(format!("【已有摘要】\n{existing}"));
    }
    parts.push(format!("【新增对话】\n{transcript}"));
    parts.push(format!(
        "要求：\n- 保留用户的目标与偏好、关键事实与结论、未决事项与约束、重要上下文\n- 忽略寒暄与无信息量的内容，可合并重复话题\n- 用简洁的语言，不超过 {cap} 字\n- 只输出摘要正文"
    ));
    parts.join("\n\n")
}
