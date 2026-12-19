use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::error::CmdResult;
use crate::state::AppState;
use crate::tools::builtin::ToolPolicy;
use crate::tools::registry::{tool_infos, ToolInfo};

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ToolSchema {
    pub name: String,
    pub description: String,
    /// 参数 JSON Schema（字符串形式）
    pub parameters: String,
}

#[tauri::command]
pub fn tool_list(state: State<'_, AppState>) -> Vec<ToolInfo> {
    let settings = state.settings.lock().unwrap().clone();
    tool_infos(&settings)
}

/// 内置工具的 JSON Schema（供工作流检查器生成参数表）。
#[tauri::command]
pub fn tool_schemas(state: State<'_, AppState>) -> Vec<ToolSchema> {
    let settings = state.settings.lock().unwrap().clone();
    crate::tools::registry::builtin_definitions(&settings)
        .into_iter()
        .filter_map(|d| {
            let f = d.get("function")?;
            let name = f.get("name")?.as_str()?.to_string();
            let description = f.get("description").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let parameters = f.get("parameters").map(|p| p.to_string()).unwrap_or_else(|| "{}".into());
            Some(ToolSchema { name, description, parameters })
        })
        .collect()
}

#[tauri::command]
pub fn tool_set_enabled(state: State<'_, AppState>, name: String, enabled: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.tool_enabled.insert(name, enabled);
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn tool_set_policy(state: State<'_, AppState>, name: String, policy: ToolPolicy) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.tool_policy.insert(name, policy);
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn tool_set_max_loops(state: State<'_, AppState>, value: i64) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.tools_max_loops = value.clamp(1, 50);
    settings.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn tool_set_web_search(state: State<'_, AppState>, enabled: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut settings = state.settings.lock().unwrap();
    settings.web_search_enabled = enabled;
    settings.save(&db)?;
    Ok(())
}
