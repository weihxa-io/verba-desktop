use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use crate::error::{AppError, CmdResult};
use crate::providers::store::chat_endpoint;
use crate::state::AppState;
use crate::store::models::{Message, MessageRole};
use crate::tools::builtin::Builtin;

use crate::agents::AgentConfig;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentDraft {
    pub name: String,
    pub symbol: String,
    pub system_prompt: String,
    pub model_config_id: Option<String>,
    pub limit_tools: bool,
    pub tool_ids: Vec<String>,
    pub limit_skills: bool,
    pub skill_ids: Vec<String>,
    pub delegation: bool,
    pub override_model_prompt: bool,
}

#[tauri::command]
pub fn agent_list(state: State<'_, AppState>) -> Vec<AgentConfig> {
    state.agents.lock().unwrap().agents.clone()
}

#[tauri::command]
pub fn agent_upsert(state: State<'_, AppState>, agent: AgentConfig) -> CmdResult<()> {
    let db = state.db.clone();
    let mut store = state.agents.lock().unwrap();
    store.upsert(agent)?;
    store.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn agent_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let db = state.db.clone();
    let mut store = state.agents.lock().unwrap();
    store.remove(&id)?;
    store.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn agent_duplicate(state: State<'_, AppState>, id: String) -> CmdResult<AgentConfig> {
    let db = state.db.clone();
    let mut store = state.agents.lock().unwrap();
    let mut copy = store
        .find(&id)
        .cloned()
        .ok_or_else(|| AppError::msg("智能体不存在"))?;
    let was_builtin = copy.is_builtin;
    copy.id = uuid::Uuid::new_v4().to_string();
    copy.is_builtin = false;
    if was_builtin {
        copy.name = format!("{}（副本）", copy.name);
    }
    let result = copy.clone();
    store.upsert(copy)?;
    store.save(&db)?;
    Ok(result)
}

#[tauri::command]
pub fn agent_import(state: State<'_, AppState>, path: String) -> CmdResult<AgentConfig> {
    let db = state.db.clone();
    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
    let mut agent: AgentConfig = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    agent.id = uuid::Uuid::new_v4().to_string();
    agent.is_builtin = false;
    let result = agent.clone();
    let mut store = state.agents.lock().unwrap();
    store.upsert(agent)?;
    store.save(&db)?;
    Ok(result)
}

#[tauri::command]
pub fn agent_export(target: String, agent: AgentConfig) -> CmdResult<()> {
    let data = serde_json::to_vec_pretty(&agent).map_err(|e| e.to_string())?;
    std::fs::write(&target, data).map_err(|e| e.to_string())?;
    Ok(())
}

/// 从某个会话生成智能体草稿（调用模型）。
#[tauri::command]
pub async fn agent_generate(
    state: State<'_, AppState>,
    conversation_id: String,
    model_config_id: String,
    focus: String,
) -> CmdResult<AgentDraft> {
    let conv = state
        .db
        .conversation_by_id(&conversation_id)?
        .ok_or_else(|| AppError::msg("会话不存在"))?;
    let (endpoint, api_key, model_id) = {
        let store = state.providers.lock().unwrap();
        let model = store
            .model(&model_config_id)
            .ok_or_else(|| AppError::msg("模型不存在"))?;
        let provider = store
            .provider(&model.provider_id)
            .ok_or_else(|| AppError::msg("服务商不存在"))?;
        let key = store.get_key(provider).ok_or_else(|| AppError::msg("该模型的服务商未配置 API Key"))?;
        (chat_endpoint(provider), key, model.model_id.clone())
    };

    let transcript = build_transcript(&conv.messages);
    if transcript.is_empty() {
        return Err(AppError::msg("该会话没有可用于生成的内容").into());
    }

    let tool_hints: Vec<&str> = Builtin::ALL.iter().map(|t| t.name()).collect();
    let skill_hints: Vec<String> = {
        let s = state.skills.lock().unwrap();
        s.skills.iter().map(|k| k.id.clone()).collect()
    };

    let system = format!(
        "你是「智能体」配置器。请从给定对话中提炼出一个可复用的智能体，并以 JSON 输出，字段：\n\
         - name：简短中文名称\n\
         - symbol：一个图标名（如 magnifyingglass.circle、lightbulb、chevron.left.forwardslash.chevron.right）\n\
         - systemPrompt：面向该智能体的系统提示词（中文，说明其角色、风格与工作方式）\n\
         - tools：建议启用的工具名数组（只能从这些里选：{}；不需要工具则空数组）\n\
         - skills：建议绑定的技能 id 数组（只能从这些里选：{}；不需要则空数组）\n\
         - delegation：布尔，是否需要委派子代理\n\
         只输出 JSON 对象本身，不要解释、不要代码围栏。",
        tool_hints.join(", "),
        skill_hints.join(", ")
    );
    let user = if focus.trim().is_empty() {
        format!("对话内容如下：\n\n{transcript}")
    } else {
        format!("侧重点：{}\n\n对话内容如下：\n\n{}", focus.trim(), transcript)
    };
    let messages = vec![
        Message::new(MessageRole::System, system),
        Message::new(MessageRole::User, user),
    ];
    let output = crate::llm::sse::complete(&endpoint, &api_key, &model_id, &messages, Some(0.3), Some(1200), None).await?;
    Ok(parse_draft(&output, &tool_hints, &skill_hints, &model_config_id))
}

fn build_transcript(messages: &[Message]) -> String {
    let text = messages
        .iter()
        .filter(|m| matches!(m.role, MessageRole::User | MessageRole::Assistant))
        .filter(|m| !m.content.trim().is_empty())
        .map(|m| {
            let role = if m.role == MessageRole::User { "用户" } else { "助手" };
            let content: String = m.content.chars().take(2000).collect();
            let suffix = if m.content.chars().count() > 2000 { "…" } else { "" };
            format!("{role}：{content}{suffix}")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.chars().count() > 12000 {
        let tail: String = text.chars().rev().take(12000).collect::<String>().chars().rev().collect();
        format!("…{tail}")
    } else {
        text
    }
}

fn parse_draft(output: &str, valid_tools: &[&str], valid_skills: &[String], model_config_id: &str) -> AgentDraft {
    let mut text = output.trim().to_string();
    if text.starts_with("```") {
        text = text.replace("```json", "").replace("```", "");
        text = text.trim().to_string();
    }
    let mut draft = AgentDraft {
        name: String::new(),
        symbol: "person.crop.circle".to_string(),
        system_prompt: String::new(),
        model_config_id: Some(model_config_id.to_string()),
        limit_tools: false,
        tool_ids: Vec::new(),
        limit_skills: false,
        skill_ids: Vec::new(),
        delegation: false,
        override_model_prompt: false,
    };
    if let Ok(obj) = serde_json::from_str::<serde_json::Value>(&text) {
        draft.name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if let Some(sym) = obj.get("symbol").and_then(|v| v.as_str()) {
            if !sym.is_empty() {
                draft.symbol = sym.to_string();
            }
        }
        draft.system_prompt = obj.get("systemPrompt").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if let Some(arr) = obj.get("tools").and_then(|v| v.as_array()) {
            let valid: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str())
                .filter(|n| valid_tools.contains(n))
                .map(|s| s.to_string())
                .collect();
            if !valid.is_empty() {
                draft.limit_tools = true;
                draft.tool_ids = valid;
            }
        }
        if let Some(arr) = obj.get("skills").and_then(|v| v.as_array()) {
            let valid: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str())
                .filter(|n| valid_skills.iter().any(|s| s == n))
                .map(|s| s.to_string())
                .collect();
            if !valid.is_empty() {
                draft.limit_skills = true;
                draft.skill_ids = valid;
            }
        }
        draft.delegation = obj.get("delegation").and_then(|v| v.as_bool()).unwrap_or(false);
    } else {
        draft.name = "从会话生成".to_string();
        draft.system_prompt = text;
    }
    if draft.name.is_empty() {
        draft.name = "从会话生成".to_string();
    }
    draft
}
