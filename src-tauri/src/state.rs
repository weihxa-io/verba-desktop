//! 应用全局状态（Tauri managed state）。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::customtools::store::CustomToolStore;
use crate::mcp::manager::McpManager;
use crate::providers::store::ProvidersStore;
use crate::search::starry::StarryService;
use crate::settings::AppSettings;
use crate::store::db::VerbaDb;

/// 工具确认决策
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolDecision {
    Deny,
    AllowOnce,
    AllowSession,
    AllowAlways,
}

pub struct AppState {
    pub db: Arc<VerbaDb>,
    pub data_dir: PathBuf,
    pub providers: Mutex<ProvidersStore>,
    pub starry: StarryService,
    /// 进行中的流式请求：messageId -> 取消标志
    pub llm_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// 全局设置
    pub settings: Mutex<AppSettings>,
    /// 待确认的工具调用：callId -> (工具名, 决策回传)
    pub confirmations: Mutex<HashMap<String, (String, tokio::sync::oneshot::Sender<ToolDecision>)>>,
    /// 本会话已按工具授权
    pub session_allowed: Mutex<HashSet<String>>,
    /// 本会话一刀切
    pub session_allow_all: AtomicBool,
    /// 自定义工具
    pub custom: tokio::sync::Mutex<CustomToolStore>,
    /// MCP 管理器
    pub mcp: tokio::sync::Mutex<McpManager>,
    /// 本地知识库
    pub rag: tokio::sync::Mutex<crate::rag::store::RagStore>,
    /// 联网搜索配置
    pub search_config: Mutex<crate::search::config::SearchConfig>,
    /// 智能体
    pub agents: Mutex<crate::agents::AgentStore>,
    /// 护栏
    pub guardrails: Mutex<crate::guardrails::GuardrailStore>,
    /// 技能
    pub skills: Mutex<crate::skills::SkillStore>,
    pub skill_settings: Mutex<crate::skills::SkillSettings>,
    /// 图式工作流（DAG）
    pub graphs: Mutex<crate::workflow::graph::GraphStore>,
    /// 工作流运行中的人工确认：runId -> 是否继续
    pub workflow_confirms: Mutex<HashMap<String, tokio::sync::oneshot::Sender<bool>>>,
    /// 工作流并发上限信号量
    pub workflow_sem: Arc<tokio::sync::Semaphore>,
    /// 进行中的工作流运行：runId -> 取消标志
    pub workflow_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// compose_document 前端渲染回传：requestId -> 结果
    pub compose_renders: Mutex<HashMap<String, tokio::sync::oneshot::Sender<(bool, String)>>>,
    /// 应用句柄（用于需要 emit 的命令）
    pub app_handle: std::sync::OnceLock<tauri::AppHandle>,
}

impl AppState {
    pub fn new(db: VerbaDb, data_dir: PathBuf, proxy_env: HashMap<String, String>) -> Self {
        let db = Arc::new(db);
        let providers = ProvidersStore::new(db.clone(), data_dir.clone());
        let custom = CustomToolStore::new(db.clone(), data_dir.clone());
        let mcp = McpManager::new(db.clone(), data_dir.clone());
        let rag_db = crate::rag::db::RagDb::open(&data_dir.join("rag.sqlite"))
            .expect("打开 rag.sqlite 失败");
        let mut rag = crate::rag::store::RagStore::new(std::sync::Arc::new(rag_db))
            .expect("加载知识库失败");
        let settings = AppSettings::load(&db);
        rag.ocr_images = settings.rag_ocr_images;
        let search_config = crate::search::config::SearchConfig::load(&db);
        let agents = crate::agents::AgentStore::new(&db);
        let guardrails = crate::guardrails::GuardrailStore::new(&db);
        let skills = crate::skills::SkillStore::new(&data_dir);
        let skill_settings = crate::skills::SkillSettings::load(&db);
        crate::workflow::run_store::migrate_from_kv(&db);
        let graphs = crate::workflow::graph::GraphStore::new(&db);
        migrate_to_graph_model(&db);
        let concurrent = settings.max_concurrent_workflows.clamp(1, 20) as usize;
        crate::i18n::set_english(settings.effective_english());
        Self {
            db,
            data_dir,
            providers: Mutex::new(providers),
            starry: StarryService::new(proxy_env),
            llm_cancels: Mutex::new(HashMap::new()),
            settings: Mutex::new(settings),
            confirmations: Mutex::new(HashMap::new()),
            session_allowed: Mutex::new(HashSet::new()),
            session_allow_all: AtomicBool::new(false),
            custom: tokio::sync::Mutex::new(custom),
            mcp: tokio::sync::Mutex::new(mcp),
            rag: tokio::sync::Mutex::new(rag),
            search_config: Mutex::new(search_config),
            agents: Mutex::new(agents),
            guardrails: Mutex::new(guardrails),
            skills: Mutex::new(skills),
            skill_settings: Mutex::new(skill_settings),
            graphs: Mutex::new(graphs),
            workflow_confirms: Mutex::new(HashMap::new()),
            workflow_sem: Arc::new(tokio::sync::Semaphore::new(concurrent)),
            workflow_cancels: Mutex::new(HashMap::new()),
            compose_renders: Mutex::new(HashMap::new()),
            app_handle: std::sync::OnceLock::new(),
        }
    }
}

/// 一次性迁移到图式模型：清空旧「扁平」工作流与运行历史（对齐 Swift GraphStore.migrateFromLegacyIfNeeded）。
fn migrate_to_graph_model(db: &VerbaDb) {
    let legacy = std::path::PathBuf::new();
    let done = crate::store::kv::load::<bool>(db, "workflow.graphModel.v1", &legacy)
        .ok()
        .flatten()
        .unwrap_or(false);
    if done {
        return;
    }
    let _ = crate::store::kv::save::<Vec<i64>>(db, &Vec::new(), "workflows");
    let _ = db.clear_workflow_runs();
    let _ = crate::store::kv::save(db, &true, "workflow.graphModel.v1");
}
