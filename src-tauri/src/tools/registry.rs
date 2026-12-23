//! 工具注册表：清单、开关、定义组装与执行分发（内置 / 自定义 / MCP / 技能 / 智能体 / 工作流）。

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::agents::AgentConfig;
use crate::mcp::manager::McpManager;
use crate::progress::Reporter;
use crate::settings::AppSettings;
use crate::state::AppState;
use crate::tools::builtin::{Builtin, ToolPolicy};
use crate::tools::context::ToolContext;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    pub display_name: String,
    pub enabled: bool,
    pub policy: ToolPolicy,
    pub gated_by_search: bool,
}

pub fn tool_infos(settings: &AppSettings) -> Vec<ToolInfo> {
    Builtin::ALL
        .iter()
        .map(|t| ToolInfo {
            name: t.name().to_string(),
            display_name: t.display_name(),
            enabled: settings.is_tool_enabled(*t),
            policy: settings.policy(*t),
            gated_by_search: t.gated_by_search(),
        })
        .collect()
}

pub fn builtin_definitions(settings: &AppSettings) -> Vec<serde_json::Value> {
    Builtin::ALL
        .iter()
        .filter(|t| settings.is_tool_enabled(**t))
        .filter(|t| !t.gated_by_search() || settings.web_search_enabled)
        .filter(|t| !t.requires_image_model() || settings.image_model_id.is_some())
        .map(|t| t.definition())
        .collect()
}

/// 组装完整工具定义（内置 + 技能 + 智能体 + 自定义 + MCP）。
pub async fn all_definitions(
    state: &AppState,
    settings: &AppSettings,
    agent: Option<&AgentConfig>,
) -> Vec<serde_json::Value> {
    let mut defs: Vec<serde_json::Value> = builtin_definitions(settings);

    // 智能体工具收窄
    if let Some(a) = agent {
        if let Some(scoped) = &a.tool_ids {
            let keep: HashSet<&String> = scoped.iter().collect();
            defs.retain(|d| {
                d.get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|n| n.as_str())
                    .map(|n| keep.contains(&n.to_string()))
                    .unwrap_or(false)
            });
        }
    }

    // 技能工具
    let (skills_enabled, allow_scripts) = {
        let s = state.skill_settings.lock().unwrap();
        (s.enabled, s.allow_scripts)
    };
    if skills_enabled {
        defs.push(load_skill_def());
        defs.push(read_skill_resource_def());
        if allow_scripts {
            defs.push(run_skill_script_def());
        }
    }

    // 智能体能力工具
    if let Some(a) = agent {
        if a.delegation {
            defs.push(delegate_def());
            let agent_count = state.agents.lock().unwrap().agents.len();
            if agent_count > 1 {
                defs.push(handoff_def());
            }
        }
    }

    // 工作流工具
    {
        let has = {
            let builtin = crate::workflow::graph::builtin_graphs();
            !builtin.is_empty() || !state.graphs.lock().unwrap().user.is_empty()
        };
        if has {
            defs.push(run_workflow_def());
        }
    }

    {
        let custom = state.custom.lock().await;
        defs.extend(custom.definitions(
            settings.customtools_enabled,
            settings.customtools_allow_shell,
        ));
    }
    {
        let mcp = state.mcp.lock().await;
        defs.extend(mcp.definitions(settings.mcp_enabled));
    }
    defs
}

pub async fn execute_call(
    state: &AppState,
    call: &crate::store::models::ToolCall,
    context: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    match call.name.as_str() {
        "web_search" => return web_search_tool(state, &call.arguments, reporter).await,
        "search_knowledge" => return rag_search_tool(state, &call.arguments).await,
        "save_to_knowledge" => return rag_save_tool(state, &call.arguments).await,
        "generate_image" => {
            return generate_image_tool(state, &call.arguments, reporter, cancel).await
        }
        "compose_document" => {
            return crate::tools::compose::compose_document_tool(state, &call.arguments, reporter)
                .await
        }
        "fetch_font" => return fetch_font_tool(state, &call.arguments, reporter).await,
        "load_skill" => return load_skill_tool(state, &call.arguments),
        "read_skill_resource" => return read_skill_resource_tool(state, &call.arguments),
        "run_workflow" => return run_workflow_tool(state, &call.arguments, context).await,
        "run_task" => {
            let saved = {
                let s = state.settings.lock().unwrap();
                context
                    .workspace_root
                    .as_ref()
                    .and_then(|r| s.command_configs.get(&r.to_string_lossy().to_string()).cloned())
            };
            return crate::tools::builtin::command::run_task_with(
                &call.arguments, context, reporter, cancel, saved,
            )
            .await;
        }
        "run_skill_script" => {
            return run_skill_script_tool(state, &call.arguments, context, reporter, cancel).await
        }
        "delegate" => return delegate_tool(state, &call.arguments, context, reporter, cancel).await,
        "handoff" => {
            return "（智能体交接：请在下一轮由目标智能体继续。）".to_string();
        }
        _ => {}
    }

    if let Some(tool) = Builtin::from_name(&call.name) {
        return tool
            .execute(&call.arguments, context, reporter, cancel, &state.starry)
            .await;
    }
    if call.name.starts_with("custom__") {
        let settings = state.settings.lock().unwrap().clone();
        let custom = state.custom.lock().await;
        return custom
            .call(
                &call.name,
                &call.arguments,
                context,
                reporter,
                cancel,
                settings.customtools_enabled,
                settings.customtools_allow_shell,
            )
            .await;
    }
    if McpManager::is_mcp_tool(&call.name) {
        let mut mcp = state.mcp.lock().await;
        return mcp.call_tool(&call.name, &call.arguments).await;
    }
    format!("未知工具：{}", call.name)
}

pub fn default_auto(name: &str) -> bool {
    Builtin::from_name(name)
        .map(|t| t.default_policy() == ToolPolicy::Auto)
        .unwrap_or(true)
}

// ---------- 额外工具定义 ----------

fn load_skill_def() -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": "load_skill",
            "description": "载入某个技能的完整指令。当任务匹配某个技能时调用，之后严格遵循其指令。",
            "parameters": { "type": "object", "properties": { "name": { "type": "string", "description": "技能名称（见技能目录）" } }, "required": ["name"] }
        }
    })
}
fn read_skill_resource_def() -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": "read_skill_resource",
            "description": "读取某个技能目录内的资源文件内容。",
            "parameters": { "type": "object", "properties": { "skill": { "type": "string" }, "file": { "type": "string" } }, "required": ["skill", "file"] }
        }
    })
}
fn delegate_def() -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": "delegate",
            "description": "把一个相对独立的子任务委派给子代理执行，返回其结果供你综合。可选指定某个智能体承担该子任务。",
            "parameters": { "type": "object", "properties": {
                "task": { "type": "string" },
                "agent": { "type": "string", "description": "可选，子代理使用的智能体名称" }
            }, "required": ["task"] }
        }
    })
}
fn handoff_def() -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": "handoff",
            "description": "把本次对话交接给另一个更合适的智能体（传入其名称）。交接后将由该智能体继续处理。",
            "parameters": { "type": "object", "properties": { "agent": { "type": "string", "description": "目标智能体名称" } }, "required": ["agent"] }
        }
    })
}
fn run_skill_script_def() -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": "run_skill_script",
            "description": "运行某个技能目录内的脚本文件（仅用户技能）。已启用脚本执行时才可用。",
            "parameters": { "type": "object", "properties": {
                "skill": { "type": "string" }, "script": { "type": "string" }, "args": { "type": "string" }
            }, "required": ["skill", "script"] }
        }
    })
}
fn run_workflow_def() -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": "run_workflow",
            "description": "按名称运行一个已定义的工作流，返回其步骤指令，请依次执行。",
            "parameters": { "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] }
        }
    })
}

// ---------- 额外工具执行 ----------

fn load_skill_tool(state: &AppState, arguments: &str) -> String {
    let Some(name) = crate::tools::args::string(arguments, "name") else {
        return "载入失败：name 为空".to_string();
    };
    let store = state.skills.lock().unwrap();
    let skill = store
        .find(&name)
        .or_else(|| store.skills.iter().find(|s| s.name == name));
    match skill {
        Some(s) => format!("【技能：{}】请严格遵循以下指令：\n\n{}", s.name, s.instructions),
        None => format!("未找到技能：{name}"),
    }
}

fn read_skill_resource_tool(state: &AppState, arguments: &str) -> String {
    let Some(skill) = crate::tools::args::string(arguments, "skill") else {
        return "读取失败：skill 为空".to_string();
    };
    let Some(file) = crate::tools::args::string(arguments, "file") else {
        return "读取失败：file 为空".to_string();
    };
    let store = state.skills.lock().unwrap();
    match store.read_resource(&skill, &file) {
        Some(content) => content,
        None => format!("未找到资源：{skill}/{file}"),
    }
}

async fn run_workflow_tool(
    state: &AppState,
    arguments: &str,
    _context: &ToolContext,
) -> String {
    let Some(name) = crate::tools::args::string(arguments, "name") else {
        return "运行失败：name 为空".to_string();
    };
    let mut list = crate::workflow::graph::builtin_graphs();
    list.extend(state.graphs.lock().unwrap().user.clone());
    match list.into_iter().find(|g| g.name == name) {
        Some(g) => format!(
            "工作流《{}》将由图式引擎执行。请在「工作流」分区运行，或直接运行该工作流。",
            g.name
        ),
        None => format!("未找到工作流：{name}"),
    }
}


async fn delegate_tool(
    state: &AppState,
    arguments: &str,
    context: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    let Some(task) = crate::tools::args::string(arguments, "task") else {
        return "委派失败：task 为空".to_string();
    };
    let Some(env) = context.run.clone() else {
        return "无法委派：缺少运行上下文。".to_string();
    };
    if env.is_sub {
        return "（子代理内不再继续委派。）".to_string();
    }

    // 可指定某个智能体承担子任务（用其绑定模型）
    let mut sub_env = (*env).clone();
    sub_env.is_sub = true;
    if let Some(name) = crate::tools::args::string(arguments, "agent") {
        let model_id = {
            let store = state.agents.lock().unwrap();
            store
                .agents
                .iter()
                .find(|a| a.name == name)
                .and_then(|a| a.model_config_id.clone())
        };
        if let Some(mid) = model_id {
            let ps = state.providers.lock().unwrap();
            if let Some(m) = ps.model(&mid) {
                if let Some(p) = ps.provider(&m.provider_id) {
                    if let Some(k) = ps.get_key(p) {
                        sub_env.endpoint = crate::providers::store::chat_endpoint(p);
                        sub_env.api_key = k;
                        sub_env.model_id = m.model_id.clone();
                    }
                }
            }
        }
    }
    let sub_env = Arc::new(sub_env);

    let settings = state.settings.lock().unwrap().clone();
    let defs = all_definitions(state, &settings, None).await;
    let tools = if defs.is_empty() { None } else { Some(defs) };

    let sub_ctx = ToolContext {
        workspace_root: context.workspace_root.clone(),
        allow_write: context.allow_write,
        allow_shell: context.allow_shell,
        run: Some(sub_env.clone()),
    };

    let system = format!(
        "你是执行子任务的子代理。请完成下面这个相对独立的子任务，并直接给出简洁、可用的结果，\
         不要反问，也不要把任务再委派出去。\n\n工作区约束：{}",
        context
            .workspace_root
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "（无）".to_string())
    );
    let mut messages = vec![
        crate::store::models::Message::new(crate::store::models::MessageRole::System, system),
        crate::store::models::Message::new(crate::store::models::MessageRole::User, task.clone()),
    ];

    reporter.status(Some("正在委派子任务…".to_string()));

    let mut final_text = String::new();
    let mut total_calls = 0usize;
    const MAX_CALLS: usize = 8;
    for _ in 0..env.max_loops {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let params = crate::llm::types::StreamParams {
            endpoint: sub_env.endpoint.clone(),
            api_key: sub_env.api_key.clone(),
            model: sub_env.model_id.clone(),
            messages: messages.clone(),
            temperature: None,
            max_tokens: None,
            top_p: None,
            tools: tools.clone(),
        };
        let mut rx = crate::llm::sse::stream_chat(params);
        let mut content = String::new();
        let mut calls = Vec::new();
        while let Some(ev) = rx.recv().await {
            match ev {
                Ok(crate::llm::types::StreamEvent::Content(t)) => content.push_str(&t),
                Ok(crate::llm::types::StreamEvent::ToolCall(c)) => calls.push(c),
                Ok(_) => {}
                Err(e) => {
                    return format!("子代理出错：{e}");
                }
            }
        }
        if !content.trim().is_empty() {
            final_text = content.clone();
            messages.push(crate::store::models::Message::new(
                crate::store::models::MessageRole::Assistant,
                content,
            ));
        }
        if calls.is_empty() {
            break;
        }
        total_calls += calls.len();
        if total_calls > MAX_CALLS {
            break;
        }
        let mut am = crate::store::models::Message::new(crate::store::models::MessageRole::Assistant, "");
        am.tool_calls = Some(calls.clone());
        messages.push(am);
        for call in calls {
            let result =
                Box::pin(execute_call(state, &call, &sub_ctx, reporter, cancel.clone())).await;
            let mut tm = crate::store::models::Message::new(crate::store::models::MessageRole::Tool, result);
            tm.tool_call_id = Some(call.id);
            tm.name = Some(call.name);
            messages.push(tm);
        }
    }
    reporter.status(None);

    if final_text.trim().is_empty() {
        "子代理未返回结果。".to_string()
    } else {
        format!("子任务结果：\n{final_text}")
    }
}

async fn run_skill_script_tool(
    state: &AppState,
    arguments: &str,
    _context: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    if !state.skill_settings.lock().unwrap().allow_scripts {
        return "技能脚本未启用（可在「技能」中开启）。".to_string();
    }
    let Some(skill_id) = crate::tools::args::string(arguments, "skill") else {
        return "运行失败：skill 为空".to_string();
    };
    let Some(script) = crate::tools::args::string(arguments, "script") else {
        return "运行失败：script 为空".to_string();
    };
    let (dir, is_user, resources) = {
        let s = state.skills.lock().unwrap();
        match s.find(&skill_id) {
            Some(sk) => (
                sk.directory.clone(),
                sk.source == crate::skills::SkillSource::User,
                sk.resources.clone(),
            ),
            None => return format!("未找到技能：{skill_id}"),
        }
    };
    if !is_user {
        return "内置技能不支持脚本执行。".to_string();
    }
    // 沙箱校验：脚本名不得含路径分隔符/上跳，且必须是技能声明的资源
    if script.contains('/') || script.contains('\\') || script.contains("..") {
        return "脚本名非法（不得包含路径分隔符）。".to_string();
    }
    if !resources.iter().any(|r| r == &script) {
        return "该脚本不是技能声明的资源。".to_string();
    }
    let script_path = std::path::Path::new(&dir).join(&script);
    if !script_path.exists() {
        return format!("脚本不存在：{}", script_path.display());
    }
    let args_extra = crate::tools::args::string(arguments, "args").unwrap_or_default();
    let cmd = format!("\"{}\" {}", script_path.display(), args_extra);
    reporter.status(Some("正在运行技能脚本…".to_string()));
    let out = crate::workspace::shell::execute(
        &cmd,
        std::path::Path::new(&dir),
        &dir,
        crate::workspace::shell::DEFAULT_TIMEOUT,
        reporter,
        cancel,
    )
    .await;
    reporter.status(None);
    out
}

// ---------- 联网 / 知识库 ----------

async fn web_search_tool(state: &AppState, arguments: &str, reporter: &Reporter) -> String {
    let Some(query) = crate::tools::args::string(arguments, "query") else {
        return crate::i18n::t("搜索失败：查询参数为空", "Search failed: empty query").to_string();
    };
    let cfg = state.search_config.lock().unwrap().clone();
    reporter.status(Some(format!(
        "{}：{}",
        crate::i18n::t("正在联网搜索", "Searching the web"),
        query
    )));
    let result =
        crate::search::providers::perform(&cfg, &query, cfg.result_count(), &state.starry).await;
    match result {
        Ok(mut results) => {
            // 可选：对前若干条做正文抓取（Firecrawl，非内置引擎时）
            if cfg.fetch_body
                && cfg.provider_kind != crate::search::config::SearchProviderKind::Bundled
            {
                for r in results.iter_mut().take(2) {
                    if let Some(body) = crate::search::providers::scrape(&r.url).await {
                        r.content = body;
                    }
                }
            }
            reporter.status(None);
            crate::tools::builtin::web::format_results(&results)
        }
        Err(e) => {
            reporter.status(None);
            format!("{}：{}", crate::i18n::t("搜索失败", "Search failed"), e)
        }
    }
}

async fn rag_search_tool(state: &AppState, arguments: &str) -> String {
    let Some(query) = crate::tools::args::string(arguments, "query") else {
        return "检索失败：query 为空".to_string();
    };
    let Some(ctx) = crate::commands::rag::resolve_embedding(state) else {
        return "知识库未启用或未配置向量模型（可在「本地知识库」中设置）。".to_string();
    };
    let mut rag = state.rag.lock().await;
    match rag.context(&query, &ctx).await {
        Some(c) => c,
        None => "未在本地知识库中找到相关内容。".to_string(),
    }
}

async fn rag_save_tool(state: &AppState, arguments: &str) -> String {
    let Some(content) = crate::tools::args::string(arguments, "content") else {
        return "保存失败：content 为空".to_string();
    };
    let title = crate::tools::args::string(arguments, "title").unwrap_or_default();
    let Some(ctx) = crate::commands::rag::resolve_embedding(state) else {
        return "知识库未启用或未配置向量模型（可在「本地知识库」中设置）。".to_string();
    };
    let mut rag = state.rag.lock().await;
    if rag.save_note(&title, &content, &ctx).await {
        format!(
            "已存入知识库：{}",
            if title.is_empty() { "笔记".to_string() } else { title }
        )
    } else {
        "保存到知识库失败。".to_string()
    }
}

// ---------- 图片生成 ----------

/// 比例 → 适度尺寸（均在多数厂商上限内）。
fn aspect_size(raw: &str) -> Option<&'static str> {
    match raw.replace(' ', "").to_lowercase().as_str() {
        "1:1" | "1/1" | "square" => Some("1024x1024"),
        "3:2" => Some("1200x800"),
        "2:3" => Some("800x1200"),
        "4:3" => Some("1152x864"),
        "3:4" => Some("864x1152"),
        "16:9" => Some("1344x768"),
        "9:16" => Some("768x1344"),
        _ => None,
    }
}

/// 百分号编码路径（保留 unreserved 与 '/'）。
/// Windows 绝对路径（C:\...）会补前导 '/' 使其落在 URL path 段而非 authority 段（协议处理器会剥掉）。
fn encode_path(p: &str) -> String {
    let mut out = String::with_capacity(p.len() + 1);
    // Windows 盘符路径：补前导 /（verba-file://C%3A... 会把整段当 host）
    if p.as_bytes().first().is_some_and(|c| c.is_ascii_alphabetic())
        && p.as_bytes().get(1) == Some(&b':')
    {
        out.push('/');
    }
    for b in p.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '/') {
            out.push(c);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn generate_image_tool(
    state: &AppState,
    arguments: &str,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    const MAX_COUNT: usize = 8;
    let single = crate::tools::args::string(arguments, "prompt");
    let arr: Vec<String> = crate::tools::args::value(arguments, "prompts")
        .and_then(|v| v.as_array().cloned())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if single.is_none() && arr.is_empty() {
        return "生成失败：图片描述为空".to_string();
    }
    let prompts: Vec<String> = if !arr.is_empty() {
        arr.into_iter().take(MAX_COUNT).collect()
    } else {
        let n = crate::tools::args::value(arguments, "count")
            .and_then(|v| v.as_i64())
            .unwrap_or(1)
            .clamp(1, MAX_COUNT as i64) as usize;
        vec![single.unwrap_or_default(); n]
    };

    // 解析默认图片模型
    let (model_id, base_url, api_key, model_default_size, parallel, provider_id, provider_name, model_config_id, display_name) = {
        let s = state.settings.lock().unwrap();
        let mid = match s.image_model_id.clone() {
            Some(m) if !m.is_empty() => m,
            _ => {
                return "尚未配置可用的图片模型，请在「设置 → 模型」中添加图片模型并设为默认。"
                    .to_string()
            }
        };
        let ps = state.providers.lock().unwrap();
        let Some(model) = ps.model(&mid) else {
            return "默认图片模型不存在，请在设置中重新选择。".to_string();
        };
        let Some(provider) = ps.provider(&model.provider_id) else {
            return "默认图片模型的服务商不存在。".to_string();
        };
        let key = ps.get_key(provider).unwrap_or_default();
        (
            model.model_id.clone(),
            provider.base_url.clone(),
            key,
            model.image_size.clone(),
            s.parallel_limit() as usize,
            provider.id.clone(),
            provider.name.clone(),
            mid.clone(),
            model.display_name.clone(),
        )
    };

    let size = crate::tools::args::string(arguments, "size")
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            crate::tools::args::string(arguments, "aspect").and_then(|a| aspect_size(&a).map(String::from))
        })
        .or(model_default_size)
        .unwrap_or_else(|| "1024x1024".to_string());

    let should_save = crate::tools::args::value(arguments, "save")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    reporter.status(Some(if prompts.len() > 1 {
        format!("正在生成 {} 张图片…", prompts.len())
    } else {
        "正在生成图片…".to_string()
    }));

    let dir = crate::platform::image::images_dir(&state.data_dir);
    let sem = Arc::new(tokio::sync::Semaphore::new(parallel.max(1)));
    let mut set = tokio::task::JoinSet::new();
    for (idx, prompt) in prompts.iter().enumerate() {
        let sem = sem.clone();
        let base_url = base_url.clone();
        let api_key = api_key.clone();
        let model_id = model_id.clone();
        let size = size.clone();
        let dir = dir.clone();
        let prompt = prompt.clone();
        set.spawn(async move {
            let _permit = sem.acquire().await.ok();
            // 带索引返回：并发完成顺序不定，最终必须按发起顺序对齐（保证图文对应）
            let (p, usage) =
                match crate::platform::image::generate(&base_url, &api_key, &model_id, &prompt, &size)
                    .await
                {
                    Ok((bytes, usage)) => (crate::platform::image::save_png(&dir, &bytes).ok(), usage),
                    Err(_) => (None, None),
                };
            (idx, p, usage)
        });
    }
    let mut results: Vec<(usize, Option<std::path::PathBuf>, Option<(i64, i64)>)> = Vec::new();
    while let Some(r) = set.join_next().await {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        if let Ok(pair) = r {
            results.push(pair);
        }
    }
    // 按发起顺序重排（join_next 返回的是完成顺序）
    results.sort_by_key(|(i, _, _)| *i);
    let paths: Vec<std::path::PathBuf> = results.iter().filter_map(|(_, p, _)| p.clone()).collect();
    let failed: Vec<usize> = results
        .iter()
        .filter(|(_, p, _)| p.is_none())
        .map(|(i, _, _)| *i + 1)
        .collect();
    reporter.status(None);

    // 用量统计：优先服务端 usage；API 未返回时按成功项的 prompt 估算（与对话路径兜底语义一致）
    {
        let mut p_total = 0i64;
        let mut c_total = 0i64;
        let mut estimated = false;
        for (i, p, usage) in &results {
            if p.is_none() {
                continue;
            }
            match usage {
                Some((pt, ct)) => {
                    p_total += pt;
                    c_total += ct;
                }
                None => {
                    if let Some(prompt) = prompts.get(*i) {
                        p_total += crate::usage::estimate_text(prompt);
                        estimated = true;
                    }
                }
            }
        }
        if p_total > 0 || c_total > 0 {
            let _ = crate::usage::record(
                &state.db,
                &provider_id,
                &provider_name,
                &model_config_id,
                &display_name,
                p_total,
                c_total,
                estimated,
            );
        }
    }

    if paths.is_empty() {
        return "生成图片失败。".to_string();
    }

    if should_save {
        let out = crate::tools::builtin::file::output_directory();
        let _ = std::fs::create_dir_all(&out);
        for p in &paths {
            if let Some(name) = p.file_name() {
                let _ = std::fs::copy(p, out.join(name));
            }
        }
    }

    let mut lines: Vec<String> = Vec::new();
    lines.push(if prompts.len() > 1 {
        format!(
            "已生成 {}/{} 张图片（尺寸 {}），按请求顺序编号：",
            paths.len(),
            prompts.len(),
            size
        )
    } else {
        format!("已生成图片（尺寸 {}）：", size)
    });
    // 编号列表：编号即请求顺序（第 N 个 prompt → 第 N 张图），失败项显式占位防止错位
    for (idx, p, _) in &results {
        match p {
            Some(p) => {
                let encoded = encode_path(&p.to_string_lossy());
                lines.push(format!("{}. ![生成的图片](verba-file://{encoded})", idx + 1));
            }
            None => lines.push(format!("{}. （第 {} 张生成失败）", idx + 1, idx + 1)),
        }
    }
    let mut manifest = vec![
        "【图片文件】（与上面编号一一对应；可在 compose_document 中直接引用这些文件名，请勿重复生成）".to_string(),
    ];
    for (idx, p, _) in &results {
        match p {
            Some(p) => {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                manifest.push(format!("{}. {}", idx + 1, name));
            }
            None => manifest.push(format!("{}. （生成失败）", idx + 1)),
        }
    }
    lines.push(manifest.join("\n"));
    if !failed.is_empty() {
        lines.push(format!("注意：第 {} 张生成失败，其余编号顺序不受影响。", failed.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("、")));
    }
    if should_save {
        lines.push("（已另存一份到「知言输出」）".to_string());
    }
    lines.join("\n\n")
}

// ---------- 字体下载 ----------

fn font_mime(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

pub(crate) fn font_format(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "woff2" => "woff2",
        "woff" => "woff",
        "ttf" => "truetype",
        "otf" => "opentype",
        _ => "woff2",
    }
}

/// 内置「字体名 → fontsource 包 id / 字体族名」映射。
const KNOWN_FONTS: &[(&[&str], &str, &str)] = &[
    (&["站酷快乐体", "zcool kuaile", "zcool-kuaile"], "zcool-kuaile", "ZCOOL KuaiLe"),
    (&["站酷庆科黄油体", "zcool qingke huangyou", "zcool-qingke-huangyou"], "zcool-qingke-huangyou", "ZCOOL QingKe HuangYou"),
    (&["站酷小薇", "zcool xiaowei", "zcool-xiaowei"], "zcool-xiaowei", "ZCOOL XiaoWei"),
    (&["马善政", "ma shan zheng", "ma-shan-zheng"], "ma-shan-zheng", "Ma Shan Zheng"),
    (&["龙藏", "long cang", "long-cang"], "long-cang", "Long Cang"),
    (&["刘建毛草", "liu jian mao cao", "liu-jian-mao-cao"], "liu-jian-mao-cao", "Liu Jian Mao Cao"),
    (&["志莽行书", "zhi mang xing", "zhi-mang-xing"], "zhi-mang-xing", "Zhi Mang Xing"),
    (&["思源黑体", "noto sans sc", "noto-sans-sc"], "noto-sans-sc", "Noto Sans SC"),
    (&["思源宋体", "noto serif sc", "noto-serif-sc"], "noto-serif-sc", "Noto Serif SC"),
];

const FONT_MIRRORS: &[&str] = &[
    "https://fastly.jsdelivr.net/npm/",
    "https://gcore.jsdelivr.net/npm/",
    "https://cdn.jsdmirror.com/npm/",
    "https://cdn.jsdelivr.net/npm/",
];

async fn fetch_font_tool(state: &AppState, arguments: &str, reporter: &Reporter) -> String {
    let family_arg = crate::tools::args::string(arguments, "family");
    let url_arg = crate::tools::args::string(arguments, "url");

    // 解析：slug、CSS 族名、候选下载地址
    let (slug, css_family, candidates, family_input): (String, String, Vec<String>, String) =
        if let Some(u) = url_arg.clone() {
            if !u.starts_with("https://") {
                return "下载失败：字体地址需以 https 开头。".to_string();
            }
            let file = u.rsplit('/').next().unwrap_or("font").to_string();
            let slug = file.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(file);
            let fam = family_arg.clone().unwrap_or_else(|| slug.clone());
            (
                slug.clone(),
                fam.clone(),
                vec![u],
                fam,
            )
        } else if let Some(fam) = family_arg.clone() {
            match resolve_known_font(&fam) {
                Some((slug, css_family, candidates)) => (slug, css_family, candidates, fam),
                None => {
                    return format!(
                        "未识别字体「{fam}」。可用的内置字体：站酷快乐体 / 站酷庆科黄油体 / 站酷小薇 / 马善政 / 龙藏 / 刘建毛草 / 志莽行书 / 思源黑体 / 思源宋体；或直接传字体文件 url。"
                    );
                }
            }
        } else {
            return "下载失败：请提供 family（字体名）或 url（字体文件地址）。".to_string();
        };

    // 先查本地缓存（命中不联网）
    if let Some(path) = crate::platform::font::existing(&state.data_dir, &slug) {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("woff2");
        return font_result(&css_family, &path.display().to_string(), ext, &slug);
    }

    reporter.status(Some(format!("正在下载字体 {family_input}…")));
    let got = download_font_to_cache(&state.data_dir, &slug, &candidates).await;
    reporter.status(None);
    match got {
        Some((path, ext)) => font_result(&css_family, &path.display().to_string(), &ext, &slug),
        None => format!(
            "字體「{family_input}」下载失败（镜像均不可用）。请改用系统圆体/楷体字体栈，不要卡住。"
        ),
    }
}

/// 内置映射：字体族名 → (fontsource slug, CSS 族名, 包内候选路径)。
fn resolve_known_font(family: &str) -> Option<(String, String, Vec<String>)> {
    let lower = family.to_lowercase();
    KNOWN_FONTS
        .iter()
        .find(|(keys, _, _)| keys.iter().any(|k| lower.contains(&k.to_lowercase())))
        .map(|(_, id, css)| {
            (
                id.to_string(),
                css.to_string(),
                vec![format!("/files/{id}-chinese-simplified-400-normal.woff2")],
            )
        })
}

/// 系统自带字体（无需下载/内联）。
fn is_system_font(lower: &str) -> bool {
    const SYSTEM: &[&str] = &[
        "sans-serif", "serif", "monospace", "cursive", "fantasy", "system-ui", "ui-", "-apple-system",
        "pingfang", "hiragino", "yuanti", "youyuan", "heiti", "songti", "kaiti", "fangsong",
        "arial", "helvetica", "times", "georgia", "verdana", "simsun", "simhei", "microsoft", "yahei",
        "雅黑", "宋体", "黑体", "楷体", "仿宋", "圆体", "苹方",
    ];
    SYSTEM.iter().any(|s| lower.contains(s))
}

/// 从镜像下载字体到本地缓存，返回 (路径, 扩展名)。
async fn download_font_to_cache(
    data_dir: &std::path::Path,
    slug: &str,
    candidates: &[String],
) -> Option<(std::path::PathBuf, String)> {
    let client = crate::platform::proxy::client_builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .ok()?;
    for mirror in FONT_MIRRORS {
        for cand in candidates {
            let full = if cand.starts_with("http") {
                // jsdelivr 直链：改写 host 到镜像
                if let Some(stripped) = cand
                    .strip_prefix("https://fastly.jsdelivr.net/npm/")
                    .or_else(|| cand.strip_prefix("https://cdn.jsdelivr.net/npm/"))
                {
                    format!("{mirror}{stripped}")
                } else {
                    cand.clone()
                }
            } else {
                // fontsource 包内路径：包名 = slug
                format!("{mirror}@fontsource/{slug}{cand}")
            };
            if let Ok(resp) = client.get(&full).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        if !bytes.is_empty() {
                            let ext = full.rsplit('.').next().unwrap_or("woff2").to_string();
                            let dir = crate::platform::font::directory(data_dir);
                            let _ = std::fs::create_dir_all(&dir);
                            let path = dir.join(format!("{slug}.{ext}"));
                            if std::fs::write(&path, &bytes).is_ok() {
                                return Some((path, ext));
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// compose 渲染前解析 HTML 引用的字体族名：内置映射可联网下载，未知名仅查本地缓存；系统字体跳过。
/// 返回 (字体文件路径, 扩展名)。
pub(crate) async fn resolve_font_for_inline(
    state: &AppState,
    family: &str,
    reporter: &Reporter,
) -> Option<(std::path::PathBuf, String)> {
    let f = family.trim().trim_matches('"').trim_matches('\'').trim();
    if f.is_empty() {
        return None;
    }
    let known = resolve_known_font(f);
    if known.is_none() && is_system_font(&f.to_lowercase()) {
        return None;
    }
    if let Some((slug, _, candidates)) = known {
        if let Some(p) = crate::platform::font::existing(&state.data_dir, &slug) {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("woff2").to_string();
            return Some((p, ext));
        }
        reporter.status(Some(format!("正在下载字体 {f}…")));
        let r = download_font_to_cache(&state.data_dir, &slug, &candidates).await;
        reporter.status(None);
        return r;
    }
    // 未知名：仅本地缓存（按 slug 化文件主名匹配）
    let slug: String = f
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        return None;
    }
    crate::platform::font::existing(&state.data_dir, &slug).map(|p| {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("woff2").to_string();
        (p, ext)
    })
}

fn font_result(css_family: &str, path: &str, ext: &str, slug: &str) -> String {
    let fmt = font_format(ext);
    format!(
        "已就绪字体：{css_family}（本地文件：{path}）\n\n请在 <style> 里粘贴下面这段（渲染时会自动把字体文件 base64 内联，无需你粘贴 data URI）：\n\n@font-face {{\n  font-family: \"{css_family}\";\n  src: url(\"{{{{font:{slug}}}}}\") format(\"{fmt}\");\n  font-weight: 400;\n  font-style: normal;\n}}\n\n然后把「{css_family}」放在字体栈首位（末尾保留系统回退）。"
    )
}
