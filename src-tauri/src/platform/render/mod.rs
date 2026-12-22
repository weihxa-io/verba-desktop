//! 原生 HTML→PDF/PNG/JPG 渲染：用隐藏的 Tauri WebviewWindow 渲染自包含 HTML，
//! 再通过平台 WebView 句柄「打印/截图」（对齐 ALIGN §六）。
//! 任一步失败 → 返回 Err，由调用方回退到前端捕获。

use std::path::PathBuf;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "windows")]
mod win;

/// 渲染结果通道。
type RenderResult = Result<(), String>;

/// 用原生 WebView 渲染 `html` 到 `target`（按 `format`）。
pub async fn render_html(
    app: tauri::AppHandle,
    html: String,
    format: String,
    target: PathBuf,
    width_px: u32,
    height_px: u32,
) -> RenderResult {
    // 写临时 HTML 文件
    let tmp = std::env::temp_dir().join(format!("verba-render-{}.html", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, html.as_bytes()).map_err(|e| e.to_string())?;

    let label = format!("render-{}", uuid::Uuid::new_v4());
    let (tx, rx) = tokio::sync::oneshot::channel::<RenderResult>();
    let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
    let target2 = target.clone();
    let tmp2 = tmp.clone();

    let url = tauri::Url::from_file_path(&tmp).map_err(|_| "无法构造 file URL".to_string())?;
    let win = WebviewWindowBuilder::new(&app, &label, WebviewUrl::External(url))
        .visible(false)
        .inner_size(width_px as f64, height_px as f64)
        .on_page_load(move |w, _payload| {
            let app = w.app_handle().clone();
            let tx = tx.clone();
            let target = target2.clone();
            let format = format.clone();
            // 载入后再给图片/字体一点时间，然后在主线程做原生渲染
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(900)).await;
                let res = dispatch(&app, &w, &format, &target, width_px, height_px).await;
                if let Some(s) = tx.lock().unwrap().take() {
                    let _ = s.send(res);
                }
                let _ = w.close();
            });
        })
        .build()
        .map_err(|e| e.to_string())?;
    let _ = win;

    let res = match tokio::time::timeout(std::time::Duration::from_secs(120), rx).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err("渲染通道关闭".to_string()),
        Err(_) => Err("渲染超时".to_string()),
    };
    let _ = std::fs::remove_file(&tmp2);
    res
}

/// 分派到平台实现（在主线程执行底层 API）。
async fn dispatch(
    app: &tauri::AppHandle,
    win: &tauri::WebviewWindow,
    format: &str,
    target: &PathBuf,
    width_px: u32,
    height_px: u32,
) -> RenderResult {
    #[cfg(target_os = "macos")]
    {
        let win2 = win.clone();
        let target2 = target.clone();
        let format2 = format.to_string();
        let (tx, rx) = tokio::sync::oneshot::channel::<RenderResult>();
        app.run_on_main_thread(move || {
            let _ = win2.with_webview(move |pw| {
                let r = mac::render(&pw, &format2, &target2, width_px, height_px);
                let _ = tx.send(r);
            });
        })
        .map_err(|e| e.to_string())?;
        match rx.await {
            Ok(r) => r,
            Err(_) => Err("主线程渲染通道关闭".to_string()),
        }
    }
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        let win2 = win.clone();
        let target2 = target.clone();
        let format2 = format.to_string();
        win::render_with_webview(&win2, &format2, &target2, width_px, height_px)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (app, win, format, target, width_px, height_px);
        Err("当前平台不支持原生渲染".to_string())
    }
}
