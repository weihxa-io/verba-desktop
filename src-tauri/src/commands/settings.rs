use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::error::CmdResult;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub language_english: bool,
    pub language_mode: String,
    pub notifications_enabled: bool,
    pub max_concurrent_workflows: i64,
    pub summary_model_id: Option<String>,
    pub search_result_count: i64,
    pub search_trigger_mode: String,
    pub tools_max_loops: i64,
    pub theme_accent: String,
    pub theme_mode: String,
}

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> SettingsDto {
    let s = state.settings.lock().unwrap();
    SettingsDto {
        language_english: s.effective_english(),
        language_mode: s.language_mode.clone(),
        notifications_enabled: s.notifications_enabled,
        max_concurrent_workflows: s.max_concurrent_workflows.clamp(1, 20),
        summary_model_id: s.summary_model_id.clone(),
        search_result_count: s.search_result_count,
        search_trigger_mode: s.search_trigger_mode.clone(),
        tools_max_loops: s.tools_max_loops.clamp(1, 50),
        theme_accent: s.theme_accent.clone(),
        theme_mode: s.theme_mode.clone(),
    }
}

#[tauri::command]
pub fn settings_set_theme_accent(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    accent: String,
) -> CmdResult<()> {
    use tauri::Emitter;
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.theme_accent = accent.clone();
    settings.save(&db)?;
    let _ = app.emit("theme://changed", serde_json::json!({ "accent": accent }));
    Ok(())
}

#[tauri::command]
pub fn settings_set_theme_mode(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    mode: String,
) -> CmdResult<()> {
    use tauri::Emitter;
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.theme_mode = mode.clone();
    settings.save(&db)?;
    let _ = app.emit("theme://changed", serde_json::json!({ "mode": mode }));
    Ok(())
}

#[tauri::command]
pub fn settings_set_language(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    english: bool,
) -> CmdResult<()> {
    use tauri::Emitter;
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.language_english = english;
    settings.language_mode = if english { "en".into() } else { "zh".into() };
    crate::i18n::set_english(english);
    settings.save(&db)?;
    let _ = app.emit("lang://changed", serde_json::json!({ "english": english }));
    Ok(())
}

#[tauri::command]
pub fn settings_set_language_mode(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    mode: String,
) -> CmdResult<()> {
    use tauri::Emitter;
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.language_mode = match mode.as_str() {
        "en" => "en".into(),
        "zh" => "zh".into(),
        _ => "system".into(),
    };
    let english = settings.effective_english();
    settings.language_english = english;
    crate::i18n::set_english(english);
    settings.save(&db)?;
    let _ = app.emit("lang://changed", serde_json::json!({ "english": english }));
    Ok(())
}

#[tauri::command]
pub fn settings_set_notifications(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.notifications_enabled = value;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn settings_set_max_concurrent(state: State<'_, AppState>, value: i64) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.max_concurrent_workflows = value.clamp(1, 20);
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn settings_set_summary_model(
    state: State<'_, AppState>,
    id: Option<String>,
) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.summary_model_id = id;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn settings_set_search_result_count(state: State<'_, AppState>, value: i64) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.search_result_count = value.clamp(1, 20);
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn settings_set_search_trigger_mode(state: State<'_, AppState>, mode: String) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.search_trigger_mode = if mode == "always" { "always".into() } else { "auto".into() };
    settings.save(&db)?;
    Ok(())
}
