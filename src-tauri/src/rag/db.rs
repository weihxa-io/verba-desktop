//! rag.sqlite 持久层。移植自 RAGSQLite.swift。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppResult;
use crate::rag::models::{RagChunk, RagFileMeta, RagRoot, RagRootKind};

pub struct RagDb {
    conn: Mutex<Connection>,
}

impl RagDb {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS roots(id TEXT PRIMARY KEY, path TEXT, kind TEXT, addedAt REAL);
            CREATE TABLE IF NOT EXISTS files(source TEXT PRIMARY KEY, rootID TEXT, relativePath TEXT, hash TEXT, chunkCount INTEGER);
            CREATE TABLE IF NOT EXISTS chunks(id TEXT PRIMARY KEY, source TEXT, ord INTEGER, text TEXT, dim INTEGER, vector BLOB);
            CREATE INDEX IF NOT EXISTS idx_chunks_source ON chunks(source);
            CREATE TABLE IF NOT EXISTS file_images(source TEXT, ord INTEGER, ref TEXT);
            CREATE INDEX IF NOT EXISTS idx_file_images_source ON file_images(source);
            CREATE TABLE IF NOT EXISTS notes(source TEXT PRIMARY KEY, title TEXT, content TEXT, created_at REAL);
            "#,
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn has_data(&self) -> bool {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM chunks;", [], |r| r.get::<_, i64>(0))
            .map(|n| n > 0)
            .unwrap_or(false)
    }

    pub fn load(&self) -> AppResult<(Vec<RagRoot>, Vec<RagFileMeta>, Vec<RagChunk>)> {
        let conn = self.conn.lock().unwrap();
        let mut roots = Vec::new();
        {
            let mut stmt = conn.prepare("SELECT id, path, kind, addedAt FROM roots;")?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                ))
            })?;
            for r in rows {
                let (id, path, kind, added_at) = r?;
                let kind = match kind.as_str() {
                    "file" => RagRootKind::File,
                    "folder" => RagRootKind::Folder,
                    "obsidian" => RagRootKind::Obsidian,
                    "note" => RagRootKind::Note,
                    _ => continue,
                };
                roots.push(RagRoot {
                    id,
                    path,
                    kind,
                    added_at,
                });
            }
        }
        let mut files = Vec::new();
        {
            let mut stmt =
                conn.prepare("SELECT source, rootID, relativePath, hash, chunkCount FROM files;")?;
            let rows = stmt.query_map([], |row| {
                Ok(RagFileMeta {
                    source: row.get(0)?,
                    root_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    hash: row.get(3)?,
                    chunk_count: row.get::<_, i64>(4)?,
                })
            })?;
            for r in rows {
                files.push(r?);
            }
        }
        let mut chunks = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT id, source, text, dim, vector FROM chunks ORDER BY source, ord;",
            )?;
            let rows = stmt.query_map([], |row| {
                let id: String = row.get(0)?;
                let source: String = row.get(1)?;
                let text: String = row.get(2)?;
                let dim: i64 = row.get(3)?;
                let blob: Option<Vec<u8>> = row.get(4)?;
                Ok((id, source, text, dim, blob))
            })?;
            for r in rows {
                let (id, source, text, dim, blob) = r?;
                let vector = blob_to_floats(blob, dim as usize);
                chunks.push(RagChunk {
                    id,
                    source,
                    text,
                    vector,
                });
            }
        }
        Ok((roots, files, chunks))
    }

    pub fn upsert_root(&self, root: &RagRoot) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO roots(id, path, kind, addedAt) VALUES(?1,?2,?3,?4);",
            params![root.id, root.path, kind_str(root.kind), root.added_at],
        )?;
        Ok(())
    }

    pub fn delete_root(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM chunks WHERE source IN (SELECT source FROM files WHERE rootID=?1);",
            params![id],
        )?;
        conn.execute("DELETE FROM files WHERE rootID=?1;", params![id])?;
        conn.execute("DELETE FROM roots WHERE id=?1;", params![id])?;
        Ok(())
    }

    pub fn update_file_meta(&self, meta: &RagFileMeta) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO files(source, rootID, relativePath, hash, chunkCount) VALUES(?1,?2,?3,?4,?5);",
            params![meta.source, meta.root_id, meta.relative_path, meta.hash, meta.chunk_count],
        )?;
        Ok(())
    }

    pub fn replace_file(&self, meta: &RagFileMeta, chunks: &[(String, Vec<f32>)]) -> AppResult<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM chunks WHERE source=?1;", params![meta.source])?;
        tx.execute(
            "INSERT OR REPLACE INTO files(source, rootID, relativePath, hash, chunkCount) VALUES(?1,?2,?3,?4,?5);",
            params![meta.source, meta.root_id, meta.relative_path, meta.hash, chunks.len() as i64],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO chunks(id, source, ord, text, dim, vector) VALUES(?1,?2,?3,?4,?5,?6);",
            )?;
            for (i, (text, vector)) in chunks.iter().enumerate() {
                stmt.execute(params![
                    uuid::Uuid::new_v4().to_string(),
                    meta.source,
                    i as i64,
                    text,
                    vector.len() as i64,
                    floats_to_blob(vector),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_file(&self, source: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM chunks WHERE source=?1;", params![source])?;
        conn.execute("DELETE FROM files WHERE source=?1;", params![source])?;
        Ok(())
    }

    pub fn clear_all(&self) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "DELETE FROM chunks; DELETE FROM files; DELETE FROM roots; DELETE FROM file_images; DELETE FROM notes;",
        )?;
        Ok(())
    }

    pub fn load_images(&self) -> HashMap<String, Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut result: HashMap<String, Vec<String>> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT source, ref FROM file_images ORDER BY source, ord;")
        {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            }) {
                for r in rows.flatten() {
                    result.entry(r.0).or_default().push(r.1);
                }
            }
        }
        result
    }

    pub fn replace_images(&self, source: &str, refs: &[String]) -> AppResult<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM file_images WHERE source=?1;", params![source])?;
        {
            let mut stmt =
                tx.prepare("INSERT INTO file_images(source, ord, ref) VALUES(?1,?2,?3);")?;
            for (i, r) in refs.iter().enumerate() {
                stmt.execute(params![source, i as i64, r])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_images(&self, source: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM file_images WHERE source=?1;", params![source])?;
        Ok(())
    }

    pub fn load_notes(&self) -> HashMap<String, (String, String)> {
        let conn = self.conn.lock().unwrap();
        let mut result = HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT source, title, content FROM notes;") {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            }) {
                for r in rows.flatten() {
                    result.insert(r.0, (r.1, r.2));
                }
            }
        }
        result
    }

    pub fn upsert_note(&self, source: &str, title: &str, content: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO notes(source, title, content, created_at) VALUES(?1,?2,?3,?4);",
            params![source, title, content, crate::util::time::now_epoch()],
        )?;
        Ok(())
    }

    pub fn delete_note(&self, source: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM notes WHERE source=?1;", params![source])?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn get_optional(&self, sql: &str) -> AppResult<Option<i64>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(sql, [], |r| r.get(0)).optional()?)
    }
}

fn kind_str(k: RagRootKind) -> &'static str {
    match k {
        RagRootKind::File => "file",
        RagRootKind::Folder => "folder",
        RagRootKind::Obsidian => "obsidian",
        RagRootKind::Note => "note",
    }
}

fn floats_to_blob(v: &[f32]) -> Option<Vec<u8>> {
    if v.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(v.len() * 4);
    for f in v {
        out.extend_from_slice(&f.to_le_bytes());
    }
    Some(out)
}

fn blob_to_floats(blob: Option<Vec<u8>>, dim: usize) -> Vec<f32> {
    let Some(b) = blob else { return Vec::new() };
    if b.len() < dim * 4 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(dim);
    for i in 0..dim {
        let mut bytes = [0u8; 4];
        bytes.copy_from_slice(&b[i * 4..i * 4 + 4]);
        out.push(f32::from_le_bytes(bytes));
    }
    out
}
