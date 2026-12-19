//! 在工作区内执行命令，输出实时进入运行面板。移植自 WorkspaceShell.swift。

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use crate::i18n::t;
use crate::progress::Reporter;
use crate::workspace::process;

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);
const MODEL_OUTPUT_LIMIT: usize = 8000;

/// 执行 shell 命令（unix: /bin/zsh -lc；windows: cmd /C）。
pub async fn execute(
    command: &str,
    directory: &Path,
    display_directory: &str,
    timeout: Duration,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    #[cfg(unix)]
    let (exe, args) = (PathBuf::from("/bin/zsh"), vec!["-lc".to_string(), command.to_string()]);
    #[cfg(windows)]
    let (exe, args) = (
        PathBuf::from("cmd"),
        vec!["/C".to_string(), command.to_string()],
    );

    run_exec(
        &exe,
        &args,
        Some(directory),
        display_directory,
        command,
        timeout,
        reporter,
        cancel,
    )
    .await
}

/// 执行任意可执行文件并流式显示（自定义 shell 工具复用）。
#[allow(clippy::too_many_arguments)]
pub async fn run_exec(
    executable: &Path,
    arguments: &[String],
    directory: Option<&Path>,
    display_directory: &str,
    display_command: &str,
    timeout: Duration,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    let id = reporter.run_begin(display_command, display_directory);
    let rep = reporter.clone();
    let rid = id.clone();
    let on_output: Arc<dyn Fn(String) + Send + Sync> = Arc::new(move |text| {
        rep.run_output(&rid, text);
    });

    let result = process::run(
        executable,
        arguments,
        directory,
        None,
        timeout,
        MODEL_OUTPUT_LIMIT * 50,
        on_output,
        cancel,
    )
    .await;

    let cancelled = result.cancelled;
    reporter.run_end(&id, result.exit_code, result.cancelled, result.timed_out);

    let status = if result.cancelled {
        t("已取消", "Canceled").to_string()
    } else if result.timed_out {
        t("已超时", "Timed out").to_string()
    } else {
        format!("{} {}", t("退出码", "exit code"), result.exit_code)
    };

    let output = result.output;
    let capped = if output.len() > MODEL_OUTPUT_LIMIT {
        format!(
            "{}{}",
            t("…（输出较长，仅显示末尾）\n", "…(output long, showing tail)\n"),
            &output[output.len() - MODEL_OUTPUT_LIMIT..]
        )
    } else {
        output
    };

    let _ = cancelled;
    if capped.trim().is_empty() {
        format!(
            "{}（{}，{}）。",
            t("命令已执行", "Command finished"),
            status,
            t("无输出", "no output")
        )
    } else {
        format!(
            "{}（{}）：\n\n{}",
            t("命令已执行", "Command finished"),
            status,
            capped
        )
    }
}
