use tauri::{Emitter, State};

use crate::error::CmdResult;
use crate::providers::keychain;
use crate::state::AppState;
use crate::store::models::{ModelConfig, Provider};

/// 通知所有窗口：服务商/模型已变更（主窗口据此刷新模型列表）。
fn notify_models_changed(app: &tauri::AppHandle) {
    let _ = app.emit("models://changed", serde_json::json!({}));
}

#[tauri::command]
pub fn provider_list(state: State<'_, AppState>) -> Vec<Provider> {
    state.providers.lock().unwrap().providers.clone()
}

#[tauri::command]
pub fn provider_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: String,
    base_url: String,
    api_key: String,
) -> CmdResult<Provider> {
    let p = state
        .providers
        .lock()
        .unwrap()
        .add_provider(&name, &base_url, &api_key)?;
    notify_models_changed(&app);
    Ok(p)
}

#[tauri::command]
pub fn provider_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    provider: Provider,
    new_key: Option<String>,
) -> CmdResult<()> {
    state
        .providers
        .lock()
        .unwrap()
        .update_provider(provider, new_key)?;
    notify_models_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn provider_delete(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.providers.lock().unwrap().remove_provider(&id)?;
    notify_models_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn model_list(state: State<'_, AppState>) -> Vec<ModelConfig> {
    state.providers.lock().unwrap().models.clone()
}

#[tauri::command]
pub fn model_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    display_name: String,
    provider_id: String,
    model_id: String,
    kind: crate::store::models::ModelKind,
) -> CmdResult<ModelConfig> {
    let model = ModelConfig {
        id: uuid::Uuid::new_v4().to_string(),
        display_name,
        provider_id,
        model_id,
        kind,
        supports_tools: true,
        created_at: crate::util::time::now_epoch(),
        system_prompt: String::new(),
        temperature: None,
        top_p: None,
        max_tokens: None,
        max_context_characters: 8000,
        settings_initialized: false,
        supports_vision: false,
        image_size: None,
    };
    let added = state.providers.lock().unwrap().add_model(model)?;
    notify_models_changed(&app);
    Ok(added)
}

#[tauri::command]
pub fn model_update(app: tauri::AppHandle, state: State<'_, AppState>, model: ModelConfig) -> CmdResult<()> {
    state.providers.lock().unwrap().update_model(model)?;
    notify_models_changed(&app);
    Ok(())
}

/// 新增或更新模型（按 id 判断）。
#[tauri::command]
pub fn model_upsert(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model: ModelConfig,
) -> CmdResult<ModelConfig> {
    let mut store = state.providers.lock().unwrap();
    if store.models.iter().any(|m| m.id == model.id) {
        store.update_model(model.clone())?;
    } else {
        store.add_model(model.clone())?;
    }
    drop(store);
    notify_models_changed(&app);
    Ok(model)
}

#[tauri::command]
pub fn model_delete(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.providers.lock().unwrap().remove_model(&id)?;
    notify_models_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn secret_present(state: State<'_, AppState>, provider_id: String) -> bool {
    let store = state.providers.lock().unwrap();
    store
        .provider(&provider_id)
        .map(|p| keychain::read(&p.keychain_account).map(|k| !k.is_empty()).unwrap_or(false))
        .unwrap_or(false)
}

#[tauri::command]
pub fn secret_set(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
    value: String,
) -> CmdResult<()> {
    let store = state.providers.lock().unwrap();
    let provider = store
        .provider(&provider_id)
        .ok_or_else(|| "服务商不存在".to_string())?;
    keychain::save(&provider.keychain_account, &value)?;
    drop(store);
    notify_models_changed(&app);
    Ok(())
}
