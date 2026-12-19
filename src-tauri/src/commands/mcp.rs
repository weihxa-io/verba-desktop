use std::collections::HashMap;

use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::error::CmdResult;
use crate::mcp::model::McpServerConfig;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct McpToolInfo {
    pub exposed_name: String,
    pub server_name: String,
    pub tool_name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct McpState {
    pub servers: Vec<McpServerConfig>,
    pub tools: Vec<McpToolInfo>,
    pub statuses: HashMap<String, String>,
    pub enabled: bool,
}

#[tauri::command]
pub async fn mcp_list(state: State<'_, AppState>) -> CmdResult<McpState> {
    let enabled = state.settings.lock().unwrap().mcp_enabled;
    let mcp = state.mcp.lock().await;
    Ok(McpState {
        servers: mcp.servers.clone(),
        tools: mcp
            .tools
            .iter()
            .map(|t| McpToolInfo {
                exposed_name: t.exposed_name.clone(),
                server_name: t.server_name.clone(),
                tool_name: t.tool_name.clone(),
                description: t.description.clone(),
            })
            .collect(),
        statuses: mcp.statuses.clone(),
        enabled,
    })
}

#[tauri::command]
pub async fn mcp_upsert(state: State<'_, AppState>, server: McpServerConfig) -> CmdResult<()> {
    let mut mcp = state.mcp.lock().await;
    if mcp.servers.iter().any(|s| s.id == server.id) {
        mcp.update(server)?;
    } else {
        mcp.add(server)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn mcp_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.mcp.lock().await.remove(&id)?;
    Ok(())
}

#[tauri::command]
pub async fn mcp_refresh(state: State<'_, AppState>) -> CmdResult<()> {
    let enabled = state.settings.lock().unwrap().mcp_enabled;
    state.mcp.lock().await.refresh(enabled).await;
    Ok(())
}

#[tauri::command]
pub fn mcp_set_enabled(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.mcp_enabled = value;
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub async fn mcp_call(
    state: State<'_, AppState>,
    exposed_name: String,
    arguments_json: String,
) -> CmdResult<String> {
    let mut mcp = state.mcp.lock().await;
    Ok(mcp.call_tool(&exposed_name, &arguments_json).await)
}
