//! 本地 RAG：导入 → 分块 → 嵌入 → 检索。移植自 RAGStore.swift（文本版，OCR 后续接入）。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::Emitter;

use crate::error::AppResult;
use crate::i18n::t;
use crate::rag::chunk;
use crate::rag::db::RagDb;
use crate::rag::embedding::{self, EmbeddingCtx};
use crate::rag::models::{RagChunk, RagFileMeta, RagHit, RagRoot, RagRootKind, RetrieveResult};

pub struct RagStore {
    db: Arc<RagDb>,
    pub roots: Vec<RagRoot>,
    pub files: Vec<RagFileMeta>,
    chunks: Vec<RagChunk>,
    images: HashMap<String, Vec<String>>,
    notes: HashMap<String, (String, String)>,
    flat: Vec<f32>,
    flat_refs: Vec<usize>,
    flat_dim: usize,
    flat_dirty: bool,
    pub status: Option<String>,
    pub indexing: bool,
    pub ocr_images: bool,
    /// 进度事件发送目标（导入/刷新/自动扫描时上报 rag://progress、rag://done）
    emitter: Option<tauri::AppHandle>,
}

const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

impl RagStore {
    pub fn new(db: Arc<RagDb>) -> AppResult<Self> {
        let (roots, files, chunks) = if db.has_data() {
            db.load()?
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        let images = db.load_images();
        let notes = db.load_notes();
        Ok(Self {
            db,
            roots,
            files,
            chunks,
            images,
            notes,
            flat: Vec::new(),
            flat_refs: Vec::new(),
            flat_dim: 0,
            flat_dirty: true,
            status: None,
            indexing: false,
            ocr_images: false,
            emitter: None,
        })
    }

    pub fn set_emitter(&mut self, handle: tauri::AppHandle) {
        self.emitter = Some(handle);
    }

    /// 上报逐文件进度（best-effort）。
    fn report(&self, phase: &str, current: usize, total: usize, name: &str) {
        if let Some(h) = &self.emitter {
            let _ = h.emit(
                "rag://progress",
                serde_json::json!({
                    "phase": phase,
                    "current": current,
                    "total": total,
                    "name": name,
                }),
            );
        }
    }

    /// 上报一次操作结束。
    fn report_done(&self, status: &str, changed: usize) {
        if let Some(h) = &self.emitter {
            let _ = h.emit(
                "rag://done",
                serde_json::json!({ "status": status, "changed": changed }),
            );
        }
    }

    pub fn total_chunks(&self) -> usize {
        self.chunks.len()
    }

    pub fn files_in_root(&self, root_id: &str) -> Vec<RagFileMeta> {
        self.files
            .iter()
            .filter(|f| f.root_id == root_id)
            .cloned()
            .collect()
    }

    pub fn images_for(&self, source: &str) -> Vec<String> {
        self.images.get(source).cloned().unwrap_or_default()
    }

    pub fn display_name(&self, source: &str) -> String {
        if let Some(stripped) = source.strip_prefix("note://") {
            let _ = stripped;
            return self
                .notes
                .get(source)
                .map(|n| n.0.clone())
                .unwrap_or_else(|| t("笔记", "Note").to_string());
        }
        Path::new(source)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| source.to_string())
    }

    pub fn note_content(&self, source: &str) -> Option<String> {
        self.notes.get(source).map(|n| n.1.clone())
    }

    // ---------- 导入 ----------

    pub async fn add_files(&mut self, paths: &[String], ctx: &EmbeddingCtx) {
        if self.indexing {
            return;
        }
        self.indexing = true;
        let total = paths.len();
        let mut added = 0usize;
        for (i, path) in paths.iter().enumerate() {
            self.report("embedding", i + 1, total, path);
            let p = PathBuf::from(path);
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone());
            if self.add_one_file(path, ctx).await {
                added += 1;
            }
            let _ = name;
        }
        self.cleanup_orphan_file_roots();
        self.indexing = false;
        let status = format!(
            "{} {} {}，{} {} {}",
            t("已导入", "Imported"),
            added,
            t("个文件", "files"),
            t("共", "total"),
            self.total_chunks(),
            t("段", "chunks")
        );
        self.status = Some(status.clone());
        self.report_done(&status, added);
    }

    /// 导入单个文件（创建 File 类型 root 并索引）；返回是否有内容写入。
    async fn add_one_file(&mut self, path: &str, ctx: &EmbeddingCtx) -> bool {
        let p = PathBuf::from(path);
        if let Some(existing) = self
            .roots
            .iter()
            .find(|r| r.kind == RagRootKind::File && r.path == path)
            .map(|r| r.id.clone())
        {
            self.remove_root(&existing);
        }
        let root = RagRoot {
            id: uuid::Uuid::new_v4().to_string(),
            path: path.to_string(),
            kind: RagRootKind::File,
            added_at: crate::util::time::now_epoch(),
        };
        self.roots.push(root.clone());
        let _ = self.db.upsert_root(&root);
        let index = image_index(p.parent().unwrap_or(&p), false);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.index_file(&p, &root, &name, &index, ctx).await
    }

    pub async fn add_folder(&mut self, path: &str, kind: RagRootKind, ctx: &EmbeddingCtx) {
        if self.indexing {
            return;
        }
        if let Some(existing) = self.roots.iter().find(|r| r.path == path).map(|r| r.id.clone()) {
            self.remove_root(&existing);
        }
        let root = RagRoot {
            id: uuid::Uuid::new_v4().to_string(),
            path: path.to_string(),
            kind,
            added_at: crate::util::time::now_epoch(),
        };
        self.roots.push(root.clone());
        let _ = self.db.upsert_root(&root);
        self.indexing = true;
        let entries = enumerate(path, kind);
        let index = image_index(Path::new(path), true);
        let total = entries.len();
        let mut added = 0usize;
        for (i, (file, rel)) in entries.iter().enumerate() {
            self.report("embedding", i + 1, total, rel);
            if self.index_file(file, &root, rel, &index, ctx).await {
                added += 1;
            }
        }
        self.indexing = false;
        let status = format!(
            "{} {} {}，{} {} {}",
            t("已导入", "Imported"),
            added,
            t("个文件", "files"),
            t("共", "total"),
            self.total_chunks(),
            t("段", "chunks")
        );
        self.status = Some(status.clone());
        self.report_done(&status, added);
    }

    pub async fn refresh(&mut self, root_id: &str, ctx: &EmbeddingCtx) {
        if self.indexing {
            return;
        }
        let Some(root) = self.roots.iter().find(|r| r.id == root_id).cloned() else {
            return;
        };
        self.indexing = true;
        let changed = self.refresh_root(&root, ctx).await;
        self.indexing = false;
        let status = t("刷新完成。", "Refreshed.").to_string();
        self.status = Some(status.clone());
        self.report_done(&status, changed);
    }

    pub async fn refresh_all(&mut self, ctx: &EmbeddingCtx) {
        if self.indexing {
            return;
        }
        self.indexing = true;
        let roots = self.roots.clone();
        let mut changed = 0usize;
        for root in roots {
            changed += self.refresh_root(&root, ctx).await;
        }
        self.indexing = false;
        let status = t("已刷新全部来源。", "Refreshed all sources.").to_string();
        self.status = Some(status.clone());
        self.report_done(&status, changed);
    }

    async fn refresh_root(&mut self, root: &RagRoot, ctx: &EmbeddingCtx) -> usize {
        if root.kind == RagRootKind::Note {
            return 0;
        }
        let root_path = PathBuf::from(&root.path);
        if root.kind == RagRootKind::File {
            let rel = self
                .files
                .iter()
                .find(|f| f.root_id == root.id)
                .map(|f| f.relative_path.clone())
                .unwrap_or_else(|| {
                    root_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                });
            let index = image_index(root_path.parent().unwrap_or(&root_path), false);
            self.report("scanning", 1, 1, &rel);
            return if self.index_file(&root_path, root, &rel, &index, ctx).await {
                1
            } else {
                0
            };
        }
        let entries = enumerate(&root.path, root.kind);
        let index = image_index(&root_path, true);
        let current: HashSet<String> = entries
            .iter()
            .map(|(p, _)| p.to_string_lossy().into_owned())
            .collect();
        let stale: Vec<String> = self
            .files
            .iter()
            .filter(|f| f.root_id == root.id && !current.contains(&f.source))
            .map(|f| f.source.clone())
            .collect();
        let mut changed = 0usize;
        for source in stale {
            self.remove_file_chunks(&source);
            let _ = self.db.delete_file(&source);
            self.images.remove(&source);
            let _ = self.db.delete_images(&source);
            changed += 1;
        }
        let total = entries.len();
        for (i, (file, rel)) in entries.iter().enumerate() {
            self.report("embedding", i + 1, total, rel);
            if self.index_file(file, root, rel, &index, ctx).await {
                changed += 1;
            }
        }
        changed
    }

    /// 启动时自动扫描（后台执行；仅在总开关开、配好向量模型、且有磁盘来源时）。
    pub async fn auto_scan_if_needed(&mut self, ctx: Option<&EmbeddingCtx>) {
        if self.indexing {
            return;
        }
        let Some(ctx) = ctx else {
            return;
        };
        let has_disk_root = self.roots.iter().any(|r| {
            matches!(
                r.kind,
                RagRootKind::Folder | RagRootKind::Obsidian | RagRootKind::File
            )
        });
        if !has_disk_root {
            return;
        }
        self.indexing = true;
        self.status = None;
        let roots = self.roots.clone();
        let mut changed = 0usize;
        for root in roots {
            changed += self.refresh_root(&root, ctx).await;
        }
        self.indexing = false;
        let status = t("自动扫描完成。", "Auto scan complete.").to_string();
        self.status = Some(status.clone());
        self.report_done(&status, changed);
        if changed > 0 {
            if let Some(h) = &self.emitter {
                let _ = h.emit(
                    "notice://show",
                    serde_json::json!({
                        "message": format!(
                            "{}：{} {}",
                            t("知识库自动扫描完成", "Knowledge base auto-scan complete"),
                            changed,
                            t("更新文件", "files updated")
                        )
                    }),
                );
            }
        }
    }

    async fn index_file(
        &mut self,
        url: &Path,
        root: &RagRoot,
        relative_path: &str,
        image_index: &HashMap<String, String>,
        ctx: &EmbeddingCtx,
    ) -> bool {
        let source = url.to_string_lossy().into_owned();
        let is_markdown = url.extension().map(|e| e.eq_ignore_ascii_case("md")).unwrap_or(false);
        let Some(text) = load_text(url) else {
            return false;
        };
        let hash = chunk::hash(&format!("{}|pipeline:{}", text, chunk::PIPELINE_VERSION));

        if let Some(existing) = self.files.iter_mut().find(|f| f.source == source) {
            if existing.hash == hash {
                existing.root_id = root.id.clone();
                existing.relative_path = relative_path.to_string();
                let meta = existing.clone();
                let _ = self.db.update_file_meta(&meta);
                return false;
            }
        }

        let refs = if is_markdown {
            image_refs(&text, url, image_index)
        } else {
            Vec::new()
        };
        let mut embed_inputs = if is_markdown {
            chunk::chunk_markdown_default(&text)
        } else {
            chunk::chunk_default(&text)
        };
        // 本地图片 OCR → 作为额外文本块（同源）
        if is_markdown && self.ocr_images {
            for r in &refs {
                if !is_local_image(r) {
                    continue;
                }
                let ocr = crate::platform::ocr::recognize(r).await;
                if !ocr.trim().is_empty() {
                    let name = Path::new(r)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    embed_inputs.push(format!("[图片文字 {name}] {ocr}"));
                }
            }
        }
        if embed_inputs.is_empty() {
            return false;
        }

        match embedding::embed(&embed_inputs, ctx).await {
            Ok(vectors) => {
                self.remove_file_chunks(&source);
                self.files.retain(|f| f.source != source);
                let mut stored = Vec::new();
                for (i, piece) in embed_inputs.iter().enumerate() {
                    let vector = vectors.get(i).cloned().unwrap_or_default();
                    self.chunks.push(RagChunk {
                        id: uuid::Uuid::new_v4().to_string(),
                        source: source.clone(),
                        text: piece.clone(),
                        vector: vector.clone(),
                    });
                    stored.push((piece.clone(), vector));
                }
                let meta = RagFileMeta {
                    source: source.clone(),
                    root_id: root.id.clone(),
                    relative_path: relative_path.to_string(),
                    hash,
                    chunk_count: embed_inputs.len() as i64,
                };
                self.files.push(meta.clone());
                self.flat_dirty = true;
                let _ = self.db.replace_file(&meta, &stored);
                self.images.insert(source.clone(), refs.clone());
                let _ = self.db.replace_images(&source, &refs);
                true
            }
            Err(e) => {
                self.status = Some(format!("{}：{}", t("导入失败", "Import failed"), e));
                false
            }
        }
    }

    // ---------- 删除 ----------

    pub fn remove_root(&mut self, id: &str) {
        let sources: Vec<String> = self
            .files
            .iter()
            .filter(|f| f.root_id == id)
            .map(|f| f.source.clone())
            .collect();
        for source in sources {
            self.remove_file_chunks(&source);
            self.images.remove(&source);
            self.notes.remove(&source);
            let _ = self.db.delete_images(&source);
            let _ = self.db.delete_note(&source);
        }
        self.files.retain(|f| f.root_id != id);
        self.roots.retain(|r| r.id != id);
        let _ = self.db.delete_root(id);
    }

    pub fn remove_file(&mut self, source: &str) {
        let root_id = self.files.iter().find(|f| f.source == source).map(|f| f.root_id.clone());
        self.remove_file_chunks(source);
        self.files.retain(|f| f.source != source);
        self.images.remove(source);
        self.notes.remove(source);
        let _ = self.db.delete_file(source);
        let _ = self.db.delete_images(source);
        let _ = self.db.delete_note(source);
        if let Some(rid) = root_id {
            if self
                .roots
                .iter()
                .find(|r| r.id == rid)
                .map(|r| r.kind == RagRootKind::File)
                .unwrap_or(false)
            {
                self.remove_root(&rid);
            }
        }
    }

    pub fn clear(&mut self) {
        self.roots.clear();
        self.files.clear();
        self.chunks.clear();
        self.images.clear();
        self.notes.clear();
        self.flat_dirty = true;
        let _ = self.db.clear_all();
        self.status = Some(t("已清空知识库。", "Knowledge base cleared.").to_string());
    }

    fn remove_file_chunks(&mut self, source: &str) {
        self.chunks.retain(|c| c.source != source);
        self.flat_dirty = true;
    }

    // ---------- 检索 ----------

    pub async fn retrieve(
        &mut self,
        query: &str,
        ctx: &EmbeddingCtx,
        top_k: usize,
        threshold: f32,
    ) -> RetrieveResult {
        let trimmed = query.trim();
        if trimmed.is_empty() || self.chunks.is_empty() {
            return RetrieveResult {
                context: None,
                hits: Vec::new(),
            };
        }
        let vector = match embedding::embed(&[trimmed.to_string()], ctx).await {
            Ok(v) => v.into_iter().next().unwrap_or_default(),
            Err(_) => {
                return RetrieveResult {
                    context: None,
                    hits: Vec::new(),
                }
            }
        };
        if vector.is_empty() {
            return RetrieveResult {
                context: None,
                hits: Vec::new(),
            };
        }
        let hits = self.search(&vector, top_k, threshold);
        if hits.is_empty() {
            return RetrieveResult {
                context: None,
                hits: Vec::new(),
            };
        }

        let mut lines = vec![
            t(
                "参考资料（来自本地知识库，按相关度）：",
                "Reference material (from the local knowledge base, by relevance):",
            )
            .to_string(),
            t(
                "（如需完整内容，可用 read_file 读取下面带路径的文件；否则依据以下片段作答。）",
                "(If you need the full content, use read_file on the paths shown; otherwise answer from the excerpts below.)",
            )
            .to_string(),
        ];
        for (i, (chunk_text, source, _)) in hits.iter().enumerate() {
            if source.starts_with("note://") {
                lines.push(format!("[{}] {}\n{}", i + 1, self.display_name(source), chunk_text));
            } else {
                lines.push(format!(
                    "[{}] {} — {}\n{}",
                    i + 1,
                    self.display_name(source),
                    source,
                    chunk_text
                ));
            }
        }

        let mut best: HashMap<String, f32> = HashMap::new();
        for (_, source, score) in &hits {
            let e = best.entry(source.clone()).or_insert(0.0);
            *e = e.max(*score);
        }
        let mut file_hits: Vec<RagHit> = best
            .into_iter()
            .map(|(source, score)| {
                let is_note = source.starts_with("note://");
                let name = if is_note {
                    self.display_name(&source)
                } else {
                    Path::new(&source)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                };
                RagHit {
                    path: source.clone(),
                    name,
                    score,
                    images: self.images.get(&source).cloned().unwrap_or_default(),
                    is_note,
                }
            })
            .collect();
        file_hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());

        RetrieveResult {
            context: Some(lines.join("\n\n")),
            hits: file_hits,
        }
    }

    pub async fn context(&mut self, query: &str, ctx: &EmbeddingCtx) -> Option<String> {
        self.retrieve(query, ctx, 4, 0.0).await.context
    }

    fn rebuild(&mut self) {
        if !self.flat_dirty {
            return;
        }
        let mut flat = Vec::new();
        let mut refs = Vec::new();
        let mut dim = 0;
        for (i, c) in self.chunks.iter().enumerate() {
            if c.vector.is_empty() {
                continue;
            }
            if dim == 0 {
                dim = c.vector.len();
            }
            if c.vector.len() != dim {
                continue;
            }
            refs.push(i);
            flat.extend(normalize(&c.vector));
        }
        self.flat = flat;
        self.flat_refs = refs;
        self.flat_dim = dim;
        self.flat_dirty = false;
    }

    fn search(&mut self, query_vector: &[f32], top_k: usize, threshold: f32) -> Vec<(String, String, f32)> {
        self.rebuild();
        let dim = self.flat_dim;
        if dim == 0 || query_vector.len() != dim {
            return Vec::new();
        }
        let q = normalize(query_vector);
        let mut scored: Vec<(usize, f32)> = Vec::new();
        for (i, &ci) in self.flat_refs.iter().enumerate() {
            let base = i * dim;
            let mut dot = 0.0f32;
            for d in 0..dim {
                dot += q[d] * self.flat[base + d];
            }
            if dot > threshold {
                scored.push((ci, dot));
            }
        }
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        scored.truncate(top_k);
        scored
            .into_iter()
            .map(|(i, score)| {
                let c = &self.chunks[i];
                (c.text.clone(), c.source.clone(), score)
            })
            .collect()
    }

    // ---------- 笔记 ----------

    pub async fn save_note(&mut self, title: &str, content: &str, ctx: &EmbeddingCtx) -> bool {
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return false;
        }
        let note_title = if title.trim().is_empty() {
            t("未命名笔记", "Untitled Note").to_string()
        } else {
            title.trim().to_string()
        };

        let root = if let Some(existing) = self.roots.iter().find(|r| r.kind == RagRootKind::Note) {
            existing.clone()
        } else {
            let r = RagRoot {
                id: uuid::Uuid::new_v4().to_string(),
                path: "note://notes".to_string(),
                kind: RagRootKind::Note,
                added_at: crate::util::time::now_epoch(),
            };
            self.roots.push(r.clone());
            let _ = self.db.upsert_root(&r);
            r
        };

        let source = self
            .notes
            .iter()
            .find(|(_, v)| v.0 == note_title)
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| format!("note://{}", uuid::Uuid::new_v4()));

        let pieces = chunk::chunk_markdown_default(trimmed);
        if pieces.is_empty() {
            return false;
        }
        match embedding::embed(&pieces, ctx).await {
            Ok(vectors) => {
                self.remove_file_chunks(&source);
                self.files.retain(|f| f.source != source);
                let mut stored = Vec::new();
                for (i, piece) in pieces.iter().enumerate() {
                    let vector = vectors.get(i).cloned().unwrap_or_default();
                    self.chunks.push(RagChunk {
                        id: uuid::Uuid::new_v4().to_string(),
                        source: source.clone(),
                        text: piece.clone(),
                        vector: vector.clone(),
                    });
                    stored.push((piece.clone(), vector));
                }
                let meta = RagFileMeta {
                    source: source.clone(),
                    root_id: root.id.clone(),
                    relative_path: note_title.clone(),
                    hash: chunk::hash(trimmed),
                    chunk_count: pieces.len() as i64,
                };
                self.files.push(meta.clone());
                self.notes.insert(source.clone(), (note_title.clone(), trimmed.to_string()));
                self.flat_dirty = true;
                let _ = self.db.replace_file(&meta, &stored);
                let _ = self.db.upsert_note(&source, &note_title, trimmed);
                true
            }
            Err(e) => {
                self.status = Some(format!("{}：{}", t("保存笔记失败", "Save note failed"), e));
                false
            }
        }
    }

    fn cleanup_orphan_file_roots(&mut self) {
        let ids: HashSet<String> = self.files.iter().map(|f| f.root_id.clone()).collect();
        let orphans: Vec<String> = self
            .roots
            .iter()
            .filter(|r| r.kind == RagRootKind::File && !ids.contains(&r.id))
            .map(|r| r.id.clone())
            .collect();
        for id in orphans {
            let _ = self.db.delete_root(&id);
        }
        self.roots
            .retain(|r| r.kind != RagRootKind::File || ids.contains(&r.id));
    }
}

fn normalize(v: &[f32]) -> Vec<f32> {
    let sum: f32 = v.iter().map(|x| x * x).sum();
    let norm = sum.sqrt();
    if norm <= 0.0 {
        return v.to_vec();
    }
    v.iter().map(|x| x / norm).collect()
}

const SUPPORTED_EXT: &[&str] = &[
    "txt", "text", "md", "markdown", "json", "json5", "csv", "tsv", "xml", "yaml", "yml", "toml",
    "ini", "conf", "log", "env", "swift", "kt", "java", "py", "rb", "go", "rs", "c", "h", "cpp",
    "hpp", "cc", "m", "mm", "js", "ts", "tsx", "jsx", "php", "sh", "bash", "zsh", "fish", "html",
    "htm", "css", "scss", "sass", "less", "sql", "graphql", "vue", "svelte",
];

pub fn is_supported(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    SUPPORTED_EXT.contains(&ext.as_str())
        || crate::platform::doc::is_document(&path.to_string_lossy())
}

fn load_text(path: &Path) -> Option<String> {
    // 文档（PDF/Word/Excel/PPT 等）走文本提取
    if crate::platform::doc::is_document(&path.to_string_lossy()) {
        return crate::platform::doc::extract_text(&path.to_string_lossy())
            .ok()
            .filter(|t| !t.trim().is_empty());
    }
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    let text = decode_text(&data);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// 文本解码：UTF-8 优先，失败回退 GB18030 / Latin-1（近似）。
fn decode_text(data: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(data) {
        return s.to_string();
    }
    // GB18030 近似：尝试逐字节 latin1（避免引入编码库）
    // 优先尝试 UTF-16（BOM）
    if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xFE {
        let u16s: Vec<u16> = data[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(data).into_owned()
}

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "heic", "bmp", "tiff", "tif"];

pub fn is_local_image(ref_: &str) -> bool {
    if ref_.starts_with("http://") || ref_.starts_with("https://") {
        return false;
    }
    Path::new(ref_)
        .extension()
        .map(|e| IMAGE_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
        .unwrap_or(false)
}

fn image_index(dir: &Path, recursive: bool) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                if recursive {
                    stack.push(path);
                }
                continue;
            }
            if path
                .extension()
                .map(|e| IMAGE_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
                .unwrap_or(false)
            {
                result.insert(name.to_lowercase(), path.to_string_lossy().into_owned());
            }
        }
    }
    result
}

fn image_refs(md: &str, md_url: &Path, index: &HashMap<String, String>) -> Vec<String> {
    let re_wiki = regex::Regex::new(r"!\[\[([^\]]+)\]\]").unwrap();
    let re_md = regex::Regex::new(r"!\[[^\]]*\]\(([^)]+)\)").unwrap();
    let re_html = regex::Regex::new(r#"<img[^>]*src="([^"]+)""#).unwrap();
    let mut refs = Vec::new();
    let mut seen = HashSet::new();
    let add = |r: String, refs: &mut Vec<String>, seen: &mut HashSet<String>| {
        if seen.insert(r.clone()) {
            refs.push(r);
        }
    };
    for re in [&re_wiki, &re_md, &re_html] {
        for cap in re.captures_iter(md) {
            let candidate = cap.get(1).map(|m| m.as_str()).unwrap_or("").trim();
            let candidate = candidate.split('|').next().unwrap_or("").trim();
            if candidate.is_empty() {
                continue;
            }
            if candidate.starts_with("http://") || candidate.starts_with("https://") {
                add(candidate.to_string(), &mut refs, &mut seen);
            } else if candidate.starts_with('/') {
                if Path::new(candidate).exists() {
                    add(candidate.to_string(), &mut refs, &mut seen);
                }
            } else {
                let fname = Path::new(candidate)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if let Some(hit) = index.get(&fname) {
                    add(hit.clone(), &mut refs, &mut seen);
                } else {
                    let resolved = md_url.parent().unwrap_or(Path::new(".")).join(candidate);
                    if resolved.exists() {
                        add(resolved.to_string_lossy().into_owned(), &mut refs, &mut seen);
                    }
                }
            }
        }
    }
    refs
}

fn enumerate(root_path: &str, kind: RagRootKind) -> Vec<(PathBuf, String)> {
    let root = Path::new(root_path);
    let mut result = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && path.is_dir() {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let ok = match kind {
                RagRootKind::Obsidian => ext == "md" || ext == "txt",
                RagRootKind::Folder => is_supported(&path),
                RagRootKind::File => true,
                RagRootKind::Note => false,
            };
            if !ok {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| name.clone());
            result.push((path, rel));
        }
    }
    result
}
