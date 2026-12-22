use crate::error::CmdResult;

#[tauri::command]
pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub fn ping() -> CmdResult<String> {
    Ok("pong".to_string())
}

/// 把本地图片另存到目标路径（图片窗口「保存图片」）。
#[tauri::command]
pub fn save_image(src: String, target: String) -> CmdResult<()> {
    let s = crate::workspace::path::expand(&src, None);
    std::fs::copy(&s, &target).map_err(|e| e.to_string())?;
    Ok(())
}

/// 写入 base64 编码的二进制文件（compose_document 渲染结果落盘）。
#[tauri::command]
pub fn write_binary_base64(path: String, data: String) -> CmdResult<()> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(())
}

/// 前端 compose 渲染完成回传。
#[tauri::command]
pub fn compose_render_done(
    state: tauri::State<'_, crate::state::AppState>,
    request_id: String,
    ok: bool,
    error: String,
) -> CmdResult<()> {
    if let Some(tx) = state.compose_renders.lock().unwrap().remove(&request_id) {
        let _ = tx.send((ok, error));
    }
    Ok(())
}

/// 已下载字体数量。
#[tauri::command]
pub fn font_count(state: tauri::State<'_, crate::state::AppState>) -> usize {
    crate::platform::font::count(&state.data_dir)
}

/// 清空已下载字体。
#[tauri::command]
pub fn font_clear(state: tauri::State<'_, crate::state::AppState>) -> CmdResult<()> {
    crate::platform::font::clear(&state.data_dir);
    Ok(())
}

/// 对图片文件做 OCR（供输入栏粘贴/拖拽图片使用）。
#[tauri::command]
pub async fn ocr_image(path: String) -> CmdResult<String> {
    Ok(crate::platform::ocr::recognize(&path).await)
}

/// 对 base64 图片数据（data URL 或裸 base64）做 OCR。
#[tauri::command]
pub async fn ocr_image_bytes(data: String) -> CmdResult<String> {
    use base64::Engine;
    let b64 = data.split(',').last().unwrap_or(&data).trim();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| e.to_string())?;
    let path = std::env::temp_dir().join(format!("verba-paste-{}.png", uuid::Uuid::new_v4()));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    let text = crate::platform::ocr::recognize(&path.to_string_lossy()).await;
    let _ = std::fs::remove_file(&path);
    Ok(text)
}

/// 读取文本文件内容（供输入栏附件使用），上限 20MB；UTF-8 优先，含 BOM 的 UTF-16 兼容。
#[tauri::command]
pub fn read_text_file(path: String) -> CmdResult<String> {
    let p = crate::workspace::path::expand(&path, None);
    let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
    if meta.len() > 20 * 1024 * 1024 {
        return Err("文件过大（超过 20MB）".to_string().into());
    }
    let data = std::fs::read(&p).map_err(|e| e.to_string())?;
    Ok(crate::util::text::decode(&data))
}
/// 写入文本文件（供导出工作流输出等使用）。
#[tauri::command]
pub fn write_text_file(path: String, content: String) -> CmdResult<()> {
    let p = crate::workspace::path::expand(&path, None);
    std::fs::write(&p, content).map_err(|e| e.to_string().into())
}

/// 按扩展名写出文档（docx/xlsx 生成真文档；其余按纯文本）。
#[tauri::command]
pub fn write_document_file(path: String, content: String) -> CmdResult<()> {
    let p = crate::workspace::path::expand(&path, None);
    match crate::platform::doc_write::write_document(&p, &content) {
        Ok(true) => Ok(()),
        Ok(false) => std::fs::write(&p, content).map_err(|e| e.to_string().into()),
        Err(e) => Err(e.into()),
    }
}

/// 提取文档文本（PDF / docx / xlsx / pptx 等），供输入栏附件使用。
#[tauri::command]
pub async fn read_document_text(path: String) -> CmdResult<String> {
    let p = crate::workspace::path::expand(&path, None);
    let p = p.to_string_lossy().into_owned();
    tokio::task::spawn_blocking(move || crate::platform::doc::extract_text(&p))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.into())
}
