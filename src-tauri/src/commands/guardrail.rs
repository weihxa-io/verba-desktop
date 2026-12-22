use tauri::State;

use crate::error::CmdResult;
use crate::guardrails::GuardrailRule;
use crate::state::AppState;

#[tauri::command]
pub fn guardrail_list(state: State<'_, AppState>) -> Vec<GuardrailRule> {
    state.guardrails.lock().unwrap().rules.clone()
}

#[tauri::command]
pub fn guardrail_upsert(state: State<'_, AppState>, rule: GuardrailRule) -> CmdResult<()> {
    let db = state.db.clone();
    let mut store = state.guardrails.lock().unwrap();
    store.upsert(rule)?;
    store.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn guardrail_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let db = state.db.clone();
    let mut store = state.guardrails.lock().unwrap();
    store.remove(&id)?;
    store.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn guardrail_enabled(state: State<'_, AppState>) -> bool {
    state.settings.lock().unwrap().guardrails_enabled
}

#[tauri::command]
pub fn guardrail_set_enabled(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.guardrails_enabled = value;
    settings.save(&db)?;
    Ok(())
}
