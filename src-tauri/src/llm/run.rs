//! 一轮对话的完整执行：工具循环、确认、流式事件、用量与轨迹。
//! 对应旧版 ChatViewModel.startGeneration + runToolLoop。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::i18n::t;
use crate::llm::payload::build_payload_with;
use crate::llm::sse;
use crate::llm::types::{StreamEvent, StreamParams};
use crate::progress::{Reporter, ToolEvent};
use crate::providers::store::chat_endpoint;
use crate::state::{AppState, ToolDecision};
use crate::store::models::{Message, MessageRole, MessageStatus, ModelConfig, Provider, ToolCall};
use crate::tools::builtin::{Builtin, ToolPolicy};
use crate::tools::context::ToolContext;
use crate::trace::{self, RunTrace, TraceEvent, TraceKind, TraceStatus};
use crate::usage;

#[allow(clippy::too_many_arguments)]
pub async fn run_turn(
    app: AppHandle,
    conversation_id: String,
    assistant_message_id: String,
    model: ModelConfig,
    provider: Provider,
    cancel: Arc<AtomicBool>,
    forced_skill_id: Option<String>,
) {
    let (endpoint, api_key) = {
        let st = app.state::<AppState>();
        let key = st
            .providers
            .lock()
            .unwrap()
            .get_key(&provider)
            .unwrap_or_default();
        (chat_endpoint(&provider), key)
    };

    let settings = app.state::<AppState>().settings.lock().unwrap().clone();

    // 可变的当前模型/服务商（handoff 到带模型的智能体时切换）
    let mut cur_model = model.clone();
    let mut cur_provider = provider.clone();
    let mut cur_endpoint = endpoint.clone();
    let mut cur_key = api_key.clone();

    // 工作区上下文
    let conv = app
        .state::<AppState>()
        .db
        .conversation_by_id(&conversation_id)
        .ok()
        .flatten();
    let workspace_root = conv
        .as_ref()
        .and_then(|c| c.workspace_path.clone())
        .filter(|p| !p.trim().is_empty())
        .map(std::path::PathBuf::from);
    let plan_mode = conv
        .as_ref()
        .and_then(|c| c.workspace_mode.clone())
        .as_deref()
        == Some("plan");
    let ctx = ToolContext {
        workspace_root: workspace_root.clone(),
        allow_write: settings.workspace_allow_write && !plan_mode,
        allow_shell: settings.workspace_allow_shell,
        run: Some(Arc::new(crate::tools::context::RunEnv {
            endpoint: endpoint.clone(),
            api_key: api_key.clone(),
            model_id: model.model_id.clone(),
            model_config_id: model.id.clone(),
            provider_id: provider.id.clone(),
            provider_name: provider.name.clone(),
            max_loops: settings.max_loops(),
            is_sub: false,
        })),
    };
    let mut extra_context = workspace_root.as_ref().map(|root| {
        format!(
            "{}：{}。{}",
            t("当前工作区根目录", "Current workspace root"),
            root.display(),
            t("文件相关操作请使用相对路径。", "Use relative paths for file operations.")
        )
    });
    if plan_mode {
        let plan = t(
            "【计划模式】当前处于计划模式：只做调研与规划，不要创建、修改或删除任何文件，也不要产生任何内容产物。\
             可以执行只读命令（读取文件、检索、git 查看、运行只读命令等）来充分了解情况。\
             请给出清晰的步骤化方案，并在结尾提示：如需执行请切换到工作模式。",
            "[Plan mode] You are in plan mode: only research and plan. Do not create, modify, or delete any files, and do not produce any artifacts. \
             You may run read-only commands to gather information. Provide a clear step-by-step plan and finish by noting: to execute, switch to Work mode.",
        );
        extra_context = Some(match extra_context {
            Some(prev) => format!("{prev}\n\n{plan}"),
            None => plan.to_string(),
        });
    }

    // 本会话开启知识库自动检索时，先检索并注入
    let mut rag_hits: Vec<crate::rag::models::RagHit> = Vec::new();
    if conv
        .as_ref()
        .and_then(|c| c.knowledge_enabled)
        .unwrap_or(false)
    {
        if let Some(query) = conv
            .as_ref()
            .and_then(|c| c.messages.iter().rev().find(|m| m.role == MessageRole::User))
            .map(|m| m.content.clone())
        {
            let st = app.state::<AppState>();
            if let Some(ectx) = crate::commands::rag::resolve_embedding(&st) {
                let mut rag = st.rag.lock().await;
                let result = rag
                    .retrieve(&query, &ectx, 4, settings.rag_min_score as f32)
                    .await;
                if let Some(ctx) = result.context {
                    extra_context = Some(match extra_context {
                        Some(existing) => format!("{existing}\n\n{ctx}"),
                        None => ctx,
                    });
                }
                rag_hits = result.hits;
            }
        }
    }

    // 每题必搜：配置为 always 时，先联网检索并注入
    {
        let sc = app
            .state::<AppState>()
            .search_config
            .lock()
            .unwrap()
            .clone();
        if sc.trigger_mode == crate::search::config::SearchTriggerMode::Always
            && sc.provider_kind != crate::search::config::SearchProviderKind::None
        {
            if let Some(query) = conv
                .as_ref()
                .and_then(|c| c.messages.iter().rev().find(|m| m.role == MessageRole::User))
                .map(|m| m.content.clone())
            {
                let st = app.state::<AppState>();
                if let Ok(results) =
                    crate::search::providers::perform(&sc, &query, sc.result_count(), &st.starry).await
                {
                    let formatted = crate::tools::builtin::web::format_results(&results);
                    extra_context = Some(match extra_context {
                        Some(existing) => format!("{existing}\n\n{formatted}"),
                        None => formatted,
                    });
                }
            }
        }
    }

    // 基座系统上下文（工作区 / RAG / 每题必搜）已并入 extra_context
    let base_context = extra_context;

    // 强制技能指令（一次性）
    let mut forced_extra: Vec<String> = Vec::new();
    let mut forced_skill_tools: Option<Vec<String>> = None;
    if let Some(sid) = &forced_skill_id {
        let st = app.state::<AppState>();
        let skills = st.skills.lock().unwrap();
        if let Some(skill) = skills
            .find(sid)
            .or_else(|| skills.skills.iter().find(|s| &s.name == sid))
        {
            forced_extra.push(format!(
                "【已选技能：{}】请严格遵循以下指令：\n\n{}",
                skill.name, skill.instructions
            ));
            forced_skill_tools = skill.declared_tools.clone();
        }
    }

    // 初始智能体（handoff 时可在轮次间切换）
    let mut current_agent = conv
        .as_ref()
        .and_then(|c| c.agent_id.clone())
        .and_then(|id| {
            app.state::<AppState>()
                .agents
                .lock()
                .unwrap()
                .find(&id)
                .cloned()
        });

    // 滚动摘要（需要时压缩较早对话）
    crate::summary::ensure_summary(&app, &conversation_id, &model).await;
    let max_loops = settings.max_loops();

    // 轨迹
    let mut run = RunTrace::begin(&conversation_id);
    run.push(
        TraceEvent::new(TraceKind::RunStart, t("开始生成", "Start")).detail(format!(
            "{} · {}",
            model.model_id,
            if model.supports_tools {
                t("工具", "tools")
            } else {
                t("对话", "chat")
            }
        )),
    );

    let started = Instant::now();
    let db = app.state::<AppState>().db.clone();
    let mut total_usage: Option<(i64, i64, Option<i64>, Option<i64>)> = None;
    let mut final_counterpart: Option<Message> = None;
    let mut final_ord: Option<i64> = None;
    let mut error: Option<String> = None;
    let cancelled = || cancel.load(Ordering::Relaxed);
    // 每回合预算：最多 2 次联网搜索 + 2 次网页抓取
    let mut search_count = 0u32;
    let mut fetch_count = 0u32;

    for round in 0..max_loops {
        if cancelled() {
            break;
        }

        // 组装本回合历史
        let conv = match db.conversation_by_id(&conversation_id) {
            Ok(Some(c)) => c,
            _ => break,
        };
        let history: Vec<Message> = conv
            .messages
            .iter()
            .filter(|m| {
                !(m.role == MessageRole::Assistant
                    && m.content.trim().is_empty()
                    && m.tool_calls.as_ref().map(|c| c.is_empty()).unwrap_or(true))
            })
            .cloned()
            .collect();
        // 每轮重算智能体提示词/技能目录与工具集（支持 handoff 切换）
        let mut round_extra: Vec<String> = Vec::new();
        if let Some(b) = &base_context {
            round_extra.push(b.clone());
        }
        round_extra.extend(forced_extra.clone());
        if let Some(a) = &current_agent {
            if !a.system_prompt.trim().is_empty() {
                round_extra.push(a.system_prompt.clone());
            }
        }
        {
            let st = app.state::<AppState>();
            let skills_enabled = st.skill_settings.lock().unwrap().enabled;
            if skills_enabled {
                let restrict: Option<std::collections::HashSet<String>> = current_agent
                    .as_ref()
                    .and_then(|a| a.skill_ids.clone())
                    .map(|v| v.into_iter().collect());
                if let Some(c) = st.skills.lock().unwrap().catalog_text(restrict.as_ref()) {
                    round_extra.push(c);
                }
            }
        }
        let round_context = if round_extra.is_empty() {
            None
        } else {
            Some(round_extra.join("\n\n"))
        };
        let mut defs = if cur_model.supports_tools {
            crate::tools::registry::all_definitions(
                &app.state::<AppState>(),
                &settings,
                current_agent.as_ref(),
            )
            .await
        } else {
            Vec::new()
        };
        // 无工作区时移除工作区类工具（read_file 保留，支持绝对路径）
        if ctx.workspace_root.is_none() {
            const WS_TOOLS: &[&str] = &[
                "list_dir", "search_text", "write_file", "edit_file", "delete_file",
                "run_command", "run_task", "git_status", "git_diff",
            ];
            defs.retain(|d| {
                d.get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|n| n.as_str())
                    .map(|n| !WS_TOOLS.contains(&n))
                    .unwrap_or(true)
            });
        }
        // 技能声明的工具作用域（只收窄）
        if let Some(scoped) = &forced_skill_tools {
            let keep: std::collections::HashSet<String> = scoped.iter().cloned().collect();
            defs.retain(|d| {
                d.get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|n| n.as_str())
                    .map(|n| {
                        keep.contains(n) || n == "load_skill" || n == "read_skill_resource"
                    })
                    .unwrap_or(false)
            });
        }
        // 计划模式：硬移除写/产出类工具 + 自定义/MCP/技能脚本 + 委派/交接
        if plan_mode {
            const FORBIDDEN: &[&str] = &[
                "write_file", "edit_file", "delete_file", "save_file", "save_to_knowledge",
                "generate_image", "compose_document", "run_workflow", "open", "run_skill_script",
                "delegate", "handoff",
            ];
            defs.retain(|d| {
                d.get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|n| n.as_str())
                    .map(|n| {
                        !FORBIDDEN.contains(&n)
                            && !n.starts_with("custom__")
                            && !crate::mcp::manager::McpManager::is_mcp_tool(n)
                    })
                    .unwrap_or(true)
            });
        }
        let tools = if defs.is_empty() { None } else { Some(defs) };
        let use_tools = tools.is_some();
        let payload = build_payload_with(
            &history,
            conv.summary.as_deref(),
            &cur_model,
            round_context.as_deref(),
            use_tools,
            app.state::<AppState>().settings.lock().unwrap().effective_english(),
        );

        // 本回合 assistant 占位
        let assistant_id = if round == 0 {
            assistant_message_id.clone()
        } else {
            uuid::Uuid::new_v4().to_string()
        };
        let mut assistant_msg = Message::new(MessageRole::Assistant, "");
        assistant_msg.id = assistant_id.clone();
        assistant_msg.status = Some(MessageStatus::Generating);
        let ord = db.message_count(&conversation_id).unwrap_or(0);
        let _ = db.upsert_message(&assistant_msg, &conversation_id, ord);

        // 多轮：为本轮助手消息通知前端创建流式节点（首轮由前端 sendText 创建）
        if round > 0 {
            let _ = app.emit(
                "llm://begin",
                json!({ "conversationId": conversation_id, "messageId": assistant_id, "head": serde_json::Value::Null }),
            );
        }

        run.push(
            TraceEvent::new(
                TraceKind::ModelRequest,
                format!("{} {}{}", t("第", "Round"), round + 1, t(" 轮请求", " request")),
            )
            .detail(format!(
                "{} {} · {} {}",
                payload.len(),
                t("条消息", "messages"),
                tools.as_ref().map(|t| t.len()).unwrap_or(0),
                t("个工具", "tools")
            ))
            .status(TraceStatus::Running),
        );

        // 事件通道 → Tauri 事件
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ToolEvent>();
        let reporter = Reporter(tx);
        let app_fwd = app.clone();
        let conv_fwd = conversation_id.clone();
        let msg_fwd = assistant_id.clone();
        let fwd = tauri::async_runtime::spawn(async move {
            while let Some(ev) = rx.recv().await {
                forward_tool_event(&app_fwd, &conv_fwd, &msg_fwd, ev);
            }
        });

        let params = StreamParams {
            endpoint: cur_endpoint.clone(),
            api_key: cur_key.clone(),
            model: cur_model.model_id.clone(),
            messages: payload.clone(),
            temperature: cur_model.temperature,
            max_tokens: cur_model.max_tokens,
            top_p: cur_model.top_p,
            tools: tools.clone(),
        };

        let mut rx_stream = sse::stream_chat(params);
        let mut acc = String::new();
        let mut reasoning = String::new();
        let mut tool_calls: Vec<ToolCall> = Vec::new();
        let mut round_usage: Option<(i64, i64, Option<i64>, Option<i64>)> = None;

        // 可取消的流式读取：select! 轮询取消标志，服务端静默时也能立即停止
        loop {
            if cancelled() {
                break;
            }
            let next = tokio::select! {
                maybe = rx_stream.recv() => maybe,
                _ = tokio::time::sleep(std::time::Duration::from_millis(120)) => continue,
            };
            match next {
                Some(Ok(StreamEvent::Content(text))) => {
                    acc.push_str(&text);
                    let _ = app.emit(
                        "llm://delta",
                        json!({ "conversationId": conversation_id, "messageId": assistant_id, "text": text }),
                    );
                }
                Some(Ok(StreamEvent::Reasoning(text))) => {
                    reasoning.push_str(&text);
                    let _ = app.emit(
                        "llm://reasoning",
                        json!({ "conversationId": conversation_id, "messageId": assistant_id, "text": text }),
                    );
                }
                Some(Ok(StreamEvent::Usage { prompt_tokens, completion_tokens, reasoning_tokens, cache_hit_tokens })) => {
                    round_usage = Some((prompt_tokens, completion_tokens, reasoning_tokens, cache_hit_tokens));
                }
                Some(Ok(StreamEvent::ToolCall(call))) => tool_calls.push(call),
                Some(Ok(StreamEvent::Finished { .. })) => {}
                Some(Err(e)) => {
                    error = Some(e.to_string());
                    break;
                }
                None => break,
            }
        }

        if let Some((p, c, rt, ch)) = round_usage {
            // 前缀缓存观测：逐轮输出命中情况（DeepSeek hit/miss、OpenAI cached_tokens）
            tracing::info!(
                target: "verba_lib::llm",
                "回合 tokens：prompt={p} completion={c} cache_hit={}{}",
                ch.map(|v| v.to_string()).unwrap_or_else(|| "n/a".into()),
                ch.map(|v| format!("（命中率 {:.0}%）", if p > 0 { v as f64 / p as f64 * 100.0 } else { 0.0 })).unwrap_or_default(),
            );
            total_usage = Some(match total_usage {
                Some((tp, tc, tr, _)) => (tp + p, tc + c, tr.or(rt), ch),
                None => (p, c, rt, ch),
            });
        }

        // 落库本回合 assistant
        assistant_msg.content = acc.clone();
        assistant_msg.reasoning = (!reasoning.is_empty()).then(|| reasoning.clone());
        assistant_msg.tool_calls = (!tool_calls.is_empty()).then(|| tool_calls.clone());
        assistant_msg.status = Some(if error.is_some() {
            MessageStatus::Failed
        } else {
            MessageStatus::Done
        });
        let _ = db.upsert_message(&assistant_msg, &conversation_id, ord);

        if error.is_some() || cancelled() {
            final_counterpart = Some(assistant_msg);
            final_ord = Some(ord);
            break;
        }

        if tool_calls.is_empty() {
            final_counterpart = Some(assistant_msg);
            final_ord = Some(ord);
            break;
        }

        // 执行工具
        for call in &tool_calls {
            run.push(
                TraceEvent::new(TraceKind::ToolCall, call.name.clone())
                    .status(TraceStatus::Running),
            );

            // handoff：真实切换当前智能体（后续轮次以此身份继续）
            let handoff = if call.name == "handoff" {
                let target = crate::tools::args::string(&call.arguments, "agent");
                let mut switched: Option<String> = None;
                if let Some(t) = target {
                    let st = app.state::<AppState>();
                    let found = {
                        let store = st.agents.lock().unwrap();
                        store.agents.iter().find(|a| a.name == t).cloned()
                    };
                    if let Some(a) = found {
                        switched = Some(a.name.clone());
                        // 该智能体绑定了模型：切换当前模型/服务商
                        if let Some(mid) = a.model_config_id.clone() {
                            let ps = st.providers.lock().unwrap();
                            if let Some(m) = ps.model(&mid) {
                                if let Some(p) = ps.provider(&m.provider_id) {
                                    if let Some(k) = ps.get_key(p) {
                                        cur_endpoint = crate::providers::store::chat_endpoint(p);
                                        cur_key = k;
                                        cur_model = m.clone();
                                        cur_provider = p.clone();
                                    }
                                }
                            }
                        }
                        current_agent = Some(a);
                    }
                }
                run.push(
                    TraceEvent::new(TraceKind::Handoff, "交接")
                        .detail(switched.clone().unwrap_or_default()),
                );
                Some(match switched {
                    Some(name) => format!("已交接给「{name}」，后续请以其身份继续。"),
                    None => "未找到目标智能体。".to_string(),
                })
            } else {
                None
            };

            // 实时工具卡片（供前端在流式区显示进度）
            let is_handoff = handoff.is_some();
            let tool_ui_id = uuid::Uuid::new_v4().to_string();
            if !is_handoff {
                let _ = app.emit(
                    "llm://tool",
                    json!({ "conversationId": conversation_id, "id": tool_ui_id,
                        "name": call.name, "status": "running" }),
                );
            }

            // 在执行前计算展示详情（edit/write 的 diff 依赖原始文件内容）
            let detail = Builtin::from_name(&call.name)
                .and_then(|b| b.confirmation_detail(&call.arguments, &ctx));

            let result = if let Some(r) = handoff {
                r
            } else {
                // 每回合预算控制
                let over_budget = match call.name.as_str() {
                    "web_search" => {
                        let over = search_count >= 2;
                        if !over {
                            search_count += 1;
                        }
                        over
                    }
                    "web_fetch" => {
                        let over = fetch_count >= 2;
                        if !over {
                            fetch_count += 1;
                        }
                        over
                    }
                    _ => false,
                };
                if over_budget {
                    t(
                        "本轮该工具的调用次数已达上限（搜索/抓取各最多 2 次），请基于已有信息作答。",
                        "This tool's per-turn limit is reached (max 2 searches / 2 fetches); answer with what you have.",
                    )
                    .to_string()
                } else {
                    let decision = resolve_decision(&app, call, &ctx, cancel.clone()).await;
                    if decision == ToolDecision::Deny {
                        t("用户拒绝了该工具调用。", "The user denied this tool call.").to_string()
                    } else {
                        execute_tool(&app, call, &ctx, &reporter, cancel.clone()).await
                    }
                }
            };

            if !is_handoff {
                let _ = app.emit(
                    "llm://tool",
                    json!({ "conversationId": conversation_id, "id": tool_ui_id,
                        "name": call.name, "status": "done",
                        "output": truncate(&result, 4000), "detail": detail }),
                );
            }

            run.push(
                TraceEvent::new(TraceKind::ToolResult, call.name.clone())
                    .detail(truncate(&result, 200)),
            );

            let tool_msg = Message {
                id: uuid::Uuid::new_v4().to_string(),
                role: MessageRole::Tool,
                content: result,
                tool_calls: None,
                tool_call_id: Some(call.id.clone()),
                name: Some(call.name.clone()),
                created_at: crate::util::time::now_epoch(),
                image_local_path: None,
                image_width: None,
                image_height: None,
                status: Some(MessageStatus::Done),
                duration: None,
                derived_from_message_id: None,
                derivation: None,
                trace_run_id: Some(run.id.clone()),
                tool_detail: detail,
                reasoning: None,
                reasoning_tokens: None,
                knowledge_sources: None,
                knowledge_scores: None,
                knowledge_images: None,
                knowledge_source_names: None,
            };
            let tord = db.message_count(&conversation_id).unwrap_or(0);
            let _ = db.upsert_message(&tool_msg, &conversation_id, tord);
        }

        // 关闭事件通道（释放发送端）后，等待转发任务自然结束（否则永久阻塞）
        drop(reporter);
        let _ = fwd.await;
        let _ = round;
    }

    // 工具轮耗尽仍未收尾：补一条说明，避免"空回答"
    if final_counterpart.is_none() {
        let mut note = Message::new(
            MessageRole::Assistant,
            format!(
                "{} {} {}",
                t("（已达到最大工具轮数", "(Reached the max tool rounds"),
                max_loops,
                t("，停止继续调用工具。）", "; stopped calling tools.)")
            ),
        );
        note.status = Some(MessageStatus::Done);
        let ord = db.message_count(&conversation_id).unwrap_or(0);
        let _ = db.upsert_message(&note, &conversation_id, ord);
        final_counterpart = Some(note);
        final_ord = Some(ord);
    }

    // 把自动检索命中写回到最终助手消息（供消息区展示来源/图片）
    if !rag_hits.is_empty() {
        if let (Some(mut msg), Some(o)) = (final_counterpart.clone(), final_ord) {
            let mut images: Vec<String> = Vec::new();
            for h in &rag_hits {
                for im in &h.images {
                    if !images.contains(im) {
                        images.push(im.clone());
                    }
                }
            }
            msg.knowledge_sources = Some(rag_hits.iter().map(|h| h.path.clone()).collect());
            msg.knowledge_scores = Some(rag_hits.iter().map(|h| h.score).collect());
            msg.knowledge_source_names = Some(rag_hits.iter().map(|h| h.name.clone()).collect());
            msg.knowledge_images = if images.is_empty() { None } else { Some(images) };
            let _ = db.upsert_message(&msg, &conversation_id, o);
        }
    }

    let duration = started.elapsed().as_secs_f64();

    // 用量
    if let Some((p, c, _, _)) = total_usage {
        let _ = usage::record(
            &db,
            &cur_provider.id,
            &cur_provider.name,
            &cur_model.id,
            &cur_model.display_name,
            p,
            c,
            false,
        );
    } else if let Some(final_msg) = &final_counterpart {
        let p = usage::estimate_text(&final_msg.content);
        let _ = usage::record(&db, &cur_provider.id, &cur_provider.name, &cur_model.id, &cur_model.display_name, p, 0, true);
    }

    // 轨迹收尾
    run.push(
        TraceEvent::new(
            TraceKind::RunEnd,
            if cancelled() {
                t("已取消", "Canceled")
            } else {
                t("完成", "Done")
            },
        )
        .detail(format!("{} {:.1}s", t("总耗时", "Total"), duration))
        .status(if error.is_some() || cancelled() {
            TraceStatus::Failed
        } else {
            TraceStatus::Done
        })
        .duration_ms((duration * 1000.0) as i64),
    );
    run.finish();
    let _ = trace::persist(&db, &run);

    if let Some(mut c) = db.conversation_by_id(&conversation_id).ok().flatten() {
        c.updated_at = crate::util::time::now_epoch();
        let _ = db.upsert_conversation(&c);
    }

    if let Some(st) = app.try_state::<AppState>() {
        st.llm_cancels.lock().unwrap().remove(&assistant_message_id);
    }

    let final_id = final_counterpart
        .as_ref()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| assistant_message_id.clone());
    let final_content = final_counterpart.map(|m| m.content).unwrap_or_default();

    // 输出护栏：提示，或按规则拦截（拦截时置为失败）
    {
        let st = app.state::<AppState>();
        let g_enabled = st.settings.lock().unwrap().guardrails_enabled;
        let gr = st.guardrails.lock().unwrap();
        if g_enabled {
            if let Some(hit) = gr.check(&final_content, crate::guardrails::GuardrailScope::Output) {
                let msg = format!("输出触发护栏：{}", hit.rule_name);
                let _ = app.emit("notice://show", json!({ "message": msg.clone() }));
                if hit.action == crate::guardrails::GuardrailAction::Block && error.is_none() {
                    error = Some(format!("已拦截：{msg}"));
                }
            }
        }
    }

    match error {
        Some(message) => {
            let _ = app.emit(
                "llm://error",
                json!({ "conversationId": conversation_id, "messageId": final_id, "message": message }),
            );
        }
        None => {
            let _ = app.emit(
                "llm://done",
                json!({
                    "conversationId": conversation_id,
                    "messageId": final_id,
                    "content": final_content,
                    "duration": duration,
                }),
            );
        }
    }
}

fn forward_tool_event(app: &AppHandle, conversation_id: &str, message_id: &str, event: ToolEvent) {
    match event {
        ToolEvent::Status(text) => {
            let _ = app.emit(
                "llm://tool-status",
                json!({ "conversationId": conversation_id, "messageId": message_id, "text": text }),
            );
        }
        ToolEvent::RunBegin { id, command, directory } => {
            let _ = app.emit(
                "run://begin",
                json!({ "id": id, "command": command, "directory": directory }),
            );
        }
        ToolEvent::RunOutput { id, text } => {
            let _ = app.emit("run://output", json!({ "id": id, "text": text }));
        }
        ToolEvent::RunEnd { id, exit_code, cancelled, timed_out } => {
            let _ = app.emit(
                "run://end",
                json!({ "id": id, "exitCode": exit_code, "cancelled": cancelled, "timedOut": timed_out }),
            );
        }
    }
}

async fn resolve_decision(
    app: &AppHandle,
    call: &ToolCall,
    ctx: &ToolContext,
    cancel: Arc<AtomicBool>,
) -> ToolDecision {
    let Some(tool) = Builtin::from_name(&call.name) else {
        return ToolDecision::AllowOnce;
    };
    let st = app.state::<AppState>();
    if st.session_allow_all.load(Ordering::Relaxed)
        || st.session_allowed.lock().unwrap().contains(tool.name())
    {
        return ToolDecision::AllowOnce;
    }
    let policy = st.settings.lock().unwrap().policy(tool);
    if policy != ToolPolicy::Ask {
        return ToolDecision::AllowOnce;
    }

    let (tx, rx) = tokio::sync::oneshot::channel();
    {
        let st = app.state::<AppState>();
        st.confirmations
            .lock()
            .unwrap()
            .insert(call.id.clone(), (tool.name().to_string(), tx));
    }
    let detail = tool.confirmation_detail(&call.arguments, ctx);
    let _ = app.emit(
        "tool://confirm",
        json!({
            "callId": call.id,
            "toolName": call.name,
            "title": tool.display_name(),
            "message": t("是否允许执行该工具？", "Allow this tool to run?"),
            "detail": detail,
        }),
    );
    // 可取消等待：用户点停止时立即按拒绝处理
    let mut rx = rx;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let st = app.state::<AppState>();
            st.confirmations.lock().unwrap().remove(&call.id);
            let _ = app.emit("tool://confirm", serde_json::Value::Null);
            return ToolDecision::Deny;
        }
        tokio::select! {
            res = &mut rx => return res.unwrap_or(ToolDecision::Deny),
            _ = tokio::time::sleep(std::time::Duration::from_millis(120)) => {}
        }
    }
}

/// 执行工具：从 state 取 StarryService 执行。
async fn execute_tool(
    app: &AppHandle,
    call: &ToolCall,
    ctx: &ToolContext,
    reporter: &Reporter,
    cancel: Arc<AtomicBool>,
) -> String {
    let st = app.state::<AppState>();
    crate::tools::registry::execute_call(&st, call, ctx, reporter, cancel).await
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}
