//! 分平台原生 OCR。macOS 使用随包分发的 Vision 助手（binaries/verbocr）；
//! Windows 使用系统 WinRT `Windows.Media.Ocr`；其它平台返回空字符串。

use std::path::PathBuf;

/// 识别图片文字；失败或平台不支持时返回空字符串。
pub async fn recognize(path: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        if let Some(helper) = locate_helper() {
            let p = path.to_string();
            return tokio::task::spawn_blocking(move || run(&helper, &p))
                .await
                .unwrap_or_default();
        }
        String::new()
    }
    #[cfg(target_os = "windows")]
    {
        let p = path.to_string();
        return tokio::task::spawn_blocking(move || windows_ocr(&p))
            .await
            .unwrap_or_default();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
        String::new()
    }
}

#[cfg(target_os = "macos")]
fn run(helper: &PathBuf, path: &str) -> String {
    let output = std::process::Command::new(helper).arg(path).output();
    match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => String::new(),
    }
}

#[cfg(target_os = "macos")]
fn locate_helper() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let candidate = dir.join("verbocr");
    if candidate.exists() {
        return Some(candidate);
    }
    None
}

/// Windows：调用系统 OCR 引擎（WinRT）。失败返回空字符串。
#[cfg(target_os = "windows")]
fn windows_ocr(path: &str) -> String {
    use windows::core::HSTRING;
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::FileAccessMode;
    use windows::Storage::StorageFile;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        let result = (|| -> Option<String> {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path)).ok()?.get().ok()?;
            let stream = file.OpenAsync(FileAccessMode::Read).ok()?.get().ok()?;
            let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.get().ok()?;
            let bitmap = decoder.GetSoftwareBitmapAsync().ok()?.get().ok()?;
            let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
            let text = engine.RecognizeAsync(&bitmap).ok()?.get().ok()?.Text().ok()?;
            Some(text.to_string())
        })();
        result.unwrap_or_default().trim().to_string()
    }
}
