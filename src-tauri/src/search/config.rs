//! 联网搜索配置。移植自 SearchConfigStore.swift。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::AppResult;
use crate::providers::keychain;
use crate::store::db::VerbaDb;
use crate::store::kv;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SearchProviderKind {
    None,
    Bundled,
    Firecrawl,
    Duckduckgo,
    Tavily,
    Searxng,
    Custom,
}
impl Default for SearchProviderKind {
    fn default() -> Self {
        SearchProviderKind::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SearchTriggerMode {
    Auto,
    Always,
}
impl Default for SearchTriggerMode {
    fn default() -> Self {
        SearchTriggerMode::Auto
    }
}

const TAVILY_ACCOUNT: &str = "search.tavily.apiKey";
const FIRECRAWL_ACCOUNT: &str = "search.firecrawl.apiKey";

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchConfig {
    pub provider_kind: SearchProviderKind,
    pub trigger_mode: SearchTriggerMode,
    pub searxng_base_url: String,
    pub custom_url_template: String,
    pub result_count: i64,
    pub fetch_body: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            provider_kind: SearchProviderKind::None,
            trigger_mode: SearchTriggerMode::Auto,
            searxng_base_url: String::new(),
            custom_url_template: String::new(),
            result_count: 5,
            fetch_body: false,
        }
    }
}

impl SearchConfig {
    pub fn load(db: &VerbaDb) -> Self {
        let legacy = std::path::PathBuf::new();
        kv::load::<SearchConfig>(db, "search", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default()
    }
    pub fn save(&self, db: &VerbaDb) -> AppResult<()> {
        kv::save(db, self, "search")
    }
    pub fn result_count(&self) -> u32 {
        self.result_count.clamp(1, 20) as u32
    }
}

pub fn tavily_key() -> Option<String> {
    keychain::read(TAVILY_ACCOUNT)
}
pub fn set_tavily_key(value: &str) {
    if value.trim().is_empty() {
        keychain::delete(TAVILY_ACCOUNT);
    } else {
        let _ = keychain::save(TAVILY_ACCOUNT, value.trim());
    }
}
pub fn firecrawl_key() -> Option<String> {
    keychain::read(FIRECRAWL_ACCOUNT)
}
pub fn set_firecrawl_key(value: &str) {
    if value.trim().is_empty() {
        keychain::delete(FIRECRAWL_ACCOUNT);
    } else {
        let _ = keychain::save(FIRECRAWL_ACCOUNT, value.trim());
    }
}
