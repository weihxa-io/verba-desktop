//! 请求消息组装：system（时间/提示词/摘要）+ 按预算裁剪的历史。
//! 移植自 ChatViewModel.buildPayload（暂不含工具/技能/智能体部分）。

use chrono::Datelike;

use crate::store::models::{Message, MessageRole, ModelConfig};

/// 当前时间上下文（供模型感知“现在”）。
pub fn time_context() -> String {
    let now = chrono::Local::now();
    let weekday = match now.weekday() {
        chrono::Weekday::Mon => "星期一",
        chrono::Weekday::Tue => "星期二",
        chrono::Weekday::Wed => "星期三",
        chrono::Weekday::Thu => "星期四",
        chrono::Weekday::Fri => "星期五",
        chrono::Weekday::Sat => "星期六",
        chrono::Weekday::Sun => "星期日",
    };
    let stamp = format!("{} {}", now.format("%Y-%m-%d"), weekday) + &now.format(" %H:%M").to_string();
    let offset_secs = now.offset().local_minus_utc();
    let sign = if offset_secs >= 0 { "+" } else { "-" };
    let hours = offset_secs.abs() / 3600;
    let minutes = offset_secs.abs() % 3600 / 60;
    let offset_text = if minutes == 0 {
        format!("UTC{sign}{hours}")
    } else {
        format!("UTC{sign}{hours:02}:{minutes:02}")
    };
    let tz = local_tz_name();
    format!(
        "当前时间：{stamp}（{tz}，{offset_text}）。回答涉及日期或时间的问题时，请直接使用该时间，不要声称无法获取当前时间。"
    )
}

fn local_tz_name() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(path) = std::fs::read_link("/etc/localtime") {
            let s = path.to_string_lossy();
            if let Some(idx) = s.find("zoneinfo/") {
                return s[idx + "zoneinfo/".len()..].to_string();
            }
        }
    }
    std::env::var("TZ").unwrap_or_else(|_| "Local".to_string())
}

/// 组装请求消息。
pub fn build_payload(
    history: &[Message],
    summary: Option<&str>,
    model: &ModelConfig,
    extra_system_context: Option<&str>,
) -> Vec<Message> {
    build_payload_with(history, summary, model, extra_system_context, false)
}

pub fn build_payload_with(
    history: &[Message],
    summary: Option<&str>,
    model: &ModelConfig,
    extra_system_context: Option<&str>,
    include_tool_instruction: bool,
) -> Vec<Message> {
    let mut system_parts: Vec<String> = vec![time_context()];
    system_parts.push("请始终使用中文回答，除非用户明确要求其他语言。".to_string());

    let model_prompt = model.system_prompt.trim();
    if !model_prompt.is_empty() {
        system_parts.push(model_prompt.to_string());
    }
    if include_tool_instruction {
        system_parts.push(tool_usage_instruction());
    }
    if let Some(extra) = extra_system_context {
        if !extra.is_empty() {
            system_parts.push(extra.to_string());
        }
    }
    if let Some(sum) = summary {
        if !sum.is_empty() {
            system_parts.push(format!("此前对话摘要：\n{}", strip_images(sum)));
        }
    }

    let budget = model.max_context_characters.max(0) as usize;
    let system_len = system_parts.join("\n\n").chars().count();
    let history_budget = budget.saturating_sub(system_len).max(1000);
    let per_message_cap = (history_budget / 2).max(2000);

    let capped: Vec<Message> = history
        .iter()
        .map(|m| capped(m, per_message_cap))
        .collect();
    let (kept, dropped) = trim(&capped, history_budget);
    if summary.map(|s| s.is_empty()).unwrap_or(true) && dropped {
        system_parts.push("[较早对话已省略]".to_string());
    }

    let mut messages: Vec<Message> = Vec::new();
    let system_content = system_parts.join("\n\n");
    if !system_content.is_empty() {
        messages.push(Message::new(MessageRole::System, system_content));
    }
    messages.extend(kept);
    messages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::models::ModelKind;

    fn model(system_prompt: &str, budget: i64) -> ModelConfig {
        ModelConfig {
            id: "m".into(),
            display_name: "M".into(),
            provider_id: "p".into(),
            model_id: "gpt".into(),
            kind: ModelKind::Chat,
            supports_tools: true,
            created_at: 0.0,
            system_prompt: system_prompt.into(),
            temperature: None,
            top_p: None,
            max_tokens: None,
            max_context_characters: budget,
            settings_initialized: true,
            supports_vision: false,
            image_size: None,
        }
    }

    #[test]
    fn payload_has_system_and_history() {
        let history = vec![
            Message::new(MessageRole::User, "你好"),
            Message::new(MessageRole::Assistant, "在的"),
        ];
        let payload = build_payload(&history, None, &model("你是助手", 8000), None);
        assert_eq!(payload[0].role, MessageRole::System);
        assert!(payload[0].content.contains("你是助手"));
        assert!(payload[0].content.contains("当前时间"));
        assert_eq!(payload.len(), 3);
        assert_eq!(payload[2].content, "在的");
    }

    #[test]
    fn payload_trims_oldest() {
        let mut history = Vec::new();
        for i in 0..50 {
            let filler = "这是一段用于填充预算的较长内容。".repeat(6);
            history.push(Message::new(MessageRole::User, format!("消息{i}，{filler}")));
        }
        let payload = build_payload(&history, None, &model("", 1200), None);
        // 有省略标记，且保留的是最近的
        assert!(payload[0].content.contains("[较早对话已省略]"));
        assert!(payload.len() < history.len());
    }

    #[test]
    fn payload_includes_summary() {
        let history = vec![Message::new(MessageRole::User, "hi")];
        let payload = build_payload(&history, Some("摘要内容"), &model("", 8000), None);
        assert!(payload[0].content.contains("此前对话摘要"));
        assert!(payload[0].content.contains("摘要内容"));
    }
}

fn capped(message: &Message, limit: usize) -> Message {
    let mut content = strip_images(&message.content);
    // 模型自写的 HTML/大产物：上下文里只留少量预览，避免撑大上下文拖慢生成
    if message.role == MessageRole::Assistant {
        let lower = content.to_ascii_lowercase();
        if lower.contains("<html")
            || lower.contains("<!doctype")
            || lower.contains("<style")
            || lower.contains("<svg")
        {
            let cap = 1200;
            if content.chars().count() > cap {
                content = content.chars().take(cap).collect::<String>()
                    + "\n…（已生成网页/文档内容，此处省略）";
            }
        }
    }
    if content.chars().count() > limit {
        let mut copy = message.clone();
        copy.content = content.chars().take(limit).collect::<String>() + "…";
        copy
    } else {
        let mut copy = message.clone();
        copy.content = content;
        copy
    }
}

/// 历史/摘要送入模型时，把图片 markdown 替换为 `[图片]` 占位（不回传字节/不浪费 token）。
pub fn strip_images(text: &str) -> String {
    let re = regex::Regex::new(r"!\[[^\]]*\]\([^)]*\)").unwrap();
    re.replace_all(text, "[图片]").into_owned()
}

/// 工具使用规范（与旧版 LLMService.toolUsageInstruction 一致）。
pub fn tool_usage_instruction() -> String {
    if crate::i18n::is_english() {
        r#"You may call the provided tools when needed to obtain information or perform calculations:
- Tool results are reference material only. Always answer in your own words; do not paste tool titles, URLs, or raw content directly.
- When citing web sources you may mark them with superscripts like [1] [2], but they must be woven into natural sentences.
- If a tool result is irrelevant or empty, tell the user honestly; do not fabricate.
- If results clearly contradict each other, point out the contradiction instead of selectively quoting.
- Only call tools when truly necessary; answer casual chat and common-knowledge questions directly.
- Be restrained with web search: search the same question at most 1–2 times, then answer with what you have; do not repeatedly search or rephrase. Stop calling tools once you have enough information."#.to_string()
    } else {
        r#"你可以在需要时调用提供的工具来获取信息或完成计算：
- 工具返回的结果仅作为参考资料，你必须用自己的话组织回答，不要直接复制粘贴工具结果的标题、URL 或原始内容
- 引用网页信息时可以用 [1] [2] 这样的上标标注来源，但必须融入自然句子中
- 如果工具结果与问题无关或为空，如实告知用户，不要编造
- 如果结果中存在明显矛盾，指出矛盾而不是选择性引用
- 只在确实需要时调用工具；无关的闲聊、常识问答直接回答即可
- 联网搜索要克制：同一问题最多搜索 1–2 次，拿到结果后应直接作答，不要反复检索或更换措辞重复搜索；已有信息足够时不要再调用工具"#.to_string()
    }
}

fn trim(messages: &[Message], budget: usize) -> (Vec<Message>, bool) {
    let mut kept: Vec<&Message> = Vec::new();
    let mut used = 0usize;
    let mut dropped = false;
    for message in messages.iter().rev() {
        let cost = message.content.chars().count();
        if !kept.is_empty() && used + cost > budget {
            dropped = true;
            break;
        }
        kept.push(message);
        used += cost;
    }
    kept.reverse();
    (kept.into_iter().cloned().collect(), dropped)
}
