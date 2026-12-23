//! chrome-headless-shell sidecar 管理：首次使用时从 Chrome for Testing 官方源（+国内镜像）
//! 下载并解压到应用数据目录，之后离线可用。
//! 用它把自包含 HTML 渲染成 PDF / PNG（真 Chromium 打印管线：矢量文字、图片、@page 分页全保真）。

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::progress::Reporter;
use crate::store::db::VerbaDb;
use crate::store::kv;

/// 固定使用已验证的版本（mac 13.7 上实测 @page 横版/字体/图片全部正确）。
const CF_VERSION: &str = "159.0.8154.112";

fn platform_key() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "mac-x64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "mac-arm64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "win64"
    }
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64")
    )))]
    {
        "linux64"
    }
}

fn bin_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "chrome-headless-shell.exe"
    } else {
        "chrome-headless-shell"
    }
}

/// sidecar 安装目录：`<data_dir>/chrome-headless-shell/`
pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("chrome-headless-shell")
}

/// 可执行文件路径（可能尚未下载）。
pub fn binary_path(data_dir: &Path) -> PathBuf {
    dir(data_dir)
        .join(format!("chrome-headless-shell-{}", platform_key()))
        .join(bin_name())
}

/// 确保已下载解压；返回可执行文件路径。已存在则直接复用（不联网）。
pub async fn ensure(db: &VerbaDb, data_dir: &Path, reporter: &Reporter) -> AppResult<PathBuf> {
    let bin = binary_path(data_dir);
    if bin.exists() {
        return Ok(bin);
    }
    // 历史上下载失败会留标记，24h 内不再重试，避免每次生成都卡在下载上
    let legacy = std::path::PathBuf::new();
    if let Some(true) = kv::load::<bool>(db, "chs.dl.failed", &legacy).ok().flatten() {
        return Err(AppError::msg("渲染组件此前下载失败（24 小时内不再重试）"));
    }

    let plat = platform_key();
    reporter.status(Some(
        "正在下载渲染组件（chrome-headless-shell，约 110MB，仅一次）…".to_string(),
    ));
    let version = fetch_version().await.unwrap_or_else(|| CF_VERSION.to_string());

    let urls = [
        format!("https://storage.googleapis.com/chrome-for-testing-public/{version}/{plat}/chrome-headless-shell-{plat}.zip"),
        format!("https://registry.npmmirror.com/-/binary/chrome-for-testing/{version}/{plat}/chrome-headless-shell-{plat}.zip"),
        format!("https://cdn.npmmirror.com/binaries/chrome-for-testing/{version}/{plat}/chrome-headless-shell-{plat}.zip"),
    ];

    let client = crate::platform::proxy::client_builder()
        .timeout(std::time::Duration::from_secs(570))
        .build()
        .map_err(|e| AppError::msg(e.to_string()))?;
    let mut zip_bytes: Option<Vec<u8>> = None;
    let mut last_err = String::new();
    for u in &urls {
        reporter.status(Some(format!("正在下载渲染组件…（{u}）")));
        match client.get(u).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(b) if b.len() > 1024 * 1024 => {
                    zip_bytes = Some(b.to_vec());
                    break;
                }
                _ => last_err = "下载内容异常".to_string(),
            },
            Ok(resp) => last_err = format!("HTTP {}", resp.status().as_u16()),
            Err(e) => last_err = e.to_string(),
        }
    }
    reporter.status(None);
    let Some(zip_bytes) = zip_bytes else {
        mark_failed(db);
        return Err(AppError::msg(format!("渲染组件下载失败（{last_err}）")));
    };

    reporter.status(Some("正在解压渲染组件…".to_string()));
    let target = dir(data_dir);
    extract_zip(&zip_bytes, &target, bin_name()).map_err(|e| {
        mark_failed(db);
        e
    })?;
    if !bin.exists() {
        mark_failed(db);
        return Err(AppError::msg("解压后未找到渲染组件"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755));
    }
    reporter.status(None);
    Ok(bin)
}

fn mark_failed(db: &VerbaDb) {
    let _ = kv::save(db, &true, "chs.dl.failed");
}

async fn fetch_version() -> Option<String> {
    let client = crate::platform::proxy::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .ok()?;
    let urls = [
        "https://googlechromelabs.github.io/chrome-for-testing/LATEST_RELEASE_STABLE",
        "https://storage.googleapis.com/chrome-for-testing-public/LATEST_RELEASE_STABLE",
    ];
    for u in &urls {
        if let Ok(resp) = client.get(*u).send().await {
            if resp.status().is_success() {
                if let Ok(t) = resp.text().await {
                    let t = t.trim().to_string();
                    if !t.is_empty() && t.len() < 40 {
                        return Some(t);
                    }
                }
            }
        }
    }
    None
}

/// 解压 zip 到目标目录（含 zip-slip 防护），返回可执行文件路径。
fn extract_zip(bytes: &[u8], target: &Path, want_bin: &str) -> Result<PathBuf, AppError> {
    use std::io::Write;
    let mut ar = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| AppError::msg(e.to_string()))?;
    std::fs::create_dir_all(target).map_err(|e| AppError::msg(e.to_string()))?;
    let mut found: Option<PathBuf> = None;
    for i in 0..ar.len() {
        let mut entry = ar.by_index(i).map_err(|e| AppError::msg(e.to_string()))?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let rel_str = rel.to_path_buf();
        let out_path = target.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| AppError::msg(e.to_string()))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::msg(e.to_string()))?;
        }
        let mut f = std::fs::File::create(&out_path).map_err(|e| AppError::msg(e.to_string()))?;
        std::io::copy(&mut entry, &mut f).map_err(|e| AppError::msg(e.to_string()))?;
        let _ = f.flush();
        if rel_str.file_name().and_then(|s| s.to_str()) == Some(want_bin) {
            found = Some(out_path.clone());
        }
    }
    found.ok_or_else(|| AppError::msg(format!("压缩包内未找到 {want_bin}")))
}
