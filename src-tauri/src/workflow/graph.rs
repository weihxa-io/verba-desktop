//! 图式工作流模型（DAG）：对齐 Verba/Models/WorkflowGraph.swift 与 GraphStore.swift。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::AppResult;
use crate::store::db::VerbaDb;
use crate::store::kv;
use crate::workflow::{StepConfig, WorkflowInput, WorkflowTrigger};

/// 节点类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum WorkflowNodeType {
    Start,
    Llm,
    Agent,
    Tool,
    Knowledge,
    Transform,
    Aggregator,
    IfElse,
    Approval,
    End,
}
impl Default for WorkflowNodeType {
    fn default() -> Self {
        WorkflowNodeType::Llm
    }
}
impl WorkflowNodeType {
    pub fn needs_model(self) -> bool {
        matches!(self, WorkflowNodeType::Llm | WorkflowNodeType::Agent)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            WorkflowNodeType::Start => "start",
            WorkflowNodeType::Llm => "llm",
            WorkflowNodeType::Agent => "agent",
            WorkflowNodeType::Tool => "tool",
            WorkflowNodeType::Knowledge => "knowledge",
            WorkflowNodeType::Transform => "transform",
            WorkflowNodeType::Aggregator => "aggregator",
            WorkflowNodeType::IfElse => "ifElse",
            WorkflowNodeType::Approval => "approval",
            WorkflowNodeType::End => "end",
        }
    }
    /// 中文显示名（用户未填标题时的默认标题）。
    pub fn display_name(self) -> &'static str {
        match self {
            WorkflowNodeType::Start => "开始",
            WorkflowNodeType::Llm => "模型",
            WorkflowNodeType::Agent => "智能体",
            WorkflowNodeType::Tool => "工具",
            WorkflowNodeType::Knowledge => "知识库",
            WorkflowNodeType::Transform => "转换",
            WorkflowNodeType::Aggregator => "聚合",
            WorkflowNodeType::IfElse => "条件",
            WorkflowNodeType::Approval => "人工确认",
            WorkflowNodeType::End => "结束",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphNode {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: WorkflowNodeType,
    pub title: String,
    pub position: GraphPoint,
    pub output_var: String,
    pub config: StepConfig,
    #[serde(rename = "toolIDs")]
    pub tool_ids: Option<Vec<String>>,
    #[serde(rename = "skillIDs")]
    pub skill_ids: Option<Vec<String>>,
    pub iterates: bool,
}
impl Default for GraphNode {
    fn default() -> Self {
        Self {
            id: new_uuid(),
            node_type: WorkflowNodeType::Llm,
            title: String::new(),
            position: GraphPoint::default(),
            output_var: String::new(),
            config: StepConfig::default(),
            tool_ids: None,
            skill_ids: None,
            iterates: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphEdge {
    #[serde(default = "new_uuid")]
    pub id: String,
    pub source: String,
    pub target: String,
    pub source_handle: Option<String>,
    pub target_handle: Option<String>,
    pub branch: Option<String>,
}
impl Default for GraphEdge {
    fn default() -> Self {
        Self {
            id: new_uuid(),
            source: String::new(),
            target: String::new(),
            source_handle: None,
            target_handle: None,
            branch: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct SubGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkflowGraph {
    pub version: i64,
    #[serde(default = "new_uuid")]
    pub id: String,
    pub name: String,
    pub description: String,
    pub inputs: Vec<WorkflowInput>,
    #[serde(rename = "modelConfigID")]
    pub model_config_id: Option<String>,
    pub workspace_path: Option<String>,
    pub trigger: Option<WorkflowTrigger>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// 迭代节点的子流程体：key = 迭代节点 id（扁平映射，避免递归）。
    pub subgraphs: HashMap<String, SubGraph>,
    /// 是否内置模板（只读）
    #[serde(default)]
    pub is_builtin: bool,
}
impl Default for WorkflowGraph {
    fn default() -> Self {
        Self {
            version: 1,
            id: new_uuid(),
            name: String::new(),
            description: String::new(),
            inputs: Vec::new(),
            model_config_id: None,
            workspace_path: None,
            trigger: None,
            nodes: Vec::new(),
            edges: Vec::new(),
            subgraphs: HashMap::new(),
            is_builtin: false,
        }
    }
}
impl WorkflowGraph {
    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
    /// 环检测：拓扑排序覆盖全部节点则无环。
    pub fn has_cycle(&self) -> bool {
        let mut indeg: HashMap<&str, i64> = self.nodes.iter().map(|n| (n.id.as_str(), 0)).collect();
        for e in &self.edges {
            if let Some(v) = indeg.get_mut(e.target.as_str()) {
                *v += 1;
            }
        }
        let mut queue: Vec<&str> = indeg.iter().filter(|(_, v)| **v == 0).map(|(k, _)| *k).collect();
        let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in &self.edges {
            adj.entry(e.source.as_str()).or_default().push(e.target.as_str());
        }
        let mut visited = 0usize;
        while let Some(cur) = queue.pop() {
            visited += 1;
            for next in adj.get(cur).cloned().unwrap_or_default() {
                if let Some(v) = indeg.get_mut(next) {
                    *v -= 1;
                    if *v == 0 {
                        queue.push(next);
                    }
                }
            }
        }
        visited != self.nodes.len()
    }
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// 图式工作流仓库：用户工作流以 JSON 存于 kv "workflowGraphs"（内置模板另由代码提供）。
pub struct GraphStore {
    pub user: Vec<WorkflowGraph>,
}

impl GraphStore {
    pub fn new(db: &VerbaDb) -> Self {
        let legacy = std::path::PathBuf::new();
        let user = kv::load::<Vec<WorkflowGraph>>(db, "workflowGraphs", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default();
        Self { user }
    }
    pub fn save(&self, db: &VerbaDb) -> AppResult<()> {
        kv::save(db, &self.user, "workflowGraphs")
    }
    pub fn upsert(&mut self, g: WorkflowGraph) -> AppResult<()> {
        if let Some(i) = self.user.iter().position(|x| x.id == g.id) {
            self.user[i] = g;
        } else {
            self.user.push(g);
        }
        Ok(())
    }
    pub fn remove(&mut self, id: &str) -> AppResult<()> {
        self.user.retain(|g| g.id != id);
        Ok(())
    }
    pub fn find(&self, id: &str) -> Option<&WorkflowGraph> {
        self.user.iter().find(|g| g.id == id)
    }
}

// ---------- 内置图模板（由代码提供，只读） ----------

fn bnode(id: &str, t: WorkflowNodeType, title: &str, x: f64, y: f64, out_var: &str, prompt: &str) -> GraphNode {
    GraphNode {
        id: id.to_string(),
        node_type: t,
        title: title.to_string(),
        position: GraphPoint { x, y },
        output_var: out_var.to_string(),
        config: StepConfig { prompt: prompt.to_string(), ..Default::default() },
        ..Default::default()
    }
}
fn bedge(id: &str, s: &str, t: &str) -> GraphEdge {
    GraphEdge { id: id.to_string(), source: s.to_string(), target: t.to_string(), ..Default::default() }
}
fn binput(key: &str, label: &str, kind: &str, default: &str) -> WorkflowInput {
    WorkflowInput { key: key.into(), label: label.into(), kind: kind.into(), required: true, default_value: default.into(), ..Default::default() }
}

pub fn builtin_graphs() -> Vec<WorkflowGraph> {
    let mut list = Vec::new();

    // 写作流水线
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000101".into(), name: "写作流水线".into(), description: "起草 → 润色 → 审校".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![binput("topic", "主题", "longText", "")];
    g.nodes = vec![
        bnode("n_start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        bnode("n_draft", WorkflowNodeType::Llm, "起草", 80.0, 160.0, "draft", "请围绕下面的主题起草一篇文章的初稿，结构清晰、内容充实：\n\n{{input.topic}}"),
        bnode("n_polish", WorkflowNodeType::Llm, "润色", 80.0, 280.0, "polished", "请对下面的稿件做润色，保持原意，去掉冗余、让表达更自然：\n\n{{draft}}"),
        bnode("n_review", WorkflowNodeType::Llm, "审校", 80.0, 400.0, "final", "请以审校者视角检查下面文字的事实、逻辑与语病，只输出最终成稿：\n\n{{polished}}"),
        bnode("n_end", WorkflowNodeType::End, "结束", 80.0, 520.0, "", ""),
    ];
    g.edges = vec![
        bedge("e1", "n_start", "n_draft"),
        bedge("e2", "n_draft", "n_polish"),
        bedge("e3", "n_polish", "n_review"),
        bedge("e4", "n_review", "n_end"),
    ];
    list.push(g);

    // 资料型报告
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000102".into(), name: "资料型报告".into(), description: "问题 → 检索知识库 → 作答 → 审校".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![binput("question", "问题", "longText", "")];
    g.nodes = vec![
        bnode("n_start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        GraphNode { id: "n_kb".into(), node_type: WorkflowNodeType::Knowledge, title: "检索知识库".into(), position: GraphPoint { x: 80.0, y: 160.0 }, output_var: "hits".into(), config: StepConfig { prompt: "{{input.question}}".into(), ..Default::default() }, ..Default::default() },
        bnode("n_answer", WorkflowNodeType::Llm, "撰写答案", 80.0, 280.0, "answer", "结合下面的知识库检索结果，回答问题；如资料不足请明确说明。\n\n问题：{{input.question}}\n\n检索结果：\n{{hits}}"),
        bnode("n_review", WorkflowNodeType::Llm, "审校", 80.0, 400.0, "final", "请检查下面文字的事实、逻辑与语病，只输出最终成稿：\n\n{{answer}}"),
        bnode("n_end", WorkflowNodeType::End, "结束", 80.0, 520.0, "", ""),
    ];
    g.edges = vec![
        bedge("e1", "n_start", "n_kb"),
        bedge("e2", "n_kb", "n_answer"),
        bedge("e3", "n_answer", "n_review"),
        bedge("e4", "n_review", "n_end"),
    ];
    list.push(g);

    // 单文件整理
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000103".into(), name: "单文件整理".into(), description: "读取文件 → 整理 → 确认写回".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![binput("path", "文件（相对工作区）", "filePath", "")];
    g.nodes = vec![
        bnode("n_start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        GraphNode { id: "n_read".into(), node_type: WorkflowNodeType::Tool, title: "读取文件".into(), position: GraphPoint { x: 80.0, y: 160.0 }, output_var: "content".into(), config: StepConfig { tool_name: "read_file".into(), tool_arguments: "{\"path\": \"{{input.path}}\"}".into(), ..Default::default() }, ..Default::default() },
        bnode("n_organize", WorkflowNodeType::Llm, "整理", 80.0, 280.0, "organized", "请把下面的内容整理得更清晰、结构更好（保持原意与事实）：\n\n{{content}}"),
        GraphNode { id: "n_confirm".into(), node_type: WorkflowNodeType::Approval, title: "确认写回".into(), position: GraphPoint { x: 80.0, y: 400.0 }, config: StepConfig { message: "将把整理后的内容写回原文件，确认继续？".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "n_write".into(), node_type: WorkflowNodeType::Tool, title: "写回文件".into(), position: GraphPoint { x: 80.0, y: 520.0 }, config: StepConfig { tool_name: "write_file".into(), tool_arguments: "{\"path\": \"{{input.path}}\", \"content\": \"{{organized}}\"}".into(), ..Default::default() }, ..Default::default() },
        bnode("n_end", WorkflowNodeType::End, "结束", 80.0, 640.0, "", ""),
    ];
    g.edges = vec![
        bedge("e1", "n_start", "n_read"),
        bedge("e2", "n_read", "n_organize"),
        bedge("e3", "n_organize", "n_confirm"),
        bedge("e4", "n_confirm", "n_write"),
        bedge("e5", "n_write", "n_end"),
    ];
    list.push(g);

    list
}
