//! 诊断日志：写入应用数据目录的 logs/verba.log，供「导出诊断日志 / 打开日志文件夹」。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

struct FileGuard;
impl Write for FileGuard {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Some(p) = LOG_PATH.get() {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) {
                let _ = f.write(buf);
            }
        }
        // 开发期同时输出到终端，便于实时查看
        #[cfg(debug_assertions)]
        {
            let _ = std::io::stdout().write(buf);
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// 初始化日志（写入 `logs_dir/verba.log`）。可重复调用，第二次忽略。
pub fn init(logs_dir: &Path) {
    let _ = std::fs::create_dir_all(logs_dir);
    let path = logs_dir.join("verba.log");
    let _ = LOG_PATH.set(path);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,verba_lib=debug"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(|| FileGuard)
        .try_init();
}

pub fn dir() -> Option<PathBuf> {
    LOG_PATH.get().and_then(|p| p.parent().map(|x| x.to_path_buf()))
}

pub fn export(target: &Path) -> std::io::Result<()> {
    if let Some(p) = LOG_PATH.get() {
        std::fs::copy(p, target)?;
    } else {
        std::fs::write(target, b"")?;
    }
    Ok(())
}
