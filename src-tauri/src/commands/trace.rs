use tauri::State;

use crate::error::CmdResult;
use crate::state::AppState;
use crate::trace::{self, RunTrace};

#[tauri::command]
pub fn trace_get(state: State<'_, AppState>, run_id: String) -> CmdResult<Option<RunTrace>> {
    Ok(trace::load(&state.db, &run_id)?)
}
