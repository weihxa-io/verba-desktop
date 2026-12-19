//! 时间工具：内部统一用 f64（Unix 秒，UTC）表示时间，
//! 与旧版 JSON 的 ISO8601 字符串互转，保证数据格式兼容。

use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Deserializer, Serializer};

/// 序列化为 ISO8601（RFC3339）字符串，与旧版 Swift 的 `.iso8601` 一致。
pub fn ser_iso<S>(value: &f64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let millis = (*value * 1000.0).round() as i64;
    let dt = Utc.timestamp_millis_opt(millis).single().unwrap_or_else(Utc::now);
    serializer.serialize_str(&dt.to_rfc3339())
}

/// 反序列化：接受 ISO8601 字符串或数字（秒/毫秒），容错旧数据。
pub fn de_iso<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value_to_epoch(&value))
}

/// 可选时间字段的序列化：None 时写 null。
pub fn ser_iso_opt<S>(value: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(v) => ser_iso(v, serializer),
        None => serializer.serialize_none(),
    }
}

pub fn de_iso_opt<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.as_ref().map(value_to_epoch))
}

fn value_to_epoch(value: &serde_json::Value) -> f64 {
    match value {
        serde_json::Value::Number(n) => {
            let v = n.as_f64().unwrap_or(0.0);
            // 兼容毫秒时间戳
            if v > 1e12 {
                v / 1000.0
            } else {
                v
            }
        }
        serde_json::Value::String(s) => parse_iso(s).unwrap_or(0.0),
        _ => 0.0,
    }
}

fn parse_iso(s: &str) -> Option<f64> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp_millis() as f64 / 1000.0);
    }
    // 兜底：无时区的 ISO8601（按 UTC 处理）
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
        return Some(dt.and_utc().timestamp_millis() as f64 / 1000.0);
    }
    None
}

/// 当前 Unix 秒（UTC）。
pub fn now_epoch() -> f64 {
    Utc::now().timestamp_millis() as f64 / 1000.0
}
