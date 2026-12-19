use std::path::Path;

use crate::error::CmdResult;

#[tauri::command]
pub fn log_dir() -> Option<String> {
    crate::logging::dir().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn log_export(target: String) -> CmdResult<()> {
    crate::logging::export(Path::new(&target)).map_err(|e| e.to_string())?;
    Ok(())
}
