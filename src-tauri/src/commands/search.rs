use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::error::CmdResult;
use crate::search::config::{
    self, SearchConfig, SearchProviderKind, SearchTriggerMode,
};
use crate::search::models::SearchResult;
use crate::search::providers;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SearchConfigDto {
    pub provider_kind: SearchProviderKind,
    pub trigger_mode: SearchTriggerMode,
    pub searxng_base_url: String,
    pub custom_url_template: String,
    pub result_count: i64,
    pub fetch_body: bool,
    pub has_tavily_key: bool,
    pub has_firecrawl_key: bool,
}

#[tauri::command]
pub fn search_config_get(state: State<'_, AppState>) -> SearchConfigDto {
    let c = state.search_config.lock().unwrap().clone();
    SearchConfigDto {
        provider_kind: c.provider_kind,
        trigger_mode: c.trigger_mode,
        searxng_base_url: c.searxng_base_url,
        custom_url_template: c.custom_url_template,
        result_count: c.result_count,
        fetch_body: c.fetch_body,
        has_tavily_key: config::tavily_key().map(|k| !k.is_empty()).unwrap_or(false),
        has_firecrawl_key: config::firecrawl_key().map(|k| !k.is_empty()).unwrap_or(false),
    }
}

#[tauri::command]
pub fn search_config_set(state: State<'_, AppState>, config_in: SearchConfig) -> CmdResult<()> {
    let db = state.db.clone();
    let mut c = state.search_config.lock().unwrap();
    *c = config_in;
    c.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn search_config_set_key(
    state: State<'_, AppState>,
    kind: String,
    value: String,
) -> CmdResult<()> {
    let _ = state;
    match kind.as_str() {
        "tavily" => config::set_tavily_key(&value),
        "firecrawl" => config::set_firecrawl_key(&value),
        _ => {}
    }
    Ok(())
}

#[tauri::command]
pub async fn search_query(
    state: State<'_, AppState>,
    query: String,
    count: u32,
) -> CmdResult<Vec<SearchResult>> {
    let cfg = state.search_config.lock().unwrap().clone();
    let n = if count == 0 { cfg.result_count() } else { count };
    let results = providers::perform(&cfg, &query, n, &state.starry).await?;
    Ok(results)
}
