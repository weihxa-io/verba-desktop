//! 跨平台路径封装。

use std::path::PathBuf;
use tauri::{Manager, Runtime};

/// 应用数据目录（mac: ~/Library/Application Support/com.verba.verba；
/// win: %APPDATA%\com.verba.verba），目录不存在时创建。
pub fn data_dir<R: Runtime>(app: &tauri::AppHandle<R>) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("com.verba.verba"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 本地图片目录（会话图片消息使用）。
pub fn images_dir<R: Runtime>(app: &tauri::AppHandle<R>) -> PathBuf {
    let dir = data_dir(app).join("images");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
