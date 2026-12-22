// 部分模块/方法用于后续里程碑，暂允许未使用
#![allow(dead_code)]

mod agents;
mod commands;
mod customtools;
mod error;
mod guardrails;
mod i18n;
mod llm;
mod logging;
mod mcp;
mod platform;
mod progress;
mod providers;
mod rag;
mod search;
mod settings;
mod skills;
mod state;
mod store;
mod summary;
mod tools;
mod trace;
mod usage;
mod util;
mod workflow;
mod workspace;

use tauri::Manager;

/// 组装全局快捷键字符串（如 "CommandOrControl+Shift+P"）。
pub(crate) fn shortcut_spec(key: &str, mods: &[String]) -> Option<String> {
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for m in mods {
        let p = match m.as_str() {
            "cmd" | "command" | "super" => "CommandOrControl",
            "ctrl" | "control" => "Control",
            "alt" | "option" => "Alt",
            "shift" => "Shift",
            _ => continue,
        };
        parts.push(p.to_string());
    }
    parts.push(key.to_uppercase());
    Some(parts.join("+"))
}

/// （重新）注册「计划/工作模式」全局快捷键。
pub(crate) fn register_mode_shortcut(app: &tauri::AppHandle) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let _ = app.global_shortcut().unregister_all();
    let (key, mods, disabled) = {
        let st = app.state::<state::AppState>();
        let s = st.settings.lock().unwrap();
        (
            s.workspace_mode_shortcut_key.clone(),
            s.workspace_mode_shortcut_mods.clone(),
            s.workspace_mode_shortcut_disabled,
        )
    };
    if disabled {
        return;
    }
    if let Some(spec) = shortcut_spec(&key, &mods) {
        let handle = app.clone();
        let _ = app.global_shortcut().on_shortcut(spec.as_str(), move |_app, _sc, event| {
            use tauri::Emitter;
            use tauri_plugin_global_shortcut::ShortcutState;
            if event.state == ShortcutState::Pressed {
                let _ = handle.emit("mode://toggle", ());
            }
        });
    }
}

/// 百分号解码（用于 verba-file:// 路径）。
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 组装命令列表（tauri-specta 据此生成 TS 类型与调用包装）。
pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new().commands(tauri_specta::collect_commands![
        commands::system::app_version,
        commands::system::ping,
        commands::system::save_image,
        commands::system::write_binary_base64,
        commands::system::compose_render_done,
        commands::system::font_count,
        commands::system::font_clear,
        commands::system::read_text_file,
        commands::system::read_document_text,
        commands::system::write_text_file,
        commands::system::write_document_file,
        commands::system::ocr_image,
        commands::system::ocr_image_bytes,
        commands::provider::provider_list,
        commands::provider::provider_add,
        commands::provider::provider_update,
        commands::provider::provider_delete,
        commands::provider::model_list,
        commands::provider::model_add,
        commands::provider::model_update,
        commands::provider::model_upsert,
        commands::provider::model_delete,
        commands::provider::secret_present,
        commands::provider::secret_set,
        commands::conv::conv_list,
        commands::conv::conv_get,
        commands::conv::conv_create,
        commands::conv::conv_delete,
        commands::conv::conv_delete_all,
        commands::conv::conv_rename,
        commands::conv::conv_set_model,
        commands::conv::msg_append,
        commands::conv::msg_update_content,
        commands::conv::msg_delete,
        commands::conv::conv_set_workspace,
        commands::conv::conv_set_knowledge,
        commands::conv::conv_set_workspace_mode,
        commands::conv::conv_set_agent,
        commands::llm::llm_chat,
        commands::llm::llm_cancel,
        commands::llm::tool_confirm_respond,
        commands::search::search_query,
        commands::search::search_config_get,
        commands::search::search_config_set,
        commands::search::search_config_set_key,
        commands::trace::trace_get,
        commands::usage::usage_list,
        commands::tools::tool_list,
        commands::tools::tool_schemas,
        commands::tools::tool_set_enabled,
        commands::tools::tool_set_policy,
        commands::tools::tool_set_max_loops,
        commands::tools::tool_set_web_search,
        commands::workspace::workspace_get,
        commands::workspace::workspace_set_write,
        commands::workspace::workspace_set_shell,
        commands::workspace::workspace_remember,
        commands::workspace::workspace_command_config,
        commands::workspace::workspace_set_command_config,
        commands::customtool::customtool_list,
        commands::customtool::customtool_upsert,
        commands::customtool::customtool_delete,
        commands::customtool::customtool_set_enabled,
        commands::customtool::customtool_set_shell,
        commands::customtool::customtool_secret_list,
        commands::customtool::customtool_secret_set,
        commands::customtool::customtool_secret_delete,
        commands::customtool::customtool_secret_rename,
        commands::customtool::customtool_test,
        commands::mcp::mcp_list,
        commands::mcp::mcp_upsert,
        commands::mcp::mcp_delete,
        commands::mcp::mcp_refresh,
        commands::mcp::mcp_set_enabled,
        commands::mcp::mcp_call,
        commands::log::log_dir,
        commands::log::log_export,
        commands::settings::settings_get,
        commands::settings::settings_set_language,
        commands::settings::settings_set_language_mode,
        commands::settings::settings_set_notifications,
        commands::settings::settings_set_max_concurrent,
        commands::settings::settings_set_summary_model,
        commands::settings::settings_set_search_result_count,
        commands::settings::settings_set_search_trigger_mode,
        commands::settings::settings_set_theme_accent,
        commands::settings::settings_set_theme_mode,
        commands::settings::settings_set_image_model,
        commands::settings::settings_set_llm_idle_timeout,
        commands::settings::settings_set_parallel_limit,
        commands::settings::settings_set_workflow_follow,
        commands::settings::settings_set_mode_shortcut,
        commands::rag::rag_state,
        commands::rag::rag_set_enabled,
        commands::rag::rag_set_embedding_model,
        commands::rag::rag_set_ocr,
        commands::rag::rag_set_min_score,
        commands::rag::rag_import_files,
        commands::rag::rag_import_folder,
        commands::rag::rag_refresh,
        commands::rag::rag_remove_root,
        commands::rag::rag_remove_file,
        commands::rag::rag_clear,
        commands::rag::rag_search,
        commands::rag::rag_note_content,
        commands::rag::rag_save_note_file,
        commands::rag::rag_organize,
        commands::agent::agent_list,
        commands::agent::agent_upsert,
        commands::agent::agent_delete,
        commands::agent::agent_duplicate,
        commands::agent::agent_import,
        commands::agent::agent_export,
        commands::agent::agent_generate,
        commands::guardrail::guardrail_list,
        commands::guardrail::guardrail_upsert,
        commands::guardrail::guardrail_delete,
        commands::guardrail::guardrail_enabled,
        commands::guardrail::guardrail_set_enabled,
        commands::skill::skill_state,
        commands::skill::skill_set_enabled,
        commands::skill::skill_set_allow_scripts,
        commands::skill::skill_set_on,
        commands::skill::skill_write,
        commands::skill::skill_delete,
        commands::skill::skill_export,
        commands::skill::skill_import_url,
        commands::skill::skill_import,
        commands::skill::skill_generate,
        commands::skill::skill_write_resource,
        commands::skill::skill_delete_resource,
        commands::graph::graph_list,
        commands::graph::graph_get,
        commands::graph::graph_history,
        commands::graph::graph_history_delete,
        commands::graph::graph_history_clear,
        commands::graph::graph_upsert,
        commands::graph::graph_delete,
        commands::graph::graph_import,
        commands::graph::graph_export,
        commands::graph::graph_run,
        commands::graph::graph_cancel,
    ])
    // i64 字段（token 数等）在前端以 number 表示
    .dangerously_cast_bigints_to_number()
}

pub fn run() {
    let builder = specta_builder();

    #[cfg(debug_assertions)]
    builder
        .export(
            specta_typescript::Typescript::default(),
            "../src/ipc/bindings.ts",
        )
        .expect("导出 TypeScript 绑定失败");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .on_menu_event(|app, event| {
            use tauri::Emitter;
            match event.id().as_ref() {
                "settings" => {
                    let _ = app.emit("menu://open", serde_json::json!({ "label": "settings" }));
                }
                "about" => {
                    let _ = app.emit("menu://open", serde_json::json!({ "label": "about" }));
                }
                "usage" => {
                    let _ = app.emit("menu://open", serde_json::json!({ "label": "usage" }));
                }
                "check-update" => {
                    let _ = app.emit("menu://check-update", serde_json::json!({}));
                }
                "export-log" => {
                    let _ = app.emit("menu://export-log", serde_json::json!({}));
                }
                "open-logs" => {
                    let _ = app.emit("menu://open-logs", serde_json::json!({}));
                }
                "open-skills" => {
                    let _ = app.emit("menu://open-skills", serde_json::json!({}));
                }
                id if id.starts_with("m-") => {
                    let tab = &id[2..];
                    let _ = app.emit(
                        "menu://open",
                        serde_json::json!({ "label": "manager", "tab": tab }),
                    );
                }
                _ => {}
            }
        })
        .register_uri_scheme_protocol("verba-file", |_ctx, request| {
            // 本地图片加载：verba-file://<percent-encoded 绝对路径>
            let raw = percent_decode(&request.uri().path().to_string());
            let p = std::path::Path::new(&raw);
            match std::fs::read(p) {
                Ok(bytes) => {
                    let ext = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let mime = match ext.as_str() {
                        "png" => "image/png",
                        "jpg" | "jpeg" => "image/jpeg",
                        "gif" => "image/gif",
                        "webp" => "image/webp",
                        "svg" => "image/svg+xml",
                        _ => "application/octet-stream",
                    };
                    tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", mime)
                        .header("Access-Control-Allow-Origin", "*")
                        .body(bytes)
                        .unwrap()
                }
                Err(_) => tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap(),
            }
        })
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            let _ = builder.mount_events(app);
            install_menu(app)?;

            let handle = app.handle().clone();
            let data_dir = platform::paths::data_dir(&handle);
            crate::logging::init(&data_dir.join("logs"));
            let db_path = data_dir.join("verba.sqlite");
            let db = store::db::VerbaDb::open(&db_path).expect("打开 verba.sqlite 失败");
            let proxy_env = platform::proxy::system_proxy_env();
            app.manage(state::AppState::new(db, data_dir, proxy_env));
            let _ = app.state::<state::AppState>().app_handle.set(handle.clone());
            register_mode_shortcut(&handle);
            {
                let secs = app
                    .state::<state::AppState>()
                    .settings
                    .lock()
                    .unwrap()
                    .llm_idle_timeout_secs;
                crate::llm::sse::set_idle_timeout_secs(secs);
            }

            // 知识库进度事件发送目标
            {
                let st = app.state::<state::AppState>();
                tauri::async_runtime::block_on(async {
                    st.rag.lock().await.set_emitter(handle.clone());
                });
            }
            // 启动后延迟 4s 自动扫描知识库（仅在开启 RAG 时）
            let scan_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                if let Some(st) = scan_handle.try_state::<state::AppState>() {
                    commands::rag::run_auto_scan(&st).await;
                }
            });
            // 工作流触发器：每 60 秒轮询一次
            let trig_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    workflow::graph_triggers::tick(&trig_handle).await;
                }
            });
            // 图式工作流目录监听（FSEvents 语义）
            workflow::graph_triggers::start_watchers(handle.clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("构建 Tauri 应用失败");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(st) = app_handle.try_state::<state::AppState>() {
                tauri::async_runtime::block_on(st.starry.stop());
            }
        }
    });
}

#[cfg(target_os = "macos")]
fn install_menu(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    let h = app.handle();
    let about = MenuItem::with_id(h, "about", "关于 Verba", true, None::<&str>)?;
    let check_update = MenuItem::with_id(h, "check-update", "检查更新…", true, None::<&str>)?;
    let settings = MenuItem::with_id(h, "settings", "设置…", true, Some("CmdOrCtrl+,"))?;
    let usage = MenuItem::with_id(h, "usage", "用量统计", true, None::<&str>)?;
    let app_menu = Submenu::with_items(
        h,
        "Verba",
        true,
        &[
            &about,
            &check_update,
            &PredefinedMenuItem::separator(h)?,
            &settings,
            &usage,
            &PredefinedMenuItem::separator(h)?,
            &PredefinedMenuItem::hide(h, None)?,
            &PredefinedMenuItem::hide_others(h, None)?,
            &PredefinedMenuItem::show_all(h, None)?,
            &PredefinedMenuItem::separator(h)?,
            &PredefinedMenuItem::quit(h, None)?,
        ],
    )?;
    let window_menu = Submenu::with_items(
        h,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(h, None)?,
            &PredefinedMenuItem::maximize(h, None)?,
            &PredefinedMenuItem::separator(h)?,
            &PredefinedMenuItem::close_window(h, None)?,
            &PredefinedMenuItem::separator(h)?,
            &PredefinedMenuItem::fullscreen(h, None)?,
        ],
    )?;
    let manager = Submenu::with_items(
        h,
        "管理",
        true,
        &[
            &MenuItem::with_id(h, "m-tools", "工具管理…", true, None::<&str>)?,
            &MenuItem::with_id(h, "m-skills", "技能管理…", true, None::<&str>)?,
            &MenuItem::with_id(h, "m-agents", "智能体管理…", true, None::<&str>)?,
            &MenuItem::with_id(h, "m-mcp", "MCP 服务器…", true, None::<&str>)?,
            &MenuItem::with_id(h, "m-customtools", "自定义工具…", true, None::<&str>)?,
            &MenuItem::with_id(h, "m-guardrails", "护栏…", true, None::<&str>)?,
            &MenuItem::with_id(h, "m-workflows", "工作流…", true, None::<&str>)?,
            &MenuItem::with_id(h, "m-rag", "本地知识库…", true, None::<&str>)?,
        ],
    )?;
    let diagnostics = Submenu::with_items(
        h,
        "诊断",
        true,
        &[
            &MenuItem::with_id(h, "export-log", "导出诊断日志…", true, None::<&str>)?,
            &MenuItem::with_id(h, "open-logs", "打开日志文件夹", true, None::<&str>)?,
            &MenuItem::with_id(h, "open-skills", "打开技能目录", true, None::<&str>)?,
        ],
    )?;
    let edit = Submenu::with_items(
        h,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(h, None)?,
            &PredefinedMenuItem::redo(h, None)?,
            &PredefinedMenuItem::separator(h)?,
            &PredefinedMenuItem::cut(h, None)?,
            &PredefinedMenuItem::copy(h, None)?,
            &PredefinedMenuItem::paste(h, None)?,
            &PredefinedMenuItem::select_all(h, None)?,
        ],
    )?;
    let menu = Menu::with_items(h, &[&app_menu, &manager, &diagnostics, &edit, &window_menu])?;
    app.set_menu(menu)?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn install_menu(_app: &tauri::App) -> tauri::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    /// 生成前端 TS 绑定：`cargo test export_bindings`
    #[test]
    fn export_bindings() {
        super::specta_builder()
            .export(
                specta_typescript::Typescript::default(),
                "../src/ipc/bindings.ts",
            )
            .expect("导出 TypeScript 绑定失败");
    }
}
