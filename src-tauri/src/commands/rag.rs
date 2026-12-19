use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::error::{AppError, CmdResult};
use crate::providers::store::embeddings_endpoint;
use crate::rag::embedding::EmbeddingCtx;
use crate::rag::models::{RagFileMeta, RagHit, RagRoot, RagRootKind};
use crate::state::AppState;
use crate::store::models::{Message, MessageRole};

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RagModelOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RagState {
    pub enabled: bool,
    pub embedding_model_id: Option<String>,
    pub ocr_images: bool,
    pub min_score: f64,
    pub indexing: bool,
    pub status: Option<String>,
    pub total_chunks: i64,
    pub embedding_models: Vec<RagModelOption>,
    pub roots: Vec<RagRoot>,
    pub files: Vec<RagFileMeta>,
}

/// 解析向量嵌入上下文（设置中的向量模型 + Key）。
pub fn resolve_embedding(state: &AppState) -> Option<EmbeddingCtx> {
    let model_id = state
        .settings
        .lock()
        .unwrap()
        .rag_embedding_model_id
        .clone()?;
    let store = state.providers.lock().unwrap();
    let model = store.model(&model_id)?;
    let provider = store.provider(&model.provider_id)?;
    let key = store.get_key(provider)?;
    if key.is_empty() {
        return None;
    }
    Some(EmbeddingCtx {
        base_url: embeddings_endpoint(provider),
        api_key: key,
        model: model.model_id.clone(),
    })
}

/// 启动自动扫描（后台任务调用）：仅在开启 RAG 时执行，扫描磁盘来源并上报进度。
pub async fn run_auto_scan(state: &AppState) {
    let enabled = state.settings.lock().unwrap().rag_enabled;
    if !enabled {
        return;
    }
    let ctx = resolve_embedding(state);
    let mut rag = state.rag.lock().await;
    rag.auto_scan_if_needed(ctx.as_ref()).await;
}

#[tauri::command]
pub async fn rag_state(state: State<'_, AppState>) -> CmdResult<RagState> {
    let settings = state.settings.lock().unwrap().clone();
    let embedding_models = {
        let store = state.providers.lock().unwrap();
        store
            .models
            .iter()
            .filter(|m| m.kind == crate::store::models::ModelKind::Embedding)
            .map(|m| RagModelOption {
                id: m.id.clone(),
                name: m.display_name.clone(),
            })
            .collect()
    };
    let rag = state.rag.lock().await;
    Ok(RagState {
        enabled: settings.rag_enabled,
        embedding_model_id: settings.rag_embedding_model_id,
        ocr_images: settings.rag_ocr_images,
        min_score: settings.rag_min_score,
        indexing: rag.indexing,
        status: rag.status.clone(),
        total_chunks: rag.total_chunks() as i64,
        embedding_models,
        roots: rag.roots.clone(),
        files: rag.files.clone(),
    })
}

#[tauri::command]
pub fn rag_set_enabled(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    let mut s = state.settings.lock().unwrap();
    s.rag_enabled = value;
    s.save(&db)?;
    Ok(())
}

#[tauri::command]
pub fn rag_set_embedding_model(state: State<'_, AppState>, id: Option<String>) -> CmdResult<()> {
    let db = state.db.clone();
    let mut s = state.settings.lock().unwrap();
    s.rag_embedding_model_id = id;
    s.save(&db)?;
    Ok(())
}

#[tauri::command]
pub async fn rag_set_ocr(state: State<'_, AppState>, value: bool) -> CmdResult<()> {
    let db = state.db.clone();
    {
        let mut s = state.settings.lock().unwrap();
        s.rag_ocr_images = value;
        s.save(&db)?;
    }
    state.rag.lock().await.ocr_images = value;
    Ok(())
}

#[tauri::command]
pub fn rag_set_min_score(state: State<'_, AppState>, value: f64) -> CmdResult<()> {
    let db = state.db.clone();
    let mut s = state.settings.lock().unwrap();
    s.rag_min_score = value.clamp(0.0, 1.0);
    s.save(&db)?;
    Ok(())
}

#[tauri::command]
pub async fn rag_import_files(state: State<'_, AppState>, paths: Vec<String>) -> CmdResult<()> {
    let ctx = resolve_embedding(&state).ok_or_else(|| AppError::msg("请先配置向量模型及 API Key"))?;
    let mut rag = state.rag.lock().await;
    rag.add_files(&paths, &ctx).await;
    Ok(())
}

#[tauri::command]
pub async fn rag_import_folder(
    state: State<'_, AppState>,
    path: String,
    kind: RagRootKind,
) -> CmdResult<()> {
    let ctx = resolve_embedding(&state).ok_or_else(|| AppError::msg("请先配置向量模型及 API Key"))?;
    state.rag.lock().await.add_folder(&path, kind, &ctx).await;
    Ok(())
}

#[tauri::command]
pub async fn rag_refresh(state: State<'_, AppState>, root_id: Option<String>) -> CmdResult<()> {
    let ctx = resolve_embedding(&state).ok_or_else(|| AppError::msg("请先配置向量模型及 API Key"))?;
    let mut rag = state.rag.lock().await;
    match root_id {
        Some(id) => rag.refresh(&id, &ctx).await,
        None => rag.refresh_all(&ctx).await,
    }
    Ok(())
}

#[tauri::command]
pub async fn rag_remove_root(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.rag.lock().await.remove_root(&id);
    Ok(())
}

#[tauri::command]
pub async fn rag_remove_file(state: State<'_, AppState>, source: String) -> CmdResult<()> {
    state.rag.lock().await.remove_file(&source);
    Ok(())
}

#[tauri::command]
pub async fn rag_clear(state: State<'_, AppState>) -> CmdResult<()> {
    state.rag.lock().await.clear();
    Ok(())
}

#[tauri::command]
pub async fn rag_search(
    state: State<'_, AppState>,
    query: String,
    top_k: u32,
) -> CmdResult<Vec<RagHit>> {
    let ctx = resolve_embedding(&state).ok_or_else(|| AppError::msg("请先配置向量模型及 API Key"))?;
    let mut rag = state.rag.lock().await;
    Ok(rag.retrieve(&query, &ctx, top_k.max(1) as usize, 0.0).await.hits)
}

#[tauri::command]
pub async fn rag_note_content(
    state: State<'_, AppState>,
    source: String,
) -> CmdResult<Option<String>> {
    Ok(state.rag.lock().await.note_content(&source))
}

#[tauri::command]
pub async fn rag_save_note_file(
    state: State<'_, AppState>,
    source: String,
    target: String,
) -> CmdResult<()> {
    let content = state.rag.lock().await.note_content(&source);
    match content {
        Some(c) => {
            std::fs::write(&target, c).map_err(|e| e.to_string())?;
            Ok(())
        }
        None => Err(AppError::msg("未找到该笔记").into()),
    }
}

#[tauri::command]
pub async fn rag_organize(
    state: State<'_, AppState>,
    conversation_id: String,
) -> CmdResult<String> {
    let conv = state
        .db
        .conversation_by_id(&conversation_id)?
        .ok_or_else(|| AppError::msg("会话不存在"))?;

    // 解析对话模型（摘要模型优先）
    let (endpoint, api_key, model_id, model_name, provider_id, provider_name) = {
        let store = state.providers.lock().unwrap();
        let settings = state.settings.lock().unwrap();
        let model = settings
            .summary_model_id
            .as_ref()
            .and_then(|id| store.model(id))
            .or_else(|| store.model(&conv.model_config_id))
            .ok_or_else(|| AppError::msg("未找到可用的对话模型"))?;
        let provider = store
            .provider(&model.provider_id)
            .ok_or_else(|| AppError::msg("服务商不存在"))?;
        let key = store.get_key(provider).ok_or_else(|| AppError::msg("未配置 API Key"))?;
        (
            crate::providers::store::chat_endpoint(provider),
            key,
            model.model_id.clone(),
            model.display_name.clone(),
            provider.id.clone(),
            provider.name.clone(),
        )
    };
    let _ = (provider_id, provider_name);

    let transcript: String = conv
        .messages
        .iter()
        .filter_map(|m| {
            let text = m.content.trim();
            if text.is_empty() {
                return None;
            }
            match m.role {
                MessageRole::User => Some(format!("用户：{text}")),
                MessageRole::Assistant => Some(format!("助手：{text}")),
                _ => None,
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let cap = (conv
        .messages
        .len()
        .max(1)
        .min(usize::MAX) as usize) as usize;
    let _ = cap;
    let capped = if transcript.chars().count() > 20000 {
        transcript.chars().rev().take(20000).collect::<String>().chars().rev().collect::<String>()
    } else {
        transcript
    };

    let system = "你是知识整理助手。请把用户提供的对话整理成一篇结构化的 Markdown 笔记：\n- 第一行用 `# 标题` 作为笔记标题\n- 之后用分节正文（如背景、关键步骤、结论、必要的代码或命令）\n- 只输出这篇笔记本身，不要任何额外说明或代码围栏";
    let user = format!("请整理以下对话：\n\n{capped}");
    let text = crate::llm::sse::complete(
        &endpoint,
        &api_key,
        &model_id,
        &[
            Message::new(MessageRole::System, system),
            Message::new(MessageRole::User, user),
        ],
        Some(0.3),
        None,
        None,
    )
    .await?;
    let _ = model_name;

    let (title, body) = parse_note(&text);
    let ctx = resolve_embedding(&state).ok_or_else(|| AppError::msg("请先配置向量模型及 API Key"))?;
    let mut rag = state.rag.lock().await;
    if rag.save_note(&title, &body, &ctx).await {
        Ok(title)
    } else {
        Err(AppError::msg("保存到知识库失败").into())
    }
}

fn parse_note(text: &str) -> (String, String) {
    let trimmed = text.trim();
    let mut lines = trimmed.lines();
    if let Some(first) = lines.next() {
        if let Some(rest) = first.strip_prefix('#') {
            let title = rest.trim().trim_start_matches('#').trim();
            let body = lines.collect::<Vec<_>>().join("\n").trim().to_string();
            let title = if title.is_empty() { "会话整理".to_string() } else { title.to_string() };
            return (title, body);
        }
        let title: String = first.chars().take(40).collect();
        return (title, trimmed.to_string());
    }
    ("会话整理".to_string(), String::new())
}
