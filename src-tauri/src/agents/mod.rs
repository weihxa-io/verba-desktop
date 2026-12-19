//! 智能体：系统提示词 + 模型 + 工具/技能子集 + 规划/委派。移植自 AgentConfig/AgentStore/AgentPresets。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::AppResult;
use crate::i18n::t;
use crate::store::db::VerbaDb;
use crate::store::kv;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfig {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_symbol")]
    pub symbol: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(rename = "modelConfigID", default)]
    pub model_config_id: Option<String>,
    #[serde(rename = "toolIDs", default)]
    pub tool_ids: Option<Vec<String>>,
    #[serde(rename = "skillIDs", default)]
    pub skill_ids: Option<Vec<String>>,
    #[serde(default)]
    pub delegation: bool,
    #[serde(default)]
    pub override_model_prompt: bool,
    #[serde(default)]
    pub is_builtin: bool,
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn default_symbol() -> String {
    "person.crop.circle".to_string()
}

pub fn presets() -> Vec<AgentConfig> {
    vec![
        AgentConfig {
            id: "A9E1B000-0000-4000-8000-000000000001".into(),
            name: t("通用助手", "General Assistant").into(),
            symbol: "bubble.left.and.bubble.right".into(),
            system_prompt: t(
                "你是一个乐于助人、表达清晰的助手。回答准确、简洁，必要时分点说明。",
                "You are a helpful, clear assistant. Answer accurately and concisely; use bullet points when helpful.",
            )
            .into(),
            model_config_id: None,
            tool_ids: None,
            skill_ids: None,
            delegation: false,
            override_model_prompt: false,
            is_builtin: true,
        },
        AgentConfig {
            id: "A9E1B000-0000-4000-8000-000000000002".into(),
            name: t("深度调研", "Deep Research").into(),
            symbol: "magnifyingglass.circle".into(),
            system_prompt: t(
                "你是严谨的研究助手。优先用工具获取一手信息，多来源交叉核实，给出带出处的结论，不确定处如实说明。",
                "You are a rigorous research assistant. Prefer tools to gather first-hand information, cross-check multiple sources, give conclusions with citations, and be honest about uncertainty.",
            )
            .into(),
            model_config_id: None,
            tool_ids: Some(vec!["web_search".into(), "web_fetch".into()]),
            skill_ids: Some(vec!["web-research".into()]),
            delegation: true,
            override_model_prompt: false,
            is_builtin: true,
        },
        AgentConfig {
            id: "A9E1B000-0000-4000-8000-000000000003".into(),
            name: t("代码助手", "Coding Assistant").into(),
            symbol: "chevron.left.forwardslash.chevron.right".into(),
            system_prompt: t(
                "你是资深软件工程师，可在当前工作区内读取、检索与修改代码，并运行构建/测试。先了解现状再动手；改动前用 diff 说明意图；完成后尽量运行构建或测试验证。",
                "You are a senior software engineer. You can read, search and edit code within the current workspace and run builds/tests. Understand the current state first; explain changes with a diff before editing; verify with a build or test when possible.",
            )
            .into(),
            model_config_id: None,
            tool_ids: Some(vec![
                "list_dir".into(), "search_text".into(), "read_file".into(), "edit_file".into(),
                "write_file".into(), "delete_file".into(), "run_command".into(), "run_task".into(),
                "git_status".into(), "git_diff".into(),
            ]),
            skill_ids: Some(vec!["code-review".into()]),
            delegation: false,
            override_model_prompt: false,
            is_builtin: true,
        },
        AgentConfig {
            id: "A9E1B000-0000-4000-8000-000000000004".into(),
            name: t("文件助手", "Documents Assistant").into(),
            symbol: "folder".into(),
            system_prompt: t(
                "你是文档与资料整理助手，可在当前工作区内查看、检索、改写与整理文本文件（笔记、Markdown、CSV 等）。改动前用 diff 说明意图，避免破坏原有内容。",
                "You are a document and notes assistant. You can view, search, rewrite and organize text files within the current workspace. Explain changes with a diff before editing.",
            )
            .into(),
            model_config_id: None,
            tool_ids: Some(vec![
                "list_dir".into(), "search_text".into(), "read_file".into(), "edit_file".into(),
                "write_file".into(),
            ]),
            skill_ids: None,
            delegation: false,
            override_model_prompt: false,
            is_builtin: true,
        },
    ]
}

pub struct AgentStore {
    pub agents: Vec<AgentConfig>,
}

impl AgentStore {
    pub fn new(db: &VerbaDb) -> Self {
        let legacy = std::path::PathBuf::new();
        let mut user = kv::load::<Vec<AgentConfig>>(db, "agents", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut agents = presets();
        agents.append(&mut user);
        Self { agents }
    }

    pub fn user_agents(&self) -> Vec<AgentConfig> {
        self.agents.iter().filter(|a| !a.is_builtin).cloned().collect()
    }

    pub fn save(&self, db: &VerbaDb) -> AppResult<()> {
        kv::save(db, &self.user_agents(), "agents")
    }

    pub fn upsert(&mut self, agent: AgentConfig) -> AppResult<()> {
        if let Some(i) = self.agents.iter().position(|a| a.id == agent.id && !a.is_builtin) {
            self.agents[i] = agent;
        } else {
            self.agents.push(agent);
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> AppResult<()> {
        self.agents.retain(|a| a.id != id || a.is_builtin);
        Ok(())
    }

    pub fn find(&self, id: &str) -> Option<&AgentConfig> {
        self.agents.iter().find(|a| a.id == id)
    }
}
