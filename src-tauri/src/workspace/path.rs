//! 工作区路径工具：所有文件操作经此解析，强制限制在工作区根目录内。
//! 移植自 WorkspacePath.swift。

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::i18n::t;

/// 展开 `~` 并标准化。
pub fn expand(path: &str, root: Option<&Path>) -> PathBuf {
    let trimmed = path.trim();
    let expanded = expand_tilde(trimmed);
    let p = Path::new(&expanded);
    if p.is_absolute() {
        return normalize(p);
    }
    let base = root
        .map(|p| p.to_path_buf())
        .unwrap_or_else(home_dir);
    normalize(&base.join(expanded))
}

/// 解析路径并断言位于根目录内（解析符号链接后再比较）。
pub fn resolve(path: &str, root: &Path) -> AppResult<PathBuf> {
    let resolved_root = normalize(&realpath(root));
    let candidate = normalize(&realpath(&expand(path, Some(root))));
    if !is_inside(&candidate, &resolved_root) {
        return Err(AppError::msg(format!(
            "{}：{}",
            t("路径超出工作区范围", "Path is outside the workspace"),
            path
        )));
    }
    Ok(candidate)
}

pub fn is_inside(target: &Path, root: &Path) -> bool {
    if target == root {
        return true;
    }
    target.starts_with(root)
}

/// 相对工作区的展示路径；不在其内则返回绝对路径。
pub fn relative(url: &Path, root: &Path) -> String {
    let r = normalize(&realpath(root));
    let tp = normalize(&realpath(url));
    if !is_inside(&tp, &r) {
        return tp.to_string_lossy().into_owned();
    }
    if tp == r {
        return ".".to_string();
    }
    tp.strip_prefix(&r)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| tp.to_string_lossy().into_owned())
}

pub fn is_git_repo(root: &Path) -> bool {
    root.join(".git").exists()
}

pub fn display_name(path: &str) -> String {
    let expanded = expand_tilde(path.trim());
    Path::new(&expanded)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or(expanded)
}

pub fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os("HOME") {
        return PathBuf::from(h);
    }
    // Windows：USERPROFILE，其次 HOMEDRIVE+HOMEPATH
    if let Some(h) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(h);
    }
    if let (Some(drive), Some(path)) = (std::env::var_os("HOMEDRIVE"), std::env::var_os("HOMEPATH")) {
        let mut p = PathBuf::from(drive);
        p.push(path);
        return p;
    }
    std::env::temp_dir()
}

fn expand_tilde(path: &str) -> String {
    if path == "~" {
        return home_dir().to_string_lossy().into_owned();
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        return home_dir().join(rest).to_string_lossy().into_owned();
    }
    path.to_string()
}

/// 逻辑标准化（去掉 . 与 ..，不访问文件系统）。
pub fn normalize(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 解析符号链接（不存在的路径则原样返回标准化结果）。
fn realpath(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| normalize(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root() -> PathBuf {
        std::env::temp_dir().join("verba-root")
    }

    #[test]
    fn resolve_within_root() {
        let root = test_root();
        let p = resolve("sub/a.txt", &root).unwrap();
        assert!(p.starts_with(normalize(&root)));
    }

    #[test]
    fn resolve_rejects_escape() {
        let root = test_root();
        assert!(resolve("../outside.txt", &root).is_err());
        assert!(resolve("a/../../outside.txt", &root).is_err());
        // 绝对路径转义仅对类 Unix 语义断言（Windows 下无盘符的 "/x" 会被当作工作区相对路径）
        #[cfg(unix)]
        assert!(resolve("/etc/passwd", &root).is_err());
    }

    #[test]
    fn relative_display() {
        let root = test_root();
        let p = root.join("a").join("b.txt");
        assert_eq!(relative(&p, &root).replace('\\', "/"), "a/b.txt");
    }
}
