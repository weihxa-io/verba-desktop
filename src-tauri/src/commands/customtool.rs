use tauri::State;

use crate::customtools::model::CustomTool;
use crate::customtools::secret;
use crate::error::CmdResult;
use crate::state::AppState;

#[tauri::command]
pub async fn customtool_list(state: State<'_, AppState>) -> CmdResult<Vec<CustomTool>> {
    Ok(state.custom.lock().await.tools.clone())
}

#[tauri::command]
pub async fn customtool_upsert(state: State<'_, AppState>, tool: CustomTool) -> CmdResult<()> {
    let mut store = state.custom.lock().await;
    if store.tools.iter().any(|t| t.id == tool.id) {
        store.update(tool)?;
    } else {
        store.add(tool)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn customtool_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.custom.lock().await.remove(&id)?;
    Ok(())
}

#[tauri::command]
pub fn customtool_set_enabled(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.customtools_enabled = value;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn customtool_set_shell(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.customtools_allow_shell = value;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn customtool_secret_list(state: State<'_, AppState>) -> Vec<String> {
    secret::list(&state.db)
}

#[tauri::command]
pub fn customtool_secret_set(
    state: State<'_, AppState>,
    name: String,
    value: String,
) -> CmdResult<()> {
    secret::set(&state.db, &name, &value)?;
    Ok(())
}

#[tauri::command]
pub fn customtool_secret_delete(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    secret::remove(&state.db, &name);
    Ok(())
}

#[tauri::command]
pub fn customtool_secret_rename(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> CmdResult<()> {
    secret::rename(&state.db, &from, &to)?;
    Ok(())
}

#[tauri::command]
pub async fn customtool_test(state: State<'_, AppState>, tool: CustomTool) -> CmdResult<String> {
    let store = state.custom.lock().await;
    Ok(store.test_http(&tool).await)
}
