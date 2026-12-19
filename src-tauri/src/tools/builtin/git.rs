//! Git 类内置工具：git_status / git_diff（只读）

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use crate::i18n::t;
use crate::tools::args;
use crate::tools::context::ToolContext;
use crate::workspace::path as wspath;
use crate::workspace::process;

pub async fn git_status(context: &ToolContext) -> String {
    let Some(root) = context.workspace_root.as_ref() else {
        return t("Git 状态需要在已选择工作区的会话中进行。", "Git status requires a workspace.").to_string();
    };
    if !wspath::is_git_repo(root) {
        return t("当前工作区不是 Git 仓库。", "The workspace is not a Git repository.").to_string();
    }
    let result = run_git(&["status".into(), "--porcelain=v1".into(), "-b".into()], root).await;
    if result.0 != 0 {
        return format!("{}：{}", t("git 执行失败", "git failed"), result.1);
    }
    let out = result.1.trim().to_string();
    if out.is_empty() {
        t("工作区干净（无改动）。", "Workspace clean (no changes).").to_string()
    } else {
        format!("{}：\n\n{}", t("Git 状态", "Git status"), out)
    }
}

pub async fn git_diff(arguments: &str, context: &ToolContext) -> String {
    let Some(root) = context.workspace_root.as_ref() else {
        return t("Git 差异需要在已选择工作区的会话中进行。", "Git diff requires a workspace.").to_string();
    };
    if !wspath::is_git_repo(root) {
        return t("当前工作区不是 Git 仓库。", "The workspace is not a Git repository.").to_string();
    }
    let mut git_args: Vec<String> = vec!["diff".into(), "--no-color".into()];
    if args::bool(arguments, "staged") {
        git_args.push("--staged".into());
    }
    if let Some(raw_path) = args::string(arguments, "path") {
        match wspath::resolve(&raw_path, root) {
            Ok(url) => {
                git_args.push("--".into());
                git_args.push(wspath::relative(&url, root));
            }
            Err(e) => return e.to_string(),
        }
    }
    let result = run_git(&git_args, root).await;
    if result.0 != 0 {
        return format!("{}：{}", t("git 执行失败", "git failed"), result.1);
    }
    let out = result.1;
    if out.trim().is_empty() {
        return t("没有差异。", "No diff.").to_string();
    }
    let capped = if out.len() > 12000 {
        format!("{}\n{}", &out[..12000], t("…（差异过长，已截断）", "…(diff too long, truncated)"))
    } else {
        out
    };
    format!("{}：\n\n{}", t("Git 差异", "Git diff"), capped)
}

async fn run_git(arguments: &[String], root: &std::path::Path) -> (i32, String) {
    let mut args = vec!["git".to_string()];
    args.extend_from_slice(arguments);
    let result = process::run(
        &PathBuf::from("/usr/bin/env"),
        &args,
        Some(root),
        Some(&HashMap::new()),
        Duration::from_secs(30),
        200_000,
        Arc::new(|_| {}),
        Arc::new(AtomicBool::new(false)),
    )
    .await;
    (result.exit_code, result.output)
}
