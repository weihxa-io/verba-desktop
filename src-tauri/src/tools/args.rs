//! 工具参数解析辅助：JSON 结构取值，字符串做 trim。移植自 ToolArguments.swift。

use serde_json::Value;

pub fn object(arguments: &str) -> serde_json::Map<String, Value> {
    match serde_json::from_str::<Value>(arguments) {
        Ok(Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    }
}

pub fn string(arguments: &str, key: &str) -> Option<String> {
    let map = object(arguments);
    match map.get(key) {
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        _ => None,
    }
}

pub fn value(arguments: &str, key: &str) -> Option<Value> {
    object(arguments).get(key).cloned()
}

pub fn double(arguments: &str, key: &str) -> Option<f64> {
    match object(arguments).get(key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub fn int(arguments: &str, key: &str) -> Option<i64> {
    match object(arguments).get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

pub fn bool(arguments: &str, key: &str) -> bool {
    match object(arguments).get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => ["true", "1", "yes"].contains(&s.to_lowercase().as_str()),
        Some(Value::Number(n)) => n.as_i64().map(|v| v != 0).unwrap_or(false),
        _ => false,
    }
}
