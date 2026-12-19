//! RAG 模型。移植自 RAGRoot / RAGFileMeta / RAGChunk。

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum RagRootKind {
    File,
    Folder,
    Obsidian,
    Note,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RagRoot {
    pub id: String,
    pub path: String,
    pub kind: RagRootKind,
    pub added_at: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RagFileMeta {
    pub source: String,
    #[serde(rename = "rootID")]
    pub root_id: String,
    pub relative_path: String,
    pub hash: String,
    pub chunk_count: i64,
}

#[derive(Debug, Clone)]
pub struct RagChunk {
    pub id: String,
    pub source: String,
    pub text: String,
    pub vector: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RagHit {
    pub path: String,
    pub name: String,
    pub score: f32,
    pub images: Vec<String>,
    pub is_note: bool,
}

pub struct RetrieveResult {
    pub context: Option<String>,
    pub hits: Vec<RagHit>,
}
