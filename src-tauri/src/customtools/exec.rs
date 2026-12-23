//! 自定义工具执行：占位符替换、HTTP 请求、本地命令、响应提取。

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::customtools::model::{CustomTool, CustomWorkingDirMode};
use crate::i18n::t;
use crate::progress::Reporter;
use crate::tools::context::ToolContext;
use crate::workspace::path as wspath;
use crate::workspace::shell;

/// 用正则替换 `{{secret:名称}}`；缺失名称收集到 missing。
fn replace_secrets(text: &str, secret: &(dyn Fn(&str) -> Option<String> + Send + Sync), missing: &mut HashSet<String>) -> String {
    let re = regex::Regex::new(r"\{\{secret:([A-Za-z0-9_.\-]+)\}\}").unwrap();
    let mut result = text.to_string();
    // 收集匹配后逆序替换
    let matches: Vec<(String, String)> = re
        .captures_iter(text)
        .map(|c| (c[0].to_string(), c[1].to_string()))
        .collect();
    for (full, name) in matches.into_iter().rev() {
        match secret(&name) {
            Some(v) if !v.is_empty() => result = result.replace(&full, &v),
            _ => {
                missing.insert(name);
            }
        }
    }
    result
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn substitute(
    template: &str,
    args: &serde_json::Map<String, Value>,
    cwd: Option<&PathBuf>,
    workspace: Option<&PathBuf>,
    home: &str,
    secret: &(dyn Fn(&str) -> Option<String> + Send + Sync),
    encode: bool,
    missing: &mut HashSet<String>,
) -> String {
    let enc = |s: String| if encode { url_encode(&s) } else { s };
    let mut result = replace_secrets(template, secret, missing);
    result = result.replace("{{workspace}}", &enc(workspace.map(|p| p.display().to_string()).unwrap_or_default()));
    result = result.replace("{{cwd}}", &enc(cwd.map(|p| p.display().to_string()).unwrap_or_default()));
    result = result.replace("{{home}}", &enc(home.to_string()));
    for (key, value) in args {
        let s = match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        result = result.replace(&format!("{{{key}}}"), &enc(s));
    }
    // 仍残留的 {name} 占位符 → 缺少参数
    let re = regex::Regex::new(r"\{([a-zA-Z_][a-zA-Z0-9_.-]*)\}").unwrap();
    for cap in re.captures_iter(&result.clone()) {
        missing.insert(format!("参数:{}", &cap[1]));
    }
    result
}

fn missing_secret_message(missing: &HashSet<String>) -> String {
    let mut secrets: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    for m in missing {
        if let Some(p) = m.strip_prefix("参数:") {
            params.push(p.to_string());
        } else {
            secrets.push(m.clone());
        }
    }
    secrets.sort();
    params.sort();
    let mut parts: Vec<String> = Vec::new();
    if !secrets.is_empty() {
        parts.push(format!(
            "{}：{}",
            t("缺少密钥", "Missing secret"),
            secrets.join(", ")
        ));
    }
    if !params.is_empty() {
        parts.push(format!(
            "{}：{}",
            t("缺少参数", "Missing argument"),
            params.join(", ")
        ));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!("（{}）", parts.join("；"))
}

pub async fn run_http(
    tool: &CustomTool,
    args: &serde_json::Map<String, Value>,
    context: &ToolContext,
    secret: &(dyn Fn(&str) -> Option<String> + Send + Sync),
) -> String {
    let home = wspath::home_dir().to_string_lossy().into_owned();
    let mut missing = HashSet::new();
    let url_string = substitute(&tool.url_template, args, None, context.workspace_root.as_ref(), &home, secret, true, &mut missing);
    if url_string.is_empty() {
        return format!("{}：{}", t("URL 无效", "Invalid URL"), url_string);
    }
    if !missing.is_empty() {
        return missing_secret_message(&missing);
    }

    let method = if tool.method.is_empty() {
        "GET"
    } else {
        &tool.method
    }
    .to_uppercase();

    let client = crate::platform::proxy::client_builder()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default();

    let mut req = client.request(
        reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET),
        &url_string,
    );
    for (k, v) in &tool.headers {
        let value = substitute(v, args, None, context.workspace_root.as_ref(), &home, secret, false, &mut missing);
        req = req.header(k, value);
    }
    if !missing.is_empty() {
        return missing_secret_message(&missing);
    }
    if method != "GET" && method != "HEAD" && !tool.body_template.is_empty() {
        let body = substitute(&tool.body_template, args, None, context.workspace_root.as_ref(), &home, secret, false, &mut missing);
        if !missing.is_empty() {
            return missing_secret_message(&missing);
        }
        req = req.header("Content-Type", "application/json").body(body);
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            render_http(status.as_u16(), &raw, tool)
        }
        Err(e) => format!("{}：{}", t("HTTP 请求失败", "HTTP request failed"), e),
    }
}

fn render_http(status: u16, raw: &str, tool: &CustomTool) -> String {
    let limit = tool.response_limit.max(200) as usize;
    let path = tool.response_path.trim();
    let mut body = raw.to_string();
    let mut note = String::new();
    if !path.is_empty() {
        if let Ok(json) = serde_json::from_str::<Value>(raw) {
            match extract(&json, path) {
                Some(v) => body = v,
                None => note = format!("\n{} {}", t("（未匹配响应路径", "(response path not matched"), path),
            }
        } else {
            note = format!("\n{} {}", t("（未匹配响应路径", "(response path not matched"), path);
        }
    }
    let clipped = if body.chars().count() > limit {
        format!("{}\n…（{}）", body.chars().take(limit).collect::<String>(), t("已截断", "truncated"))
    } else {
        body
    };
    format!("HTTP {status}{note}\n{clipped}")
}

pub async fn run_shell(
    tool: &CustomTool,
    args: &serde_json::Map<String, Value>,
    context: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
    secret: &(dyn Fn(&str) -> Option<String> + Send + Sync),
) -> String {
    let home = wspath::home_dir().to_string_lossy().into_owned();
    let workspace = context.workspace_root.clone();

    let mut cwd: PathBuf = match tool.working_dir_mode {
        CustomWorkingDirMode::FollowWorkspace => workspace.clone().unwrap_or_else(wspath::home_dir),
        CustomWorkingDirMode::Home => wspath::home_dir(),
        CustomWorkingDirMode::Fixed => {
            let fixed = tool.fixed_working_dir.trim();
            if fixed.is_empty() {
                wspath::home_dir()
            } else {
                let p = expand_tilde(fixed);
                if !PathBuf::from(&p).is_dir() {
                    return format!("{}：{}", t("工作目录不存在", "Working directory not found"), p);
                }
                PathBuf::from(p)
            }
        }
    };

    if let Some(dir_arg) = args.get("dir").and_then(|v| v.as_str()) {
        if !dir_arg.is_empty() {
            let resolved = PathBuf::from(expand_tilde(dir_arg));
            if let Some(ws) = &workspace {
                let ws_norm = wspath::normalize(ws);
                let r = wspath::normalize(&resolved);
                if !r.starts_with(&ws_norm) {
                    return format!("{} {} {}", t("目录", "Directory"), r.display(), t("不在工作区内，已拒绝。", "is outside the workspace, denied."));
                }
            }
            if !resolved.is_dir() {
                return format!("{}：{}", t("目录不存在", "Directory not found"), resolved.display());
            }
            cwd = resolved;
        }
    }

    let mut missing = HashSet::new();
    let resolved_args: Vec<String> = tool
        .args_template
        .iter()
        .map(|a| substitute(a, args, Some(&cwd), workspace.as_ref(), &home, secret, false, &mut missing))
        .collect();
    if !missing.is_empty() {
        return missing_secret_message(&missing);
    }

    let command_is_path = {
        #[cfg(windows)]
        {
            let c = &tool.command;
            std::path::Path::new(c).is_absolute() || c.contains('\\') || c.contains('/')
        }
        #[cfg(not(windows))]
        {
            tool.command.starts_with('/')
        }
    };

    let (exe, final_args, display) = if tool.use_shell {
        let cmd_line = substitute(&tool.command, args, Some(&cwd), workspace.as_ref(), &home, secret, false, &mut missing);
        if !missing.is_empty() {
            return missing_secret_message(&missing);
        }
        let full = std::iter::once(cmd_line)
            .chain(resolved_args.clone())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        #[cfg(windows)]
        let r = (PathBuf::from("cmd"), vec!["/C".to_string(), full.clone()], full);
        #[cfg(not(windows))]
        let r = (PathBuf::from("/bin/bash"), vec!["-lc".to_string(), full.clone()], full);
        r
    } else if command_is_path {
        let display = std::iter::once(tool.command.clone())
            .chain(resolved_args.clone())
            .collect::<Vec<_>>()
            .join(" ");
        (PathBuf::from(&tool.command), resolved_args, display)
    } else {
        let display = std::iter::once(tool.command.clone())
            .chain(resolved_args.clone())
            .collect::<Vec<_>>()
            .join(" ");
        // Windows：npx/tsc 等常见工具是 .cmd shim，直接 spawn 会失败，统一经 cmd /C 包装
        #[cfg(windows)]
        let r = {
            let mut a = vec!["/C".to_string(), tool.command.clone()];
            a.extend(resolved_args);
            (PathBuf::from("cmd"), a, display)
        };
        #[cfg(not(windows))]
        let r = {
            let mut fa = vec![tool.command.clone()];
            fa.extend(resolved_args);
            (PathBuf::from("/usr/bin/env"), fa, display)
        };
        r
    };

    let timeout = Duration::from_secs(if tool.timeout > 0 { tool.timeout as u64 } else { 60 });
    shell::run_exec(&exe, &final_args, Some(&cwd), &cwd.display().to_string(), &display, timeout, reporter, cancel).await
}

fn expand_tilde(path: &str) -> String {
    if path == "~" {
        return wspath::home_dir().to_string_lossy().into_owned();
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        return wspath::home_dir().join(rest).to_string_lossy().into_owned();
    }
    path.to_string()
}

// ---------- 响应提取 ----------

enum PathComponent {
    Key(String),
    Index(usize),
}

pub fn extract(value: &Value, path: &str) -> Option<String> {
    let components = tokenize(path)?;
    let mut current = value;
    for comp in components {
        match comp {
            PathComponent::Key(k) => {
                current = current.get(&k)?;
            }
            PathComponent::Index(i) => {
                current = current.get(i)?;
            }
        }
    }
    Some(stringify(current))
}

fn tokenize(path: &str) -> Option<Vec<PathComponent>> {
    let mut out = Vec::new();
    for segment in path.split('.').filter(|s| !s.is_empty()) {
        let mut name = String::new();
        let chars: Vec<char> = segment.chars().collect();
        let mut i = 0;
        while i < chars.len() && chars[i] != '[' {
            name.push(chars[i]);
            i += 1;
        }
        if !name.is_empty() {
            out.push(PathComponent::Key(name));
        }
        while i < chars.len() {
            if chars[i] != '[' {
                return None;
            }
            i += 1;
            let mut num = String::new();
            while i < chars.len() && chars[i] != ']' {
                num.push(chars[i]);
                i += 1;
            }
            if i >= chars.len() || chars[i] != ']' {
                return None;
            }
            i += 1;
            out.push(PathComponent::Index(num.parse().ok()?));
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn stringify(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_paths() {
        let v: Value = serde_json::from_str(r#"{"a":{"b":[10,20]}}"#).unwrap();
        assert_eq!(extract(&v, "a.b[1]").unwrap(), "20");
        assert_eq!(extract(&v, "a.b[5]"), None);
    }
}
