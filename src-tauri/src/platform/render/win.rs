//! Windows 原生渲染：WebView2 `PrintToPdfAsync`（PDF，Chromium 打印管线，绘制 <img>、按 @page 分页）。
//! 待实现；当前返回 Err → 回退到前端捕获。

use std::path::PathBuf;

pub fn render_with_webview(
    _win: &tauri::WebviewWindow,
    _format: &str,
    _target: &PathBuf,
    _width_px: u32,
    _height_px: u32,
) -> Result<(), String> {
    Err("Windows 原生渲染待实现（回退前端捕获）".to_string())
}
