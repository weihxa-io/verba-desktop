//! OpenAI function-calling 工具定义构造辅助。

use serde_json::{json, Value};

/// 构造 `{ type: "function", function: { name, description, parameters } }`。
pub fn tool_def(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": {
                "type": "object",
                "properties": properties,
                "required": required,
            }
        }
    })
}

/// 构造布尔型参数。
pub fn boolean_prop(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

/// 构造字符串型参数。
pub fn string_prop(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

/// 构造整数型参数。
pub fn integer_prop(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

/// 构造数值型参数。
pub fn number_prop(description: &str) -> Value {
    json!({ "type": "number", "description": description })
}
