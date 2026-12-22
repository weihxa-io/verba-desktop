//! 命令类内置工具：run_command / run_task

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use crate::i18n::t;
use crate::progress::Reporter;
use crate::tools::args;
use crate::tools::context::ToolContext;
use crate::workspace::commands::{ProjectAction, WorkspaceCommandConfig};
use crate::workspace::shell;

pub async fn run_command(
    arguments: &str,
    context: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    if !context.allow_shell {
        return t(
            "运行命令未启用（可在「设置 → 工作区」开启）。",
            "Running commands is disabled (enable in Settings → Workspace).",
        )
        .to_string();
    }
    let root = match context.require_root() {
        Ok(r) => r.to_path_buf(),
        Err(e) => return e,
    };
    let Some(command) = args::string(arguments, "command") else {
        return t("运行失败：command 为空", "Run failed: empty command").to_string();
    };
    let timeout = args::int(arguments, "timeout")
        .map(|s| Duration::from_secs(s.max(1) as u64))
        .unwrap_or(shell::DEFAULT_TIMEOUT);

    reporter.status(Some(t("正在运行命令…", "Running command…").to_string()));
    let out = shell::execute(&command, &root, &root.display().to_string(), timeout, reporter, cancel).await;
    reporter.status(None);
    out
}

pub async fn run_task(
    arguments: &str,
    context: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    run_task_with(arguments, context, reporter, cancel, None).await
}

pub async fn run_task_with(
    arguments: &str,
    context: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
    saved: Option<WorkspaceCommandConfig>,
) -> String {
    if !context.allow_shell {
        return t("运行命令未启用（可在「设置 → 工作区」开启）。", "Running commands is disabled.").to_string();
    }
    let root = match context.require_root() {
        Ok(r) => r.to_path_buf(),
        Err(e) => return e,
    };
    let Some(action) = args::string(arguments, "action").and_then(|s| ProjectAction::parse(&s)) else {
        return t("运行失败：action 必须是 build / test / run / lint 之一。", "Run failed: action must be build/test/run/lint.").to_string();
    };
    // 优先使用用户保存的命令配置，其次自动探测
    let config = saved
        .filter(|c| c.command(action).is_some())
        .unwrap_or_else(|| WorkspaceCommandConfig::detected(&root));
    let Some(command) = config.command(action) else {
        return format!(
            "{}「{}」{}",
            t("未配置", "No command configured for"),
            action.display_name(),
            t("命令，也未探测到项目类型。", "and no project type detected.")
        );
    };
    let timeout = args::int(arguments, "timeout")
        .map(|s| Duration::from_secs(s.max(1) as u64))
        .unwrap_or(shell::DEFAULT_TIMEOUT);

    reporter.status(Some(format!("{} {}…", t("正在", "Running"), action.display_name())));
    let out = shell::execute(&command, &root, &root.display().to_string(), timeout, reporter, cancel).await;
    reporter.status(None);
    out
}
