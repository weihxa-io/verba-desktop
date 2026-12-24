//! 图式工作流执行引擎（DAG）：拓扑调度 + 并行、条件分支、迭代子图、聚合、确认、JSON 感知工具参数、产物、终止。
//! 对齐 Verba/Services/Workflow/GraphRunner.swift。

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;
use crate::store::models::{Message, MessageRole, ToolCall};
use crate::workflow::graph::{GraphNode, WorkflowGraph, WorkflowNodeType};

/// 节点状态（字符串形式，便于回传前端）。
pub const S_PENDING: &str = "pending";
pub const S_RUNNING: &str = "running";
pub const S_DONE: &str = "done";
pub const S_FAILED: &str = "failed";
pub const S_SKIPPED: &str = "skipped";

type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 运行结果（供命令层落库）。
pub struct GraphOutcome {
    pub final_output: String,
    pub cancelled: bool,
    pub error: Option<String>,
    /// 所有节点 id（含子流程体）→ 状态
    pub status: HashMap<String, String>,
    /// 顶层节点输出
    pub outputs: HashMap<String, String>,
}

pub struct Runner {
    app: AppHandle,
    run_id: String,
    cancel: Arc<AtomicBool>,
    on_status: Arc<dyn Fn(&str, &str) + Send + Sync>,
    status: Arc<Mutex<HashMap<String, String>>>,
    outputs: Arc<Mutex<HashMap<String, String>>>,
    workspace_root: Option<std::path::PathBuf>,
}

/// 执行一个图；`on_status(nodeId, status)` 在每次状态切换时即时回调。
pub async fn run_graph(
    app: &AppHandle,
    run_id: &str,
    graph: WorkflowGraph,
    inputs: HashMap<String, String>,
    cancel: Arc<AtomicBool>,
    on_status: Arc<dyn Fn(&str, &str) + Send + Sync>,
) -> GraphOutcome {
    let status = Arc::new(Mutex::new(HashMap::new()));
    let outputs = Arc::new(Mutex::new(HashMap::new()));
    {
        let mut s = status.lock().unwrap();
        for n in &graph.nodes {
            s.insert(n.id.clone(), S_PENDING.into());
        }
        for sub in graph.subgraphs.values() {
            for b in &sub.nodes {
                s.insert(b.id.clone(), S_PENDING.into());
            }
        }
    }
    let runner = Runner {
        app: app.clone(),
        run_id: run_id.to_string(),
        cancel: cancel.clone(),
        on_status,
        status: status.clone(),
        outputs: outputs.clone(),
        workspace_root: graph.workspace_path.as_ref().map(|p| crate::workspace::path::expand(p, None)),
    };

    let cancel2 = cancel.clone();
    // 运行级时间上下文：开始时固化一次（前缀缓存纪律；outputVar 同名可覆盖，与 Swift 语义一致）
    let result = runner.exec(graph.clone(), inputs, time_seed_vars()).await;
    let cancelled = cancel2.load(Ordering::Relaxed);
    let status = status.lock().unwrap().clone();
    let outputs = outputs.lock().unwrap().clone();
    match result {
        Ok(out) => GraphOutcome { final_output: out, cancelled, error: None, status, outputs },
        Err(e) => GraphOutcome {
            final_output: String::new(),
            cancelled,
            error: Some(e),
            status,
            outputs,
        },
    }
}

impl Runner {
    fn set(&self, id: &str, status: &str) {
        self.status.lock().unwrap().insert(id.to_string(), status.to_string());
        (self.on_status)(id, status);
    }

    fn exec<'a>(
        &'a self,
        graph: WorkflowGraph,
        inputs: HashMap<String, String>,
        seed: HashMap<String, String>,
    ) -> BoxFut<'a, Result<String, String>> {
        Box::pin(self.exec_inner(graph, inputs, seed))
    }

    async fn exec_inner(
        &self,
        graph: WorkflowGraph,
        inputs: HashMap<String, String>,
        seed: HashMap<String, String>,
    ) -> Result<String, String> {
        if graph.nodes.is_empty() {
            return Err("该工作流没有可执行的节点。".to_string());
        }
        if graph.has_cycle() {
            return Err("工作流图存在环，无法执行。".to_string());
        }

        let incoming: HashMap<String, Vec<crate::workflow::graph::GraphEdge>> = {
            let mut m: HashMap<String, Vec<_>> = HashMap::new();
            for e in &graph.edges {
                m.entry(e.target.clone()).or_default().push(e.clone());
            }
            m
        };

        let mut done: HashSet<String> = HashSet::new();
        let mut values: HashMap<String, String> = HashMap::new();
        let mut vars: HashMap<String, String> = seed.clone();
        for (k, v) in &inputs {
            vars.insert(k.clone(), v.clone());
            vars.insert(format!("input.{k}"), v.clone());
        }
        if let Some(first) = graph.inputs.first() {
            vars.insert("input".to_string(), inputs.get(&first.key).cloned().unwrap_or_default());
        }

        let mut dead_edges: HashSet<String> = HashSet::new();
        let mut final_output = String::new();
        let mut guard = 0usize;

        while done.len() < graph.nodes.len() {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("__cancelled__".to_string());
            }
            guard += 1;
            if guard > graph.nodes.len() * 8 + 8 {
                return Err("工作流图无法推进（可能存在不可达或死锁的节点）。".to_string());
            }

            let mut to_run: Vec<&GraphNode> = Vec::new();
            let mut newly_done: Vec<String> = Vec::new();
            for node in &graph.nodes {
                if done.contains(&node.id) {
                    continue;
                }
                let inc = incoming.get(&node.id).cloned().unwrap_or_default();
                let alive: Vec<_> = inc.iter().filter(|e| !dead_edges.contains(&e.id)).collect();
                if inc.is_empty() {
                    to_run.push(node);
                } else if alive.is_empty() {
                    self.set(&node.id, S_SKIPPED);
                    newly_done.push(node.id.clone());
                } else if alive.iter().all(|e| done.contains(&e.source)) {
                    if alive.iter().any(|e| self.status_of(&e.source) == S_FAILED) {
                        self.set(&node.id, S_SKIPPED);
                        newly_done.push(node.id.clone());
                    } else {
                        to_run.push(node);
                    }
                }
            }
            for id in &newly_done {
                done.insert(id.clone());
            }
            if to_run.is_empty() {
                if newly_done.is_empty() {
                    break;
                }
                continue;
            }

            let vars_wave = vars.clone();
            for node in &to_run {
                self.set(&node.id, S_RUNNING);
            }
            let futs = to_run.iter().map(|node| {
                let preds: Vec<String> = incoming
                    .get(&node.id)
                    .map(|es| es.iter().filter_map(|e| values.get(&e.source).cloned()).collect())
                    .unwrap_or_default();
                let vars = vars_wave.clone();
                let inputs = inputs.clone();
                let graph_ref = &graph;
                async move {
                    let r = self.run_node(node, graph_ref, &vars, &inputs, &preds).await;
                    (node.id.clone(), node.node_type, r)
                }
            });
            let results = futures_util::future::join_all(futs).await;

            for (id, ntype, res) in results {
                done.insert(id.clone());
                match res {
                    Ok((out, branch)) => {
                        values.insert(id.clone(), out.clone());
                        if ntype == WorkflowNodeType::IfElse {
                            let taken = branch.unwrap_or_else(|| "true".to_string());
                            self.outputs.lock().unwrap().insert(id.clone(), if taken == "true" { "是".into() } else { "否".into() });
                            for e in &graph.edges {
                                if e.source == id {
                                    if let Some(b) = &e.branch {
                                        if !b.is_empty() && b != &taken {
                                            dead_edges.insert(e.id.clone());
                                        }
                                    }
                                }
                            }
                        } else if let Some(n) = graph.node(&id) {
                            self.outputs.lock().unwrap().insert(id.clone(), out.clone());
                            if !n.output_var.is_empty() {
                                vars.insert(n.output_var.clone(), out.clone());
                            }
                        }
                        vars.insert("__prev".to_string(), out.clone());
                        self.set(&id, S_DONE);
                        if !out.is_empty() {
                            final_output = out;
                        }
                    }
                    Err(e) => {
                        if e == "__cancelled__" {
                            return Err(e);
                        }
                        self.set(&id, S_FAILED);
                        self.outputs.lock().unwrap().insert(id.clone(), e.clone());
                        return Err(e);
                    }
                }
            }
        }
        Ok(final_output)
    }

    fn status_of(&self, id: &str) -> String {
        self.status.lock().unwrap().get(id).cloned().unwrap_or_default()
    }

    async fn run_node(
        &self,
        node: &GraphNode,
        graph: &WorkflowGraph,
        vars: &HashMap<String, String>,
        inputs: &HashMap<String, String>,
        predecessors: &[String],
    ) -> Result<(String, Option<String>), String> {
        let iterable = matches!(
            node.node_type,
            WorkflowNodeType::Llm | WorkflowNodeType::Agent | WorkflowNodeType::Tool
                | WorkflowNodeType::Knowledge | WorkflowNodeType::Transform
        );
        if node.iterates && !node.config.items_expression.is_empty() && iterable {
            let items: Vec<String> = render(&node.config.items_expression, vars)
                .split(|c| c == '\n' || c == ',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let item_var = if node.config.item_var.is_empty() { "item".to_string() } else { node.config.item_var.clone() };

            // 工具型迭代（无子图）：逐项并发（受并行数上限约束），结果按发起顺序合并。
            // 图片批量生成等场景从串行提速约 N/并行数 倍；图文对应关系由索引排序保证。
            if matches!(node.node_type, WorkflowNodeType::Tool)
                && !graph.subgraphs.get(&node.id).map(|s| !s.nodes.is_empty()).unwrap_or(false)
            {
                let limit = {
                    let st = self.app.state::<AppState>();
                    let n = st.settings.lock().unwrap().parallel_limit() as usize;
                    n
                };
                let sem = Arc::new(tokio::sync::Semaphore::new(limit.max(1)));
                let mut futs = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    let sem = sem.clone();
                    let mut v = vars.clone();
                    v.insert(item_var.clone(), item.clone());
                    v.insert("index".to_string(), (i + 1).to_string());
                    let node2 = node.clone();
                    futs.push(async move {
                        let _permit = sem.acquire().await.ok();
                        if self.cancel.load(Ordering::Relaxed) {
                            return (i, Err("__cancelled__".to_string()));
                        }
                        (i, self.core_action(&node2, graph, &v, inputs, predecessors).await)
                    });
                }
                let mut rs = futures_util::future::join_all(futs).await;
                // join_all 全部完成后按索引重排（与 generate_image 同理：完成顺序 ≠ 发起顺序）
                rs.sort_by_key(|(i, _)| *i);
                let mut outs: Vec<String> = Vec::new();
                for (_, r) in rs {
                    outs.push(r?.0);
                }
                return Ok((outs.join("\n\n"), None));
            }

            let mut outs: Vec<String> = Vec::new();
            for (i, item) in items.iter().enumerate() {
                if self.cancel.load(Ordering::Relaxed) {
                    return Err("__cancelled__".to_string());
                }
                let mut v = vars.clone();
                v.insert(item_var.clone(), item.clone());
                v.insert("index".to_string(), (i + 1).to_string());
                if let Some(sub) = graph.subgraphs.get(&node.id) {
                    if !sub.nodes.is_empty() {
                        let body = WorkflowGraph {
                            version: graph.version,
                            id: graph.id.clone(),
                            name: graph.name.clone(),
                            description: graph.description.clone(),
                            inputs: graph.inputs.clone(),
                            model_config_id: graph.model_config_id.clone(),
                            workspace_path: graph.workspace_path.clone(),
                            trigger: graph.trigger.clone(),
                            nodes: sub.nodes.clone(),
                            edges: sub.edges.clone(),
                            subgraphs: graph.subgraphs.clone(),
                            is_builtin: graph.is_builtin,
                        };
                        let out = self.exec(body, inputs.clone(), v).await?;
                        outs.push(out);
                        continue;
                    }
                }
                outs.push(self.core_action(node, graph, &v, inputs, predecessors).await?.0);
            }
            return Ok((outs.join("\n\n"), None));
        }
        self.core_action(node, graph, vars, inputs, predecessors).await
    }

    async fn core_action(
        &self,
        node: &GraphNode,
        graph: &WorkflowGraph,
        vars: &HashMap<String, String>,
        inputs: &HashMap<String, String>,
        predecessors: &[String],
    ) -> Result<(String, Option<String>), String> {
        Ok(match node.node_type {
            WorkflowNodeType::Start | WorkflowNodeType::End => (String::new(), None),
            WorkflowNodeType::Transform => {
                let tpl = if node.config.template.is_empty() { node.config.prompt.clone() } else { node.config.template.clone() };
                (render(&tpl, vars), None)
            }
            WorkflowNodeType::Aggregator => (
                predecessors.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n\n"),
                None,
            ),
            WorkflowNodeType::Tool => (self.run_tool(node, vars).await?, None),
            WorkflowNodeType::Knowledge => {
                let raw = if node.config.prompt.is_empty() { vars.get("__prev").cloned().unwrap_or_else(|| first_input(inputs)) } else { node.config.prompt.clone() };
                let query = render(&raw, vars);
                (self.run_builtin("search_knowledge", json!({ "query": query })).await, None)
            }
            WorkflowNodeType::Approval => {
                let msg = if node.config.message.is_empty() { "继续执行？".to_string() } else { render(&node.config.message, vars) };
                let _ = self.app.emit("run:confirm", json!({ "runId": self.run_id, "id": node.id, "message": msg }));
                let (tx, rx) = tokio::sync::oneshot::channel();
                {
                    let st = self.app.state::<AppState>();
                    st.workflow_confirms.lock().unwrap().insert(self.run_id.clone(), tx);
                }
                let ok = rx.await.unwrap_or(false);
                if ok {
                    (String::new(), None)
                } else {
                    return Err("__cancelled__".to_string());
                }
            }
            WorkflowNodeType::Llm => {
                let (ep, key, model) = self.resolve_model(node, graph)?;
                let raw = if node.config.prompt.is_empty() { vars.get("__prev").cloned().unwrap_or_else(|| first_input(inputs)) } else { node.config.prompt.clone() };
                let prompt = render(&raw, vars);
                let user = if prompt.is_empty() { first_input(inputs) } else { prompt };
                let user = with_time_marker(user, vars);
                let msgs = vec![Message::new(MessageRole::User, user)];
                (self.stream_complete(&node.id, &ep, &key, &model, msgs, None).await?, None)
            }
            WorkflowNodeType::Agent => {
                let (ep, key, model) = self.resolve_model(node, graph)?;
                let raw = if node.config.prompt.is_empty() { vars.get("__prev").cloned().unwrap_or_else(|| first_input(inputs)) } else { node.config.prompt.clone() };
                let prompt = render(&raw, vars);
                let user = if prompt.is_empty() { first_input(inputs) } else { prompt };
                let user = with_time_marker(user, vars);
                (self.run_agent(node, graph, &ep, &key, &model, user).await?, None)
            }
            WorkflowNodeType::IfElse => {
                let taken = if eval_condition(&render(&node.config.condition, vars)) { "true" } else { "false" };
                (String::new(), Some(taken.to_string()))
            }
        })
    }

    async fn run_tool(&self, node: &GraphNode, vars: &HashMap<String, String>) -> Result<String, String> {
        let name = node.config.tool_name.clone();
        if name.is_empty() {
            return Ok(String::new());
        }
        let args = render_arguments(&node.config.tool_arguments, vars);
        self.run_tool_call(&name, &args).await
    }

    async fn run_tool_call(&self, name: &str, args: &str) -> Result<String, String> {
        let st = self.app.state::<AppState>();
        let call = ToolCall { id: uuid::Uuid::new_v4().to_string(), name: name.to_string(), arguments: args.to_string() };
        let context = self.tool_context();
        let reporter = crate::progress::Reporter::noop();
        let result = crate::tools::registry::execute_call(&st, &call, &context, &reporter, self.cancel.clone()).await;
        // 产物记录
        use crate::workflow::artifacts;
        use crate::workflow::run_store::ArtifactKind;
        if name == "save_file" {
            if let Some(p) = result.split('：').last() {
                let path = p.trim();
                if !path.is_empty() && std::path::Path::new(path).is_absolute() {
                    let file = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    artifacts::record(&self.run_id, path, &file, ArtifactKind::Saved);
                }
            }
        } else if name == "write_file" || name == "edit_file" {
            if let (Some(root), Ok(v)) = (&self.workspace_root, serde_json::from_str::<serde_json::Value>(args)) {
                if let Some(rel) = v.get("path").and_then(|x| x.as_str()) {
                    let abs = root.join(rel);
                    let path = abs.to_string_lossy().into_owned();
                    let file = std::path::Path::new(rel).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let kind = if result.contains("已创建") || result.contains("Created") { ArtifactKind::Created } else { ArtifactKind::Edited };
                    artifacts::record(&self.run_id, &path, &file, kind);
                }
            }
        }
        Ok(result)
    }

    async fn run_builtin(&self, name: &str, args: serde_json::Value) -> String {
        self.run_tool_call(name, &args.to_string()).await.unwrap_or_default()
    }

    fn tool_context(&self) -> crate::tools::context::ToolContext {
        // 图式运行使用工作流绑定的工作区（若有）
        let (allow_write, allow_shell) = {
            let st = self.app.state::<AppState>();
            let s = st.settings.lock().unwrap();
            (s.workspace_allow_write, s.workspace_allow_shell)
        };
        crate::tools::context::ToolContext { workspace_root: self.workspace_root.clone(), allow_write, allow_shell, run: None }
    }

    fn resolve_model(&self, node: &GraphNode, graph: &WorkflowGraph) -> Result<(String, String, String), String> {
        let st = self.app.state::<AppState>();
        let store = st.providers.lock().unwrap();
        let chosen = node
            .config
            .model_config_id
            .as_ref()
            .and_then(|id| store.model(id))
            .or_else(|| graph.model_config_id.as_ref().and_then(|id| store.model(id)))
            .or_else(|| {
                store.models.iter().find(|m| {
                    m.kind == crate::store::models::ModelKind::Chat
                        && store.provider(&m.provider_id).and_then(|p| store.get_key(p)).map(|k| !k.is_empty()).unwrap_or(false)
                })
            })
            .ok_or_else(|| "没有可用模型：请在工作流里指定默认模型，或先配置一个对话模型。".to_string())?;
        let provider = store.provider(&chosen.provider_id).ok_or_else(|| "服务商不存在".to_string())?;
        let key = store.get_key(provider).ok_or_else(|| "所选模型的服务商未配置 API Key。".to_string())?;
        Ok((crate::providers::store::chat_endpoint(provider), key, chosen.model_id.clone()))
    }

    async fn run_agent(
        &self,
        node: &GraphNode,
        _graph: &WorkflowGraph,
        endpoint: &str,
        api_key: &str,
        model: &str,
        prompt: String,
    ) -> Result<String, String> {
        let st = self.app.state::<AppState>();
        let settings = st.settings.lock().unwrap().clone();
        // 智能体节点：按节点的限定工具/技能收窄工具集
        let node_agent = crate::agents::AgentConfig {
            id: "wf-node".to_string(),
            name: String::new(),
            symbol: String::new(),
            system_prompt: String::new(),
            model_config_id: None,
            tool_ids: node.tool_ids.clone(),
            skill_ids: node.skill_ids.clone(),
            delegation: false,
            override_model_prompt: false,
            is_builtin: false,
        };
        let defs = crate::tools::registry::all_definitions(&st, &settings, Some(&node_agent)).await;
        let tools = if defs.is_empty() { None } else { Some(defs) };
        // 技能：把该节点限定技能的指令与资源清单注入 system
        let mut sys = String::new();
        if let Some(ids) = &node.skill_ids {
            let s = st.skills.lock().unwrap();
            for id in ids {
                if let Some(sk) = s.find(id) {
                    sys.push_str(&format!("技能「{}」：\n{}\n", sk.name, sk.instructions));
                    if !sk.resources.is_empty() {
                        sys.push_str(&format!("（可用资源文件：{}）\n", sk.resources.join(", ")));
                    }
                    sys.push('\n');
                }
            }
        }
        let mut messages: Vec<Message> = Vec::new();
        if !sys.trim().is_empty() {
            messages.push(Message::new(MessageRole::System, sys.clone()));
        }
        messages.push(Message::new(MessageRole::User, prompt));
        let mut acc = String::new();
        let context = self.tool_context();
        for _round in 0..6 {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("__cancelled__".to_string());
            }
            let (content, calls) = self.stream_once(&node.id, endpoint, api_key, model, messages.clone(), tools.clone()).await?;
            if calls.is_empty() {
                acc = content;
                break;
            }
            let mut am = Message::new(MessageRole::Assistant, content.clone());
            am.tool_calls = Some(calls.clone());
            messages.push(am);
            for c in &calls {
                let st = self.app.state::<AppState>();
                let reporter = crate::progress::Reporter::noop();
                let result = crate::tools::registry::execute_call(&st, c, &context, &reporter, self.cancel.clone()).await;
                let mut tm = Message::new(MessageRole::Tool, result);
                tm.tool_call_id = Some(c.id.clone());
                tm.name = Some(c.name.clone());
                messages.push(tm);
            }
            acc = if content.is_empty() { acc } else { content };
        }
        Ok(acc)
    }

    async fn stream_complete(
        &self,
        node_id: &str,
        endpoint: &str,
        api_key: &str,
        model: &str,
        messages: Vec<Message>,
        tools: Option<Vec<serde_json::Value>>,
    ) -> Result<String, String> {
        let (acc, _) = self.stream_once(node_id, endpoint, api_key, model, messages, tools).await?;
        Ok(acc)
    }

    async fn stream_once(
        &self,
        node_id: &str,
        endpoint: &str,
        api_key: &str,
        model: &str,
        messages: Vec<Message>,
        tools: Option<Vec<serde_json::Value>>,
    ) -> Result<(String, Vec<ToolCall>), String> {
        use crate::llm::types::{StreamEvent, StreamParams};
        let params = StreamParams {
            endpoint: endpoint.to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
            messages,
            temperature: Some(0.7),
            max_tokens: None,
            top_p: None,
            tools,
        };
        let mut rx = crate::llm::sse::stream_chat(params);
        let mut acc = String::new();
        let mut calls: Vec<ToolCall> = Vec::new();
        let mut last_flush = std::time::Instant::now();
        while let Some(ev) = rx.recv().await {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("__cancelled__".to_string());
            }
            match ev {
                Ok(StreamEvent::Content(t)) => {
                    acc.push_str(&t);
                    if last_flush.elapsed().as_millis() >= 60 {
                        last_flush = std::time::Instant::now();
                        let _ = self.app.emit(
                            "run:output",
                            json!({ "runId": self.run_id, "id": node_id, "text": acc }),
                        );
                    }
                }
                Ok(StreamEvent::ToolCall(c)) => calls.push(c),
                Err(e) => return Err(e.to_string()),
                _ => {}
            }
        }
        Ok((acc, calls))
    }
}

// ---------- 辅助 ----------

/// 运行级时间上下文变量：run 开始时固化一次，整个 run（含迭代子图）透传。
pub fn time_seed_vars() -> HashMap<String, String> {
    use chrono::Datelike;
    let now = chrono::Local::now();
    let weekday = match now.weekday() {
        chrono::Weekday::Mon => "星期一",
        chrono::Weekday::Tue => "星期二",
        chrono::Weekday::Wed => "星期三",
        chrono::Weekday::Thu => "星期四",
        chrono::Weekday::Fri => "星期五",
        chrono::Weekday::Sat => "星期六",
        chrono::Weekday::Sun => "星期日",
    };
    let date = now.format("%Y-%m-%d").to_string();
    let time = now.format("%H:%M").to_string();
    let mut m = HashMap::new();
    m.insert("date".to_string(), date.clone());
    m.insert("weekday".to_string(), weekday.to_string());
    m.insert("time".to_string(), time.clone());
    m.insert("datetime".to_string(), format!("{date} {time}"));
    m.insert("now".to_string(), format!("{date} {weekday} {time}"));
    m
}

/// .llm/.agent 节点首条 user 消息末尾追加 [当前时间：…]（取 run 级固化值，节点间一致）。
fn with_time_marker(user: String, vars: &HashMap<String, String>) -> String {
    match (vars.get("date"), vars.get("weekday"), vars.get("time")) {
        (Some(d), Some(w), Some(t)) => format!("{user}\n[当前时间：{d} {w} {t}]"),
        _ => user,
    }
}

fn first_input(inputs: &HashMap<String, String>) -> String {
    inputs.get("input").cloned().or_else(|| inputs.values().next().cloned()).unwrap_or_default()
}

/// 变量渲染：`{{ name }}`，名称限 `A-Za-z0-9_.-`；未命中替换为空。
pub fn render(template: &str, vars: &HashMap<String, String>) -> String {
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len());
    let mut i = 0;
    while i < template.len() {
        if bytes[i] == b'{' && i + 1 < template.len() && bytes[i + 1] == b'{' {
            if let Some(end) = template[i + 2..].find("}}") {
                let key = template[i + 2..i + 2 + end].trim();
                let valid = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
                if valid {
                    out.push_str(vars.get(key).map(String::as_str).unwrap_or(""));
                    i = i + 2 + end + 2;
                    continue;
                }
            }
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// JSON 感知的参数渲染：模板是合法 JSON 时，先解析、对字符串值 render，再序列化。
pub fn render_arguments(template: &str, vars: &HashMap<String, String>) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(template) else {
        return render(template, vars);
    };
    let mapped = map_strings(&value, &|s| render(s, vars));
    serde_json::to_string(&mapped).unwrap_or_else(|_| render(template, vars))
}

fn map_strings(v: &serde_json::Value, f: &dyn Fn(&str) -> String) -> serde_json::Value {
    match v {
        serde_json::Value::String(s) => serde_json::Value::String(f(s)),
        serde_json::Value::Array(a) => serde_json::Value::Array(a.iter().map(|x| map_strings(x, f)).collect()),
        serde_json::Value::Object(o) => {
            serde_json::Value::Object(o.iter().map(|(k, x)| (k.clone(), map_strings(x, f))).collect())
        }
        other => other.clone(),
    }
}

/// 条件求值：支持 `and`/`且`、`or`/`或`，原子为 contains / == / != / 真值。
pub fn eval_condition(rendered: &str) -> bool {
    let or_parts = split_top(rendered, &[" or ", "或"]);
    if or_parts.len() > 1 {
        return or_parts.iter().any(|p| eval_and(p));
    }
    eval_and(rendered)
}

fn eval_and(text: &str) -> bool {
    let parts = split_top(text, &[" and ", "且"]);
    if parts.len() > 1 {
        return parts.iter().all(|p| eval_atom(p));
    }
    eval_atom(text)
}

fn split_top(text: &str, seps: &[&str]) -> Vec<String> {
    let mut parts = vec![text.to_string()];
    for sep in seps {
        parts = parts.into_iter().flat_map(|p| p.split(sep).map(|s| s.to_string()).collect::<Vec<_>>()).collect();
    }
    parts.into_iter().map(|s| s.trim().to_string()).collect()
}

fn eval_atom(text: &str) -> bool {
    let s = text.trim();
    if let Some(pos) = s.find(" contains ") {
        let l = s[..pos].trim().to_lowercase();
        let r = s[pos + " contains ".len()..].trim().to_lowercase();
        return l.contains(&r);
    }
    if let Some(pos) = s.find("==") {
        return s[..pos].trim() == s[pos + 2..].trim();
    }
    if let Some(pos) = s.find("!=") {
        return s[..pos].trim() != s[pos + 2..].trim();
    }
    let low = s.to_lowercase();
    !(s.is_empty() || low == "false" || low == "0" || low == "no" || low == "否")
}
