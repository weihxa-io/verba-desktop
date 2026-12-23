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

    // 会议纪要 → 行动项
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000002".into(), name: "会议纪要 → 行动项".into(), description: "转录文本 → 要点 → 行动项 →（确认）→ 保存文件".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![binput("minutes", "会议转录文本", "longText", "")];
    g.nodes = vec![
        bnode("start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        bnode("extract", WorkflowNodeType::Llm, "提取要点", 80.0, 170.0, "points", "从下面的会议记录中提取要点（结构化、简洁）：\n\n{{input.minutes}}"),
        bnode("actions", WorkflowNodeType::Llm, "整理行动项", 80.0, 300.0, "todos", "根据以下要点整理「行动项」清单（负责人 / 事项 / 截止）：\n\n{{points}}"),
        GraphNode { id: "confirm".into(), node_type: WorkflowNodeType::Approval, title: "确认写入".into(), position: GraphPoint { x: 80.0, y: 430.0 }, config: StepConfig { message: "将把行动项保存为文件 actions.md，确认继续？".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "save".into(), node_type: WorkflowNodeType::Tool, title: "保存文件".into(), position: GraphPoint { x: 80.0, y: 560.0 }, config: StepConfig { tool_name: "save_file".into(), tool_arguments: "{\"content\": \"{{todos}}\", \"filename\": \"actions.md\"}".into(), ..Default::default() }, ..Default::default() },
        bnode("end", WorkflowNodeType::End, "结束", 80.0, 690.0, "", ""),
    ];
    g.edges = vec![
        bedge("e1", "start", "extract"), bedge("e2", "extract", "actions"),
        bedge("e3", "actions", "confirm"), bedge("e4", "confirm", "save"), bedge("e5", "save", "end"),
    ];
    list.push(g);

    // 资料型报告（知识库 ∥ 联网检索 → 聚合 → 撰写 → 保存）
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000003".into(), name: "资料型报告".into(), description: "知识库 + 联网检索（并行）→ 汇总 → 撰写报告 → 保存文件".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![binput("topic", "主题", "longText", "")];
    g.nodes = vec![
        bnode("start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        GraphNode { id: "kb".into(), node_type: WorkflowNodeType::Knowledge, title: "检索知识库".into(), position: GraphPoint { x: -90.0, y: 170.0 }, output_var: "kb".into(), config: StepConfig { prompt: "{{input.topic}}".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "web".into(), node_type: WorkflowNodeType::Tool, title: "联网检索".into(), position: GraphPoint { x: 250.0, y: 170.0 }, output_var: "web".into(), config: StepConfig { tool_name: "web_search".into(), tool_arguments: "{\"query\": \"{{input.topic}}\"}".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "agg".into(), node_type: WorkflowNodeType::Aggregator, title: "汇总资料".into(), position: GraphPoint { x: 80.0, y: 310.0 }, output_var: "refs".into(), ..Default::default() },
        bnode("write", WorkflowNodeType::Llm, "撰写报告", 80.0, 450.0, "report", "基于以下参考资料，撰写一份结构清晰的《{{input.topic}}》资料报告：\n\n{{refs}}"),
        GraphNode { id: "save".into(), node_type: WorkflowNodeType::Tool, title: "保存文件".into(), position: GraphPoint { x: 80.0, y: 590.0 }, config: StepConfig { tool_name: "save_file".into(), tool_arguments: "{\"content\": \"{{report}}\", \"filename\": \"{{input.topic}}-报告.md\"}".into(), ..Default::default() }, ..Default::default() },
        bnode("end", WorkflowNodeType::End, "结束", 80.0, 730.0, "", ""),
    ];
    g.edges = vec![
        bedge("e1", "start", "kb"), bedge("e2", "start", "web"),
        bedge("e3", "kb", "agg"), bedge("e4", "web", "agg"),
        bedge("e5", "agg", "write"), bedge("e6", "write", "save"), bedge("e7", "save", "end"),
    ];
    list.push(g);

    // 综合示例 · 竞品调研报告（演示全部节点类型）
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000099".into(), name: "综合示例 · 竞品调研报告".into(), description: "联网+知识库并行检索 → 汇总 → 智能体逐项调研 → 条件分支 → 人工确认 → 起草 → 拼装 → 保存文件".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![
        binput("topic", "主题", "longText", ""),
        WorkflowInput { key: "items".into(), label: "关注点（每行一个）".into(), kind: "longText".into(), required: false, default_value: "".into(), ..Default::default() },
    ];
    g.nodes = vec![
        bnode("start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        GraphNode { id: "kb".into(), node_type: WorkflowNodeType::Knowledge, title: "检索知识库".into(), position: GraphPoint { x: -80.0, y: 170.0 }, output_var: "kb".into(), config: StepConfig { prompt: "{{input.topic}}".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "web".into(), node_type: WorkflowNodeType::Tool, title: "联网检索".into(), position: GraphPoint { x: 240.0, y: 170.0 }, output_var: "web".into(), config: StepConfig { tool_name: "web_search".into(), tool_arguments: "{\"query\": \"{{input.topic}}\"}".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "agg".into(), node_type: WorkflowNodeType::Aggregator, title: "汇总资料".into(), position: GraphPoint { x: 80.0, y: 310.0 }, output_var: "refs".into(), ..Default::default() },
        GraphNode { id: "agent".into(), node_type: WorkflowNodeType::Agent, title: "逐项调研".into(), position: GraphPoint { x: 80.0, y: 440.0 }, output_var: "findings".into(), iterates: true, config: StepConfig { prompt: "针对「{{item}}」，结合参考要点给出该关注点的调研结论（要点式）：\n\n{{refs}}".into(), items_expression: "{{input.items}}".into(), item_var: "item".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "branch".into(), node_type: WorkflowNodeType::IfElse, title: "是否有参考资料".into(), position: GraphPoint { x: 80.0, y: 580.0 }, config: StepConfig { condition: "{{refs}}".into(), ..Default::default() }, ..Default::default() },
        bnode("draftTrue", WorkflowNodeType::Llm, "撰写报告", -80.0, 720.0, "report", "基于以下调研要点，撰写一份结构清晰的《{{input.topic}} 竞品调研报告》：\n\n{{findings}}"),
        GraphNode { id: "appr".into(), node_type: WorkflowNodeType::Approval, title: "人工确认".into(), position: GraphPoint { x: 260.0, y: 720.0 }, config: StepConfig { message: "未检索到参考资料，将基于已有信息直接撰写，确认继续？".into(), ..Default::default() }, ..Default::default() },
        bnode("draftFalse", WorkflowNodeType::Llm, "保守撰写", 260.0, 860.0, "report", "在参考资料较少的情况下，基于以下要点撰写一份《{{input.topic}} 竞品调研报告》（对不确定处标注）：\n\n{{findings}}"),
        GraphNode { id: "transform".into(), node_type: WorkflowNodeType::Transform, title: "拼装成稿".into(), position: GraphPoint { x: 80.0, y: 1000.0 }, output_var: "final".into(), config: StepConfig { template: "# {{input.topic}} 竞品调研报告\n\n{{report}}".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "save".into(), node_type: WorkflowNodeType::Tool, title: "保存文件".into(), position: GraphPoint { x: 80.0, y: 1140.0 }, config: StepConfig { tool_name: "save_file".into(), tool_arguments: "{\"content\": \"{{final}}\", \"filename\": \"{{input.topic}}-竞品调研.md\"}".into(), ..Default::default() }, ..Default::default() },
        bnode("end", WorkflowNodeType::End, "结束", 80.0, 1280.0, "", ""),
    ];
    g.edges = vec![
        bedge("e-start-kb", "start", "kb"), bedge("e-start-web", "start", "web"),
        bedge("e-kb-agg", "kb", "agg"), bedge("e-web-agg", "web", "agg"),
        bedge("e-agg-agent", "agg", "agent"), bedge("e-agent-branch", "agent", "branch"),
        GraphEdge { id: "e-branch-true".into(), source: "branch".into(), target: "draftTrue".into(), source_handle: Some("true".into()), branch: Some("true".into()), ..Default::default() },
        GraphEdge { id: "e-branch-false".into(), source: "branch".into(), target: "appr".into(), source_handle: Some("false".into()), branch: Some("false".into()), ..Default::default() },
        bedge("e-appr-draftFalse", "appr", "draftFalse"),
        bedge("e-draftTrue-transform", "draftTrue", "transform"),
        bedge("e-draftFalse-transform", "draftFalse", "transform"),
        bedge("e-transform-save", "transform", "save"), bedge("e-save-end", "save", "end"),
    ];
    list.push(g);

    // 绘本 / 批量配图
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000097".into(), name: "绘本 / 批量配图".into(), description: "故事 → 分页文字 → 每页画面提示词 → 逐页生成插图 → 写 HTML（图 + 文字）→ 保存文件（需在设置中配置默认图片模型）".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![binput("story", "故事 / 主题", "longText", "")];
    g.nodes = vec![
        bnode("start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        bnode("pages", WorkflowNodeType::Llm, "拆分每页文字", 80.0, 170.0, "story_pages", "请把下面的故事改写成一本儿童绘本，为**每一页**写一段简短文字（每页 1-2 句、口语化、适合小朋友）。\n页与页之间用单独一行 `===` 分隔。不要输出标题、编号或其它内容。\n\n故事：\n{{input.story}}"),
        bnode("scenes", WorkflowNodeType::Llm, "每页画面提示词", 80.0, 300.0, "scenes", "下面是一本绘本**每一页的文字**（用 `===` 分隔）。请为每一页输出一条「画面提示词」：中文、具体，包含主体/风格/构图/色彩/氛围；**顺序与页数完全一致，每行一条，不要编号、不要其它内容**。\n\n每页文字：\n{{story_pages}}"),
        GraphNode { id: "gen".into(), node_type: WorkflowNodeType::Tool, title: "逐页生成插图".into(), position: GraphPoint { x: 80.0, y: 430.0 }, output_var: "images".into(), iterates: true, config: StepConfig { tool_name: "generate_image".into(), tool_arguments: "{\"prompt\": \"{{item}}\", \"aspect\": \"3:2\"}".into(), items_expression: "{{scenes}}".into(), item_var: "item".into(), ..Default::default() }, ..Default::default() },
        bnode("compose", WorkflowNodeType::Llm, "编写绘本 HTML", 80.0, 560.0, "html", "请按下面的**版式骨架**编写精装儿童绘本的自包含 HTML（每页一张大图、文字悬浮在图片上、页码）。\n\n<style> 必须包含：\n@page { size: A4 landscape; margin: 0 }\n.page { position:relative; width:297mm; height:210mm; overflow:hidden; page-break-after:always; background:#0b0f1a }\n.hero { position:absolute; inset:0; width:100%; height:100%; object-fit:cover }\n.scrim { position:absolute; inset:0; background:linear-gradient(180deg, transparent 40%, rgba(0,0,0,.62) 100%) }\n.titlebox { position:absolute; left:0; right:0; top:30%; text-align:center; color:#fff; font-size:56px; font-weight:700; text-shadow:0 3px 14px rgba(0,0,0,.7) }\n.txt { position:absolute; left:20mm; right:20mm; bottom:18mm; text-align:center; color:#fff; font-size:26px; line-height:1.8; text-shadow:0 2px 8px rgba(0,0,0,.7) }\n.pageno { position:absolute; bottom:6mm; right:10mm; color:#fff; font-size:14px }\n\n每页结构（封面/正文/封底都用这个骨架）：\n<section class=\"page\">\n  <img class=\"hero\" src=\"{{img:文件名}}\">\n  <div class=\"scrim\"></div>\n  <div class=\"titlebox\"><h1>标题</h1></div>  ← 仅封面；正文页改为 .txt 放该页文字\n  <div class=\"pageno\">1</div>  ← 正文页显示页码；封面封底不显示\n</section>\n\n规则：\n- 插图铺满整页（object-fit:cover，裁掉约 6% 是正常的满幅效果）；\n- 文字必须放在 .scrim 遮罩之上保证可读；\n- 字体可直接写「站酷快乐体 / 站酷小薇 / 志莽行书」等（渲染时**自动下载并 base64 内联**，失败自动回退系统圆体，无需你下载），并保留系统回退：body{font-family:\"站酷快乐体\",\"STYuanti\",\"YouYuan\",\"PingFang SC\",\"Microsoft YaHei\",sans-serif}；\n- 正文页文字来自【每页文字】，页码依次编号；\n- 颜色主题统一（如暖色夕阳/星空夜色），与插画风格协调；\n- 只输出完整 HTML，不要解释或代码围栏。\n\n【每页文字】\n{{story_pages}}\n\n【插图（含文件名清单）】\n{{images}}"),        GraphNode { id: "save".into(), node_type: WorkflowNodeType::Tool, title: "保存文件".into(), position: GraphPoint { x: 80.0, y: 690.0 }, config: StepConfig { tool_name: "compose_document".into(), tool_arguments: "{\"html\": \"{{html}}\", \"filename\": \"绘本.html\"}".into(), ..Default::default() }, ..Default::default() },
        bnode("end", WorkflowNodeType::End, "结束", 80.0, 820.0, "", ""),
    ];
    g.edges = vec![
        bedge("e1", "start", "pages"), bedge("e2", "pages", "scenes"), bedge("e3", "scenes", "gen"),
        bedge("e4", "gen", "compose"), bedge("e5", "compose", "save"), bedge("e6", "save", "end"),
    ];
    list.push(g);

    // 逐项整理（迭代子图示例）
    let mut g = WorkflowGraph { id: "B0A1C000-0000-4000-8000-000000000098".into(), name: "逐项整理（迭代子图示例）".into(), description: "对「清单」的每一项，跑子流程「模型→转换」两步，再把结果汇总（演示迭代子图/多步 body）".into(), is_builtin: true, ..Default::default() };
    g.inputs = vec![binput("items", "待整理清单（每行一项）", "longText", "")];
    g.nodes = vec![
        bnode("start", WorkflowNodeType::Start, "开始", 80.0, 40.0, "", ""),
        GraphNode { id: "iter".into(), node_type: WorkflowNodeType::Llm, title: "逐项整理".into(), position: GraphPoint { x: 80.0, y: 170.0 }, output_var: "result".into(), iterates: true, config: StepConfig { prompt: "整理这一项：{{item}}".into(), items_expression: "{{input.items}}".into(), item_var: "item".into(), ..Default::default() }, ..Default::default() },
        GraphNode { id: "summary".into(), node_type: WorkflowNodeType::Transform, title: "汇总".into(), position: GraphPoint { x: 80.0, y: 300.0 }, output_var: "final".into(), config: StepConfig { template: "整理结果：\n\n{{result}}".into(), ..Default::default() }, ..Default::default() },
        bnode("end", WorkflowNodeType::End, "结束", 80.0, 430.0, "", ""),
    ];
    g.edges = vec![bedge("e-start-iter", "start", "iter"), bedge("e-iter-summary", "iter", "summary"), bedge("e-summary-end", "summary", "end")];
    {
        let mut sub = SubGraph::default();
        sub.nodes = vec![
            GraphNode { id: "b-model".into(), node_type: WorkflowNodeType::Llm, title: "整理并润色".into(), position: GraphPoint { x: 60.0, y: 40.0 }, output_var: "one".into(), config: StepConfig { prompt: "把下面这一项整理并润色成更简洁通顺的一句话：\n\n{{item}}".into(), ..Default::default() }, ..Default::default() },
            GraphNode { id: "b-trans".into(), node_type: WorkflowNodeType::Transform, title: "要点化".into(), position: GraphPoint { x: 60.0, y: 180.0 }, output_var: "bullet".into(), config: StepConfig { template: "• {{one}}".into(), ..Default::default() }, ..Default::default() },
        ];
        sub.edges = vec![bedge("e-b-model-trans", "b-model", "b-trans")];
        g.subgraphs.insert("iter".to_string(), sub);
    }
    list.push(g);

    list
}
