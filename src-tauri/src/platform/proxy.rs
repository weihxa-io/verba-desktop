//! 系统代理探测：为 starry 子进程注入 `*_PROXY` 环境变量。
//! macOS 走 `scutil --proxy`；Windows 读注册表 `Internet Settings`（WinINet）。

use std::collections::HashMap;

/// 首选代理 URL（https 优先，其次 all）。
pub fn proxy_url() -> Option<String> {
    let env = system_proxy_env();
    env.get("HTTPS_PROXY")
        .or_else(|| env.get("https_proxy"))
        .or_else(|| env.get("ALL_PROXY"))
        .or_else(|| env.get("all_proxy"))
        .cloned()
}

/// 预置系统代理的 reqwest 构造器（供 LLM / 嵌入 / 搜索 / 自定义工具 / MCP 复用）。
pub fn client_builder() -> reqwest::ClientBuilder {
    let mut b = reqwest::Client::builder();
    if let Some(url) = proxy_url() {
        if let Ok(proxy) = reqwest::Proxy::all(&url) {
            b = b.proxy(proxy);
        }
    }
    b
}

/// 返回应注入子进程的环境变量集合。
pub fn system_proxy_env() -> HashMap<String, String> {
    #[cfg(target_os = "macos")]
    {
        macos_proxy_env()
    }
    #[cfg(target_os = "windows")]
    {
        windows_proxy_env()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        HashMap::new()
    }
}

/// Windows：读取当前用户的 IE/WinINet 代理设置（注册表），返回 env 形式。
#[cfg(target_os = "windows")]
fn windows_proxy_env() -> HashMap<String, String> {
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    fn query(value: &str) -> Option<String> {
        let mut cmd = std::process::Command::new("reg");
        cmd.args(["query", KEY, "/v", value]);
        crate::platform::no_window(&mut cmd);
        let out = cmd
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if let Some(rest) = line.trim_start().strip_prefix(value) {
                // 形如：<name>    REG_SZ    <value>
                if let Some(idx) = rest.find("REG_") {
                    let after = &rest[idx..];
                    let mut parts = after.splitn(2, char::is_whitespace);
                    let _ = parts.next(); // REG_SZ / REG_DWORD
                    return Some(parts.next().unwrap_or("").trim().to_string());
                }
            }
        }
        None
    }

    let mut env = HashMap::new();
    let enabled = query("ProxyEnable")
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            v == "0x1" || v == "1"
        })
        .unwrap_or(false);
    if !enabled {
        return env;
    }
    let server = match query("ProxyServer") {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => return env,
    };

    let mut put = |scheme: &str, hp: &str| {
        let hp = hp.trim();
        if hp.is_empty() {
            return;
        }
        let url = format!("{scheme}://{hp}");
        match scheme {
            "http" => {
                env.insert("HTTP_PROXY".into(), url.clone());
                env.insert("http_proxy".into(), url);
            }
            "https" => {
                env.insert("HTTPS_PROXY".into(), url.clone());
                env.insert("https_proxy".into(), url);
            }
            // socks / fallback
            _ => {
                env.insert("ALL_PROXY".into(), url.clone());
                env.insert("all_proxy".into(), url);
            }
        }
    };

    if server.contains('=') {
        // 每条形如 http=host:port;https=host:port;socks=host:port
        for part in server.split(';') {
            if let Some((scheme, hp)) = part.split_once('=') {
                let scheme = scheme.trim().to_ascii_lowercase();
                let scheme = if scheme.starts_with("socks") { "socks" } else { scheme.as_str() };
                put(scheme, hp);
            }
        }
    } else {
        put("http", &server);
        put("https", &server);
    }
    env
}

#[cfg(target_os = "macos")]
fn macos_proxy_env() -> HashMap<String, String> {
    let mut env = HashMap::new();
    let output = match std::process::Command::new("scutil").arg("--proxy").output() {
        Ok(o) => o,
        Err(_) => return env,
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut map: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        if let Some((key, value)) = line.split_once(':') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    let enabled = |k: &str| map.get(k).map(|v| v == "1").unwrap_or(false);
    let host_port = |hk: &str, pk: &str| -> Option<String> {
        let host = map.get(hk)?;
        let port = map.get(pk)?;
        if host.is_empty() || port.is_empty() {
            return None;
        }
        Some(format!("{}:{}", host, port))
    };

    if enabled("HTTPSEnable") {
        if let Some(hp) = host_port("HTTPSProxy", "HTTPSPort") {
            let url = format!("http://{hp}");
            env.insert("HTTPS_PROXY".into(), url.clone());
            env.insert("https_proxy".into(), url);
        }
    }
    if enabled("HTTPEnable") {
        if let Some(hp) = host_port("HTTPProxy", "HTTPPort") {
            let url = format!("http://{hp}");
            env.insert("HTTP_PROXY".into(), url.clone());
            env.insert("http_proxy".into(), url.clone());
            env.entry("ALL_PROXY".into()).or_insert(url.clone());
            env.entry("all_proxy".into()).or_insert(url);
        }
    }
    if enabled("SOCKSEnable") {
        if let Some(hp) = host_port("SOCKSProxy", "SOCKSPort") {
            let url = format!("socks5://{hp}");
            env.insert("ALL_PROXY".into(), url.clone());
            env.insert("all_proxy".into(), url);
        }
    }
    env
}
