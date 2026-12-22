use tauri::State;

use crate::error::CmdResult;
use crate::state::AppState;
use crate::store::models::{Conversation, Message, MessageStatus};

#[tauri::command]
pub fn conv_list(state: State<'_, AppState>) -> CmdResult<Vec<Conversation>> {
    Ok(state.db.load_conversations()?)
}

#[tauri::command]
pub fn conv_get(state: State<'_, AppState>, id: String) -> CmdResult<Option<Conversation>> {
    Ok(state.db.conversation_by_id(&id)?)
}

#[tauri::command]
pub fn conv_create(state: State<'_, AppState>, model_config_id: String) -> CmdResult<Conversation> {
    let conv = Conversation::new(model_config_id);
    state.db.upsert_conversation(&conv)?;
    Ok(conv)
}

#[tauri::command]
pub fn conv_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.db.delete_conversation(&id)?;
    Ok(())
}

#[tauri::command]
pub fn conv_delete_all(state: State<'_, AppState>) -> CmdResult<()> {
    state.db.delete_all_conversations()?;
    Ok(())
}

#[tauri::command]
pub fn conv_rename(state: State<'_, AppState>, id: String, title: String) -> CmdResult<()> {
    if let Some(mut conv) = state.db.conversation_by_id(&id)? {
        conv.title = title;
        conv.updated_at = crate::util::time::now_epoch();
        state.db.upsert_conversation(&conv)?;
    }
    Ok(())
}

#[tauri::command]
pub fn conv_set_model(
    state: State<'_, AppState>,
    id: String,
    model_config_id: String,
) -> CmdResult<()> {
    if let Some(mut conv) = state.db.conversation_by_id(&id)? {
        conv.model_config_id = model_config_id;
        state.db.upsert_conversation(&conv)?;
    }
    Ok(())
}

#[tauri::command]
pub fn conv_set_workspace(
    state: State<'_, AppState>,
    id: String,
    path: Option<String>,
) -> CmdResult<()> {
    if let Some(mut conv) = state.db.conversation_by_id(&id)? {
        conv.workspace_path = path.filter(|p| !p.trim().is_empty());
        state.db.upsert_conversation(&conv)?;
    }
    Ok(())
}

#[tauri::command]
pub fn conv_set_agent(
    state: State<'_, AppState>,
    id: String,
    agent_id: Option<String>,
) -> CmdResult<()> {
    if let Some(mut conv) = state.db.conversation_by_id(&id)? {
        conv.agent_id = agent_id.filter(|a| !a.trim().is_empty());
        state.db.upsert_conversation(&conv)?;
    }
    Ok(())
}

#[tauri::command]
pub fn conv_set_knowledge(
    state: State<'_, AppState>,
    id: String,
    enabled: Option<bool>,
) -> CmdResult<()> {
    if let Some(mut conv) = state.db.conversation_by_id(&id)? {
        conv.knowledge_enabled = enabled;
        state.db.upsert_conversation(&conv)?;
    }
    Ok(())
}

#[tauri::command]
pub fn conv_set_workspace_mode(
    state: State<'_, AppState>,
    id: String,
    mode: Option<String>,
) -> CmdResult<()> {
    if let Some(mut conv) = state.db.conversation_by_id(&id)? {
        conv.workspace_mode = mode.filter(|m| m == "plan" || m == "work");
        state.db.upsert_conversation(&conv)?;
    }
    Ok(())
}

#[tauri::command]
pub fn msg_append(
    state: State<'_, AppState>,
    conversation_id: String,
    message: Message,
) -> CmdResult<()> {
    let ord = state.db.message_count(&conversation_id)?;
    state.db.upsert_message(&message, &conversation_id, ord)?;
    if let Some(mut conv) = state.db.conversation_by_id(&conversation_id)? {
        conv.updated_at = crate::util::time::now_epoch();
        state.db.upsert_conversation(&conv)?;
    }
    Ok(())
}

#[tauri::command]
pub fn msg_update_content(
    state: State<'_, AppState>,
    id: String,
    content: String,
    status: Option<MessageStatus>,
) -> CmdResult<()> {
    state.db.update_message_content(&id, &content, status)?;
    Ok(())
}

#[tauri::command]
pub fn msg_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.db.delete_message(&id)?;
    Ok(())
}
