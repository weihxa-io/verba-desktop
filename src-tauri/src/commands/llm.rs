//! 对话命令：写入 user 消息并启动后台工具循环。事件见 CONTRACTS。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, CmdResult};
use crate::llm::run::run_turn;
use crate::state::AppState;
use crate::store::models::{Message, MessageRole};

#[tauri::command]
pub async fn llm_chat(
    app: AppHandle,
    state: State<'_, AppState>,
    conversation_id: String,
    assistant_message_id: String,
    content: String,
    forced_skill_id: Option<String>,
    derived_from_message_id: Option<String>,
    derivation: Option<crate::store::models::DerivationKind>,
) -> CmdResult<()> {
    let conv = state
        .db
        .conversation_by_id(&conversation_id)?
        .ok_or_else(|| AppError::msg("会话不存在"))?;

    // 输入护栏
    {
        let gr = state.guardrails.lock().unwrap();
        if let Some(hit) = gr.check(&content, crate::guardrails::GuardrailScope::Input) {
            if hit.action == crate::guardrails::GuardrailAction::Block {
                return Err(AppError::msg(format!("内容被护栏拦截：{}", hit.rule_name)).into());
            }
            let _ = app.emit(
                "notice://show",
                serde_json::json!({ "message": format!("输入触发护栏：{}", hit.rule_name) }),
            );
        }
    }

    let (model, provider) = {
        let store = state.providers.lock().unwrap();
        let model = store
            .model(&conv.model_config_id)
            .ok_or_else(|| AppError::msg("会话未配置模型"))?
            .clone();
        let provider = store
            .provider(&model.provider_id)
            .ok_or_else(|| AppError::msg("模型所属服务商不存在"))?
            .clone();
        (model, provider)
    };

    // 写入 user 消息（编辑/重答时带派生信息）
    let mut user_msg = Message::new(MessageRole::User, content);
    user_msg.derived_from_message_id = derived_from_message_id;
    user_msg.derivation = derivation;
    let ord = state.db.message_count(&conversation_id)?;
    state.db.upsert_message(&user_msg, &conversation_id, ord)?;
    if let Some(mut c) = state.db.conversation_by_id(&conversation_id)? {
        c.updated_at = crate::util::time::now_epoch();
        // 首条用户消息到达且标题仍是默认值时，自动用消息前 20 字命名
        let is_default = c.title.trim().is_empty() || c.title == "新对话";
        if ord == 0 && is_default {
            let prefix: String = user_msg.content.trim().chars().take(20).collect();
            if !prefix.is_empty() {
                c.title = prefix;
            }
        }
        state.db.upsert_conversation(&c)?;
    }

    let cancel = Arc::new(AtomicBool::new(false));
    state
        .llm_cancels
        .lock()
        .unwrap()
        .insert(assistant_message_id.clone(), cancel.clone());

    let app2 = app.clone();
    let conv_id = conversation_id.clone();
    let asst_id = assistant_message_id.clone();
    tauri::async_runtime::spawn(async move {
        run_turn(app2, conv_id, asst_id, model, provider, cancel, forced_skill_id).await;
    });

    Ok(())
}

#[tauri::command]
pub fn llm_cancel(state: State<'_, AppState>, message_id: String) -> CmdResult<()> {
    if let Some(flag) = state.llm_cancels.lock().unwrap().get(&message_id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// 工具确认回执
#[tauri::command]
pub fn tool_confirm_respond(
    app: AppHandle,
    call_id: String,
    decision: String,
    remember: Option<String>,
) -> CmdResult<()> {
    use crate::state::ToolDecision;
    let st = app.state::<AppState>();
    let decision_enum = match decision.as_str() {
        "deny" => ToolDecision::Deny,
        "allow" => match remember.as_deref() {
            Some("session") => ToolDecision::AllowSession,
            Some("always") => ToolDecision::AllowAlways,
            _ => ToolDecision::AllowOnce,
        },
        _ => ToolDecision::Deny,
    };

    if let Some((tool_name, tx)) = st.confirmations.lock().unwrap().remove(&call_id) {
        match decision_enum {
            ToolDecision::AllowSession => {
                st.session_allowed.lock().unwrap().insert(tool_name);
            }
            ToolDecision::AllowAlways => {
                st.session_allowed.lock().unwrap().insert(tool_name.clone());
                let mut settings = st.settings.lock().unwrap();
                settings
                    .tool_policy
                    .insert(tool_name, crate::tools::builtin::ToolPolicy::Auto);
                let _ = settings.save(&st.db);
            }
            _ => {}
        }
        let _ = tx.send(decision_enum);
    }
    Ok(())
}
