//! 已下载字体目录管理（对齐 FontStore.swift）：`<data_dir>/fonts/`。

use std::path::{Path, PathBuf};

pub fn directory(data_dir: &Path) -> PathBuf {
    data_dir.join("fonts")
}

/// 查找已下载的同名（slug）字体文件（不限扩展名）。
pub fn existing(data_dir: &Path, slug: &str) -> Option<PathBuf> {
    let dir = directory(data_dir);
    let entries = std::fs::read_dir(&dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.file_stem().and_then(|s| s.to_str()) == Some(slug) {
            return Some(p);
        }
    }
    None
}

pub fn count(data_dir: &Path) -> usize {
    std::fs::read_dir(directory(data_dir))
        .map(|it| it.flatten().count())
        .unwrap_or(0)
}

pub fn clear(data_dir: &Path) {
    let _ = std::fs::remove_dir_all(directory(data_dir));
}
