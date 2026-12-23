//! 运行外部进程并实时读取输出（stdout+stderr 合并）；支持超时与取消。
//! Windows 下应配合 Job Object 随进程回收（见 AGENTS）；此处 kill_on_drop + 显式杀进程。

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::AsyncReadExt;
use tokio::process::{ChildStderr, ChildStdout, Command};

pub struct RunResult {
    pub exit_code: i32,
    pub output: String,
    pub cancelled: bool,
    pub timed_out: bool,
}

#[allow(clippy::too_many_arguments)]
pub async fn run(
    executable: &Path,
    arguments: &[String],
    working_dir: Option<&Path>,
    environment: Option<&HashMap<String, String>>,
    timeout: Duration,
    output_limit: usize,
    on_output: Arc<dyn Fn(String) + Send + Sync>,
    cancel: Arc<AtomicBool>,
) -> RunResult {
    let mut cmd = Command::new(executable);
    cmd.args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    crate::platform::no_window(&mut cmd);
    if let Some(dir) = working_dir {
        cmd.current_dir(dir);
    }
    if let Some(env) = environment {
        cmd.envs(env);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return RunResult {
                exit_code: -1,
                output: format!("命令启动失败：{e}"),
                cancelled: false,
                timed_out: false,
            };
        }
    };

    let buffer = Arc::new(Mutex::new(String::new()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let h1 = spawn_reader(stdout, buffer.clone(), on_output.clone(), output_limit);
    let h2 = spawn_reader_err(stderr, buffer.clone(), on_output.clone(), output_limit);

    let started = Instant::now();
    let mut cancelled = false;
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {}
            Err(_) => break,
        }
        if cancel.load(Ordering::Relaxed) && !cancelled {
            cancelled = true;
            terminate(&mut child);
        }
        if started.elapsed() >= timeout && !timed_out {
            timed_out = true;
            terminate(&mut child);
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }

    let status = child.wait().await;
    let exit_code = status.ok().and_then(|s| s.code()).unwrap_or(-1);
    let _ = h1.await;
    let _ = h2.await;

    let output = buffer.lock().unwrap().clone();
    RunResult {
        exit_code,
        output,
        cancelled,
        timed_out,
    }
}

/// 终止进程（Windows 下连同子进程树一起结束，避免留下孤儿进程）。
fn terminate(child: &mut tokio::process::Child) {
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

fn append(buffer: &Arc<Mutex<String>>, text: &str, on_output: &Arc<dyn Fn(String) + Send + Sync>, limit: usize) {
    if text.is_empty() {
        return;
    }
    {
        let mut b = buffer.lock().unwrap();
        b.push_str(text);
        if b.len() > limit {
            let start = b.len() - limit;
            let sliced = b[start..].to_string();
            *b = sliced;
        }
    }
    on_output(text.to_string());
}

fn spawn_reader(
    stream: Option<ChildStdout>,
    buffer: Arc<Mutex<String>>,
    on_output: Arc<dyn Fn(String) + Send + Sync>,
    limit: usize,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let Some(mut s) = stream else { return };
        let mut chunk = [0u8; 4096];
        loop {
            match s.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&chunk[..n]).into_owned();
                    append(&buffer, &text, &on_output, limit);
                }
            }
        }
    })
}

fn spawn_reader_err(
    stream: Option<ChildStderr>,
    buffer: Arc<Mutex<String>>,
    on_output: Arc<dyn Fn(String) + Send + Sync>,
    limit: usize,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let Some(mut s) = stream else { return };
        let mut chunk = [0u8; 4096];
        loop {
            match s.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&chunk[..n]).into_owned();
                    append(&buffer, &text, &on_output, limit);
                }
            }
        }
    })
}
