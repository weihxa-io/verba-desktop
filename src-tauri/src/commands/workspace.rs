use std::path::PathBuf;

use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::error::CmdResult;
use crate::state::AppState;
use crate::workspace::commands::WorkspaceCommandConfig;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceState {
    pub allow_write: bool,
    pub allow_shell: bool,
    pub recent_paths: Vec<String>,
}

#[tauri::command]
pub fn workspace_get(state: State<'_, AppState>) -> WorkspaceState {
    let settings = state.settings.lock().unwrap();
    WorkspaceState {
        allow_write: settings.workspace_allow_write,
        allow_shell: settings.workspace_allow_shell,
        recent_paths: settings.recent_workspace_paths.clone(),
    }
}

#[tauri::command]
pub fn workspace_set_write(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.workspace_allow_write = value;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn workspace_set_shell(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.workspace_allow_shell = value;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn workspace_remember(state: State<'_, AppState>, path: String) -> CmdResult<()> {
    let db = state.db.clone();
    let normalized = crate::workspace::path::normalize(&PathBuf::from(&path))
        .to_string_lossy()
        .into_owned();
    let mut settings = state.settings.lock().unwrap();
    let mut list = settings.recent_workspace_paths.clone();
    list.retain(|p| p != &normalized);
    list.insert(0, normalized);
    list.truncate(8);
    settings.recent_workspace_paths = list;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn workspace_command_config(state: State<'_, AppState>, path: String) -> WorkspaceCommandConfig {
    let key = crate::workspace::path::normalize(&PathBuf::from(&path))
        .to_string_lossy()
        .into_owned();
    if let Some(c) = state.settings.lock().unwrap().command_configs.get(&key) {
        return c.clone();
    }
    WorkspaceCommandConfig::detected(&PathBuf::from(path))
}

#[tauri::command]
pub fn workspace_set_command_config(
    state: State<'_, AppState>,
    path: String,
    config: WorkspaceCommandConfig,
) -> CmdResult<()> {
    let db = state.db.clone();
    let key = crate::workspace::path::normalize(&PathBuf::from(&path))
        .to_string_lossy()
        .into_owned();
    let mut settings = state.settings.lock().unwrap();
    settings.command_configs.insert(key, config);
    settings.save(&db)?;
    Ok(())
}
