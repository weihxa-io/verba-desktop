use tauri::State;

use crate::error::CmdResult;
use crate::state::AppState;
use crate::store::models::UsageRecord;

#[tauri::command]
pub fn usage_list(state: State<'_, AppState>) -> CmdResult<Vec<UsageRecord>> {
    Ok(state.db.load_usage()?)
}
