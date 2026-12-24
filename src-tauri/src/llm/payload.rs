//! 请求消息组装：system（提示词/摘要，不含时间）+ 按预算裁剪的历史 + user 消息时间 marker。
//! 时间上下文一律按事件时刻固化、随消息走（前缀缓存纪律，见 CONTRACTS.md），禁止放 system 每轮重算。

use chrono::{Datelike, TimeZone};

use crate::store::models::{Message, MessageRole, ModelConfig};

/// 本地化星期名（中文 / 英文缩写）。
fn weekday_name(weekday: chrono::Weekday, english: bool) -> &'static str {
    match (weekday, english) {
        (chrono::Weekday::Mon, false) => "星期一",
        (chrono::Weekday::Tue, false) => "星期二",
        (chrono::Weekday::Wed, false) => "星期三",
        (chrono::Weekday::Thu, false) => "星期四",
        (chrono::Weekday::Fri, false) => "星期五",
        (chrono::Weekday::Sat, false) => "星期六",
        (chrono::Weekday::Sun, false) => "星期日",
        (chrono::Weekday::Mon, true) => "Mon",
        (chrono::Weekday::Tue, true) => "Tue",
        (chrono::Weekday::Wed, true) => "Wed",
        (chrono::Weekday::Thu, true) => "Thu",
        (chrono::Weekday::Fri, true) => "Fri",
        (chrono::Weekday::Sat, true) => "Sat",
        (chrono::Weekday::Sun, true) => "Sun",
    }
}

/// 时间戳 → "2026-12-24 星期三 14:30"（中）/ "Wed, Dec 24, 2026 14:30"（英）；本地时区。
/// 语言切换后格式变化属一次性缓存 miss，可接受。
fn stamp_from_epoch(epoch_secs: f64, english: bool) -> String {
    let Some(dt) = chrono::Local.timestamp_opt(epoch_secs as i64, 0).single() else {
        return String::new();
    };
    if english {
        format!("{} {}", dt.format("%a, %b %d, %Y"), dt.format("%H:%M"))
    } else {
        format!("{} {} {}", dt.format("%Y-%m-%d"), weekday_name(dt.weekday(), false), dt.format("%H:%M"))
    }
}

/// 本地时区 UTC 偏移文本（如 UTC+8 / UTC+05:30）。
fn utc_offset_text(now: &chrono::DateTime<chrono::Local>) -> String {
    let offset_secs = now.offset().local_minus_utc();
    let sign = if offset_secs >= 0 { "+" } else { "-" };
    let hours = offset_secs.abs() / 3600;
    let minutes = offset_secs.abs() % 3600 / 60;
    if minutes == 0 {
        format!("UTC{sign}{hours}")
    } else {
        format!("UTC{sign}{hours:02}:{minutes:02}")
    }
}

/// 消息时间 marker：按消息 created_at 确定性生成（不入库、序列化时现算）。
/// 同一时刻 + 同一语言/时区 ⇒ 字节稳定，保证历史前缀只增不减。
pub fn time_marker(epoch_secs: f64, english: bool) -> String {
    let stamp = stamp_from_epoch(epoch_secs, english);
    if stamp.is_empty() {
        return String::new();
    }
    let offset = utc_offset_text(&chrono::Local::now());
    if english {
        format!("[Message time: {stamp} {offset}]")
    } else {
        format!("[消息时间：{stamp} {offset}]")
    }
}

/// 组装请求消息。
pub fn build_payload(
    history: &[Message],
    summary: Option<&str>,
    model: &ModelConfig,
    extra_system_context: Option<&str>,
) -> Vec<Message> {
    build_payload_with(history, summary, model, extra_system_context, false, false)
}

pub fn build_payload_with(
    history: &[Message],
    summary: Option<&str>,
    model: &ModelConfig,
    extra_system_context: Option<&str>,
    include_tool_instruction: bool,
    english: bool,
) -> Vec<Message> {
    // 前缀缓存纪律：system 不含任何时间（时间随 user 消息 marker 走）
    let mut system_parts: Vec<String> = vec!["请始终使用中文回答，除非用户明确要求其他语言。".to_string()];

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
    // 每条 user 消息按 created_at 追加确定性时间 marker（不入库，仅请求 payload；
    // 历史前缀因此只增不减，语言/时区切换属一次性 miss）
    for m in messages.iter_mut() {
        if matches!(m.role, MessageRole::User) {
            let marker = time_marker(m.created_at, english);
            if !marker.is_empty() {
                m.content = format!("{}\n{marker}", m.content);
            }
        }
    }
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
        // 前缀缓存纪律：system 不含任何时间
        assert!(!payload[0].content.contains("当前时间"));
        assert!(!payload[0].content.contains("UTC"));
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

    #[test]
    fn user_messages_carry_deterministic_time_marker() {
        let mut m1 = Message::new(MessageRole::User, "你好");
        m1.created_at = 1_700_000_000.0;
        let mut m2 = Message::new(MessageRole::User, "再来");
        m2.created_at = m1.created_at;
        let history = vec![m1, Message::new(MessageRole::Assistant, "在的"), m2];
        let payload = build_payload(&history, None, &model("", 8000), None);
        // 仅 user 消息带 marker，且确定性（同 created_at ⇒ 同字节）
        let marker = |m: &Message| {
            payload
                .iter()
                .find(|p| p.id == m.id)
                .map(|p| p.content.rsplit("\n").next().unwrap().to_string())
                .unwrap()
        };
        let k1 = marker(&history[0]);
        let k2 = marker(&history[2]);
        assert!(k1.starts_with("[消息时间："), "got: {k1}");
        assert_eq!(k1, k2);
        assert!(!payload[0].content.contains("消息时间"));
        // assistant 无 marker
        assert!(!payload[2].content.contains("[消息时间："));
    }

    #[test]
    fn english_marker_format() {
        let mut m = Message::new(MessageRole::User, "hello");
        m.created_at = 1_700_000_000.0;
        let history = vec![m];
        let payload = build_payload_with(&history, None, &model("", 8000), None, false, true);
        // 只断言前缀与语言格式（本地时区不同日期可能差一天）
        assert!(payload[1].content.contains("[Message time: "), "got: {}", payload[1].content);
        assert!(payload[1].content.ends_with("UTC+8]") || payload[1].content.contains("UTC-") || payload[1].content.contains("UTC+"));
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
