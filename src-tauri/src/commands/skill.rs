use std::collections::HashMap;
use std::path::PathBuf;

use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::error::{AppError, CmdResult};
use crate::skills::{Skill, SkillSource};
use crate::state::AppState;
use crate::store::models::{Message, MessageRole};

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SkillState {
    pub skills: Vec<Skill>,
    pub enabled: bool,
    pub allow_scripts: bool,
    pub on: HashMap<String, bool>,
    pub user_dir: String,
}

#[tauri::command]
pub fn skill_state(state: State<'_, AppState>) -> SkillState {
    let skills = state.skills.lock().unwrap().skills.clone();
    let user_dir = state.skills.lock().unwrap().user_dir.to_string_lossy().into_owned();
    let s = state.skill_settings.lock().unwrap().clone();
    SkillState {
        skills,
        enabled: s.enabled,
        allow_scripts: s.allow_scripts,
        on: s.on,
        user_dir,
    }
}

#[tauri::command]
pub fn skill_set_enabled(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut s = state.skill_settings.lock().unwrap();
    s.enabled = value;
    s.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn skill_set_allow_scripts(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut s = state.skill_settings.lock().unwrap();
    s.allow_scripts = value;
    s.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn skill_write(
    state: State<'_, AppState>,
    id: String,
    name: String,
    description: String,
    instructions: String,
) -> CmdResult<()> {
    let user_dir = state.skills.lock().unwrap().user_dir.clone();
    let dir = user_dir.join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let content = format!("---\nname: {name}\ndescription: {description}\n---\n\n{instructions}");
    std::fs::write(dir.join("SKILL.md"), content).map_err(|e| e.to_string())?;
    *state.skills.lock().unwrap() = crate::skills::SkillStore::new(&state.data_dir);
    Ok(())
}

#[tauri::command]
pub fn skill_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let user_dir = state.skills.lock().unwrap().user_dir.clone();
    let dir = user_dir.join(&id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    *state.skills.lock().unwrap() = crate::skills::SkillStore::new(&state.data_dir);
    Ok(())
}

#[tauri::command]
pub fn skill_set_on(state: State<'_, AppState>, id: String, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut s = state.skill_settings.lock().unwrap();
    s.on.insert(id, value);
    s.save(&db)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SkillDraft {
    pub name: String,
    pub description: String,
    pub instructions: String,
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "skill".to_string()
    } else {
        out
    }
}

fn unique_id(dir: &std::path::Path, name: &str) -> String {
    let mut candidate = name.to_string();
    let mut i = 2;
    while dir.join(&candidate).exists() {
        candidate = format!("{name}-{i}");
        i += 1;
    }
    candidate
}

/// 从 SKILL.md 文件或包含 SKILL.md 的文件夹导入为自定义技能，返回新技能 id。
#[tauri::command]
pub fn skill_import(state: State<'_, AppState>, path: String) -> CmdResult<String> {
    let src = PathBuf::from(&path);
    let (md_path, src_dir) = if src.is_dir() {
        (src.join("SKILL.md"), Some(src.clone()))
    } else {
        (src.clone(), src.parent().map(|p| p.to_path_buf()))
    };
    let text = std::fs::read_to_string(&md_path).map_err(|e| e.to_string())?;
    let (name, _desc, _body) = crate::skills::parse_parts(&text);
    let base = name.unwrap_or_else(|| {
        md_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "imported".to_string())
    });
    let user_dir = state.skills.lock().unwrap().user_dir.clone();
    let id = unique_id(&user_dir, &slug(&base));
    let dir = user_dir.join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("SKILL.md"), &text).map_err(|e| e.to_string())?;
    if let Some(sd) = src_dir {
        if let Ok(rd) = std::fs::read_dir(&sd) {
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                let n = e.file_name().to_string_lossy().into_owned();
                if n == "SKILL.md" || n == "SKILL.en.md" {
                    continue;
                }
                let _ = std::fs::copy(&p, dir.join(&n));
            }
        }
    }
    *state.skills.lock().unwrap() = crate::skills::SkillStore::new(&state.data_dir);
    Ok(id)
}

/// 写入/覆盖自定义技能的资源文件。
#[tauri::command]
pub fn skill_write_resource(
    state: State<'_, AppState>,
    id: String,
    filename: String,
    content: String,
) -> CmdResult<()> {
    let is_user = state
        .skills
        .lock()
        .unwrap()
        .find(&id)
        .map(|s| matches!(s.source, SkillSource::User))
        .unwrap_or(false);
    if !is_user {
        return Err(AppError::msg("只能编辑自定义技能的资源").into());
    }
    let user_dir = state.skills.lock().unwrap().user_dir.clone();
    let dir = user_dir.join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe = filename.replace("..", "").replace(['/', '\\'], "_");
    std::fs::write(dir.join(safe), content).map_err(|e| e.to_string())?;
    *state.skills.lock().unwrap() = crate::skills::SkillStore::new(&state.data_dir);
    Ok(())
}

/// 删除自定义技能的资源文件。
#[tauri::command]
pub fn skill_delete_resource(state: State<'_, AppState>, id: String, filename: String) -> CmdResult<()> {
    let user_dir = state.skills.lock().unwrap().user_dir.clone();
    let safe = filename.replace("..", "").replace(['/', '\\'], "_");
    let path = user_dir.join(&id).join(safe);
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    *state.skills.lock().unwrap() = crate::skills::SkillStore::new(&state.data_dir);
    Ok(())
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

/// 从会话生成技能草稿（供编辑器预填）。
#[tauri::command]
pub async fn skill_generate(
    state: State<'_, AppState>,
    conversation_id: String,
    model_config_id: String,
    focus: String,
) -> CmdResult<SkillDraft> {
    let conv = state
        .db
        .conversation_by_id(&conversation_id)?
        .ok_or_else(|| AppError::msg("会话不存在"))?;
    let (endpoint, api_key, model_id) = {
        let store = state.providers.lock().unwrap();
        let model = store.model(&model_config_id).ok_or_else(|| AppError::msg("模型不存在"))?;
        let provider = store.provider(&model.provider_id).ok_or_else(|| AppError::msg("服务商不存在"))?;
        let key = store
            .get_key(provider)
            .ok_or_else(|| AppError::msg("该模型的服务商未配置 API Key"))?;
        (crate::providers::store::chat_endpoint(provider), key, model.model_id.clone())
    };
    let transcript = build_transcript(&conv.messages);
    if transcript.is_empty() {
        return Err(AppError::msg("该会话没有可用于生成的内容").into());
    }
    let system = "你是「技能」配置器。请从给定对话中提炼一个可复用的技能，输出一个 SKILL.md 文档：\n\
        - 首行 `---`，其中 `name:` 简短中文名称，`description:` 一句话说明「何时使用」；再一行 `---`\n\
        - 之后是指令正文（Markdown）：说明该技能在何时使用、具体步骤与注意事项\n\
        只输出这份 SKILL.md 本身，不要任何额外说明或代码围栏。";
    let user = if focus.trim().is_empty() {
        format!("对话内容如下：\n\n{transcript}")
    } else {
        format!("侧重点：{}\n\n对话内容如下：\n\n{}", focus.trim(), transcript)
    };
    let messages = vec![
        Message::new(MessageRole::System, system),
        Message::new(MessageRole::User, user),
    ];
    let output = crate::llm::sse::complete(&endpoint, &api_key, &model_id, &messages, Some(0.3), Some(1600), None).await?;
    let (name, description, body) = crate::skills::parse_parts(&output);
    Ok(SkillDraft {
        name: name.unwrap_or_else(|| "新技能".to_string()),
        description: description.unwrap_or_default(),
        instructions: body,
    })
}
