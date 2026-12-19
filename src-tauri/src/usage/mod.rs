//! 用量统计：token 估算 + 按 (天 + 服务商 + 模型) 聚合并写入 usage 表。

use chrono::{Local, TimeZone};

use crate::error::AppResult;
use crate::store::db::VerbaDb;
use crate::store::models::{Message, UsageRecord};

/// 无服务端 usage 时的 token 估算：CJK 按较高权重、其余按较低权重。
pub fn estimate_text(text: &str) -> i64 {
    let mut tokens = 0.0f64;
    for ch in text.chars() {
        if is_cjk(ch) {
            tokens += 1.5;
        } else {
            tokens += 0.25;
        }
    }
    (tokens.round() as i64).max(1)
}

pub fn estimate_messages(messages: &[Message]) -> i64 {
    let joined = messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    estimate_text(&joined)
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x3040..=0x30FF | 0xAC00..=0xD7AF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> VerbaDb {
        let mut p = std::env::temp_dir();
        p.push(format!("verba-usage-{}.sqlite", uuid::Uuid::new_v4()));
        VerbaDb::open(&p).unwrap()
    }

    #[test]
    fn estimate_cjk_vs_ascii() {
        assert!(estimate_text("你好世界") > estimate_text("abcd"));
        assert!(estimate_text("") >= 1);
    }

    #[test]
    fn record_aggregates_same_day() {
        let db = temp_db();
        record(&db, "p", "P", "m", "M", 10, 20, false).unwrap();
        record(&db, "p", "P", "m", "M", 5, 5, true).unwrap();
        let all = db.load_usage().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].prompt_tokens, 15);
        assert_eq!(all[0].completion_tokens, 25);
        assert!(all[0].estimated);
    }
}

/// 本地当天零点（Unix 秒）。
pub fn day_start_epoch() -> f64 {
    let now = Local::now();
    let date = now.date_naive();
    let naive = date.and_hms_opt(0, 0, 0).unwrap();
    Local
        .from_local_datetime(&naive)
        .single()
        .map(|dt| dt.timestamp_millis() as f64 / 1000.0)
        .unwrap_or(0.0)
}

/// 记录一次请求用量；按 (天 + 服务商 + 模型) 聚合累加。
#[allow(clippy::too_many_arguments)]
pub fn record(
    db: &VerbaDb,
    provider_id: &str,
    provider_name: &str,
    model_config_id: &str,
    model_name: &str,
    prompt_tokens: i64,
    completion_tokens: i64,
    estimated: bool,
) -> AppResult<()> {
    if prompt_tokens <= 0 && completion_tokens <= 0 {
        return Ok(());
    }
    let day = day_start_epoch();
    let mut records = db.load_usage()?;
    if let Some(r) = records.iter_mut().find(|r| {
        (r.day - day).abs() < 1.0
            && r.provider_id == provider_id
            && r.model_config_id == model_config_id
    }) {
        r.prompt_tokens += prompt_tokens;
        r.completion_tokens += completion_tokens;
        r.estimated = r.estimated || estimated;
        r.provider_name = provider_name.to_string();
        r.model_name = model_name.to_string();
        db.upsert_usage(r)?;
    } else {
        records.push(UsageRecord {
            id: uuid::Uuid::new_v4().to_string(),
            day,
            provider_id: provider_id.to_string(),
            provider_name: provider_name.to_string(),
            model_config_id: model_config_id.to_string(),
            model_name: model_name.to_string(),
            prompt_tokens,
            completion_tokens,
            estimated,
        });
        db.upsert_usage(records.last().unwrap())?;
    }
    Ok(())
}
