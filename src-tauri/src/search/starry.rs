//! 内置本地搜索服务（starry）：懒启动 sidecar 子进程，读 stdout 首行 `PORT:<n>`，
//! 再经 HTTP 调用 `/search`。App 退出时终止子进程。

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

use crate::error::{AppError, AppResult};
use crate::search::models::{SearchResponse, SearchResult};

struct Inner {
    child: Option<Child>,
    port: Option<u16>,
}

pub struct StarryService {
    inner: tokio::sync::Mutex<Inner>,
    proxy_env: HashMap<String, String>,
}

impl StarryService {
    pub fn new(proxy_env: HashMap<String, String>) -> Self {
        Self {
            inner: tokio::sync::Mutex::new(Inner {
                child: None,
                port: None,
            }),
            proxy_env,
        }
    }

    /// 确保本地实例就绪，返回端口；并发调用串行化。
    pub async fn ensure_ready(&self) -> AppResult<u16> {
        let mut inner = self.inner.lock().await;
        if let (Some(port), Some(child)) = (inner.port, inner.child.as_mut()) {
            if child.try_wait().ok().flatten().is_none() {
                return Ok(port);
            }
            // 进程已退出，重置
            inner.port = None;
            inner.child = None;
        }
        let port = launch(&self.proxy_env, &mut inner).await?;
        Ok(port)
    }

    pub async fn search(&self, query: &str, count: u32) -> AppResult<Vec<SearchResult>> {
        let port = self.ensure_ready().await?;
        let limit = count.clamp(1, 20);
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()?;
        let url = format!(
            "http://127.0.0.1:{port}/search?q={}&limit={limit}",
            urlencoding(query)
        );
        let resp = client.get(&url).send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::msg(format!(
                "本地搜索返回错误（HTTP {}）：{}",
                status.as_u16(),
                body
            )));
        }
        let parsed: SearchResponse = resp.json().await?;
        if let Some(err) = parsed.error {
            if parsed.results.is_empty() {
                return Err(AppError::msg(format!("本地搜索错误：{err}")));
            }
        }
        Ok(parsed.results)
    }

    /// 终止子进程（App 退出时调用）。
    pub async fn stop(&self) {
        let mut inner = self.inner.lock().await;
        if let Some(child) = inner.child.as_mut() {
            kill_tree(child);
        }
        inner.child = None;
        inner.port = None;
    }
}

/// 终止进程（Windows 下连子进程树一起结束，避免残留）。
fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        if let Some(pid) = child.id() {
            let mut cmd = std::process::Command::new("taskkill");
            cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            crate::platform::no_window(&mut cmd);
            let _ = cmd.status();
        }
    }
    let _ = child.start_kill();
}

async fn launch(proxy_env: &HashMap<String, String>, inner: &mut Inner) -> AppResult<u16> {
    let exe = locate_sidecar().ok_or_else(|| {
        AppError::msg("未找到内置搜索运行时（starry），请确认已随包分发")
    })?;

    let mut command = Command::new(&exe);
    command
        .arg("-log-level")
        .arg("info")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (k, v) in proxy_env {
        command.env(k, v);
    }
    crate::platform::no_window(&mut command);

    let mut child = command
        .spawn()
        .map_err(|e| AppError::msg(format!("无法启动本地搜索：{e}")))?;

    // 排空 stderr，转发到 tracing（否则管道写满会阻塞子进程）
    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(async move {
            let reader = BufReader::new(stderr);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::info!(target: "starry", "{}", line);
            }
        });
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::msg("starry stdout 不可用"))?;
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();

    let port = match tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            line.clear();
            let n = reader.read_line(&mut line).await?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "进程已退出",
                ));
            }
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("PORT:") {
                if let Ok(p) = rest.trim().parse::<u16>() {
                    return Ok(p);
                }
            }
        }
    })
    .await
    {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => {
            kill_tree(&mut child);
            return Err(AppError::msg(format!("本地搜索启动失败：{e}")));
        }
        Err(_) => {
            kill_tree(&mut child);
            return Err(AppError::msg("本地搜索启动超时"));
        }
    };

    // 继续排空 stdout 剩余内容（starry 就绪后 stdout 不再有数据）
    tokio::spawn(async move {
        let mut sink = String::new();
        loop {
            sink.clear();
            match reader.read_line(&mut sink).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    });

    tracing::info!(target: "starry", "本地搜索就绪 端口={port}");
    inner.child = Some(child);
    inner.port = Some(port);
    Ok(port)
}

/// 定位 sidecar：优先主程序同目录下的 `starry`（Tauri 打包/开发时均复制到此），
/// 回退查找带 target-triple 后缀的名字。
fn locate_sidecar() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let base = if cfg!(target_os = "windows") {
        "starry.exe"
    } else {
        "starry"
    };
    let direct = dir.join(base);
    if direct.exists() {
        return Some(direct);
    }
    let triple = if cfg!(target_os = "windows") {
        "x86_64-pc-windows-msvc.exe"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64-apple-darwin"
    } else {
        "x86_64-apple-darwin"
    };
    let suffixed = dir.join(format!("starry-{triple}"));
    if suffixed.exists() {
        return Some(suffixed);
    }
    None
}

/// 最小 URL 编码（query 参数）。
fn urlencoding(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
