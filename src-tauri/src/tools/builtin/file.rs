//! 文件类内置工具：list_dir / search_text / read_file / write_file / edit_file / delete_file / save_file / open

use std::path::{Path, PathBuf};

use regex::Regex;

use crate::i18n::t;
use crate::progress::Reporter;
use crate::tools::args;
use crate::tools::context::ToolContext;
use crate::workspace::diff;
use crate::workspace::path as wspath;

fn require_root(context: &ToolContext) -> Result<&Path, String> {
    context.require_root()
}

fn err_msg(e: crate::error::AppError) -> String {
    e.to_string()
}

// ---------- list_dir ----------

const MAX_ENTRIES: usize = 300;

pub async fn list_dir(arguments: &str, context: &ToolContext) -> String {
    let root = match require_root(context) {
        Ok(r) => r,
        Err(e) => return e,
    };
    let raw = args::string(arguments, "path").unwrap_or_else(|| ".".to_string());
    let dir = match wspath::resolve(&raw, root) {
        Ok(d) => d,
        Err(e) => return e.to_string(),
    };
    if !dir.exists() {
        return format!("{}：{}", t("目录不存在", "Directory not found"), raw);
    }
    if !dir.is_dir() {
        return format!("{}：{}", t("不是一个目录", "Not a directory"), raw);
    }

    let mut entries: Vec<(String, bool, u64)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            entries.push((name, is_dir, size));
        }
    }
    if entries.is_empty() {
        return format!(
            "{}：{}",
            t("目录为空", "Empty directory"),
            wspath::relative(&dir, root)
        );
    }
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));

    let mut lines = Vec::new();
    let (mut dir_count, mut file_count) = (0, 0);
    for (name, is_dir, size) in entries.iter().take(MAX_ENTRIES) {
        if *is_dir {
            dir_count += 1;
            lines.push(format!("📁 {name}/"));
        } else {
            file_count += 1;
            lines.push(format!("📄 {name}  ({})", format_bytes(*size)));
        }
    }
    if entries.len() > MAX_ENTRIES {
        lines.push(t("…（条目过多，已截断）", "…(too many entries, truncated)").to_string());
    }
    let rel = wspath::relative(&dir, root);
    format!(
        "{} {rel}（{dir_count} {}，{file_count} {}）：\n{}",
        t("目录", "Directory"),
        t("个子目录", "subdirs"),
        t("个文件", "files"),
        lines.join("\n")
    )
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    }
}

// ---------- search_text ----------

const SEARCH_MAX_RESULTS: usize = 200;
const SEARCH_MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

const SKIP_DIRS: &[&str] = &[
    ".git", ".svn", ".hg", "node_modules", "build", "Build", "DerivedData", ".build", "Pods",
    ".venv", "venv", "__pycache__", "dist", ".next", "target", ".idea",
];

pub async fn search_text(arguments: &str, context: &ToolContext, reporter: &Reporter) -> String {
    let Some(query) = args::string(arguments, "query") else {
        return t("搜索失败：query 为空", "Search failed: empty query").to_string();
    };
    let root = match require_root(context) {
        Ok(r) => r,
        Err(e) => return e,
    };
    let raw_path = args::string(arguments, "path").unwrap_or_else(|| ".".to_string());
    let start = match wspath::resolve(&raw_path, root) {
        Ok(p) => p,
        Err(e) => return e.to_string(),
    };
    if !start.is_dir() {
        return format!("{}：{}", t("目录不存在", "Directory not found"), raw_path);
    }

    let use_regex = args::bool(arguments, "regex");
    let case_sensitive = args::bool(arguments, "case_sensitive");
    let ext_filter: Option<Vec<String>> = args::string(arguments, "extensions").map(|raw| {
        raw.split(',')
            .map(|s| s.trim().trim_start_matches('.').to_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    });

    reporter.status(Some(t("正在搜索…", "Searching…").to_string()));

    let regex = if use_regex {
        let pattern = if case_sensitive {
            query.clone()
        } else {
            format!("(?i){query}")
        };
        Regex::new(&pattern).ok()
    } else {
        None
    };
    let needle = if case_sensitive {
        query.clone()
    } else {
        query.to_lowercase()
    };

    let mut hits: Vec<String> = Vec::new();
    let mut scanned = 0usize;
    let mut truncated = false;

    let mut stack = vec![start.clone()];
    'outer: while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && path.is_dir() {
                continue;
            }
            if path.is_dir() {
                if SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if let Some(exts) = &ext_filter {
                let ext = path
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !exts.contains(&ext) {
                    continue;
                }
            } else if !is_supported_text(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > SEARCH_MAX_FILE_BYTES {
                continue;
            }
            let Ok(data) = std::fs::read(&path) else {
                continue;
            };
            if data.is_empty() || data.iter().take(8192).any(|&b| b == 0) {
                continue;
            }
            let Ok(text) = String::from_utf8(data) else {
                continue;
            };
            scanned += 1;
            let rel = wspath::relative(&path, root);
            for (i, line) in text.split('\n').enumerate() {
                let matched = if let Some(re) = &regex {
                    re.is_match(line)
                } else if case_sensitive {
                    line.contains(&needle)
                } else {
                    line.to_lowercase().contains(&needle)
                };
                if matched {
                    let snippet = if line.chars().count() > 200 {
                        let s: String = line.chars().take(200).collect();
                        format!("{s}…")
                    } else {
                        line.to_string()
                    };
                    hits.push(format!("{}:{}: {}", rel, i + 1, snippet));
                    if hits.len() >= SEARCH_MAX_RESULTS {
                        truncated = true;
                        break 'outer;
                    }
                }
            }
        }
    }

    reporter.status(None);
    if hits.is_empty() {
        return format!(
            "{}「{}」（{} {}）。",
            t("在工作区中未找到匹配", "No matches for"),
            query,
            t("已扫描", "scanned"),
            scanned
        );
    }
    let header = format!(
        "{} {} {} {}{}：",
        t("在", "In"),
        wspath::relative(&start, root),
        t("中找到", "found"),
        hits.len(),
        if truncated {
            t(" 处匹配（结果过多，已截断）", " matches (truncated)")
        } else {
            t(" 处匹配", " matches")
        }
    );
    format!("{header}\n{}", hits.join("\n"))
}

fn is_supported_text(path: &Path) -> bool {
    const EXTS: &[&str] = &[
        "txt", "text", "md", "markdown", "json", "json5", "csv", "tsv", "xml", "yaml", "yml",
        "toml", "ini", "conf", "log", "env", "swift", "kt", "java", "py", "rb", "go", "rs", "c",
        "h", "cpp", "hpp", "cc", "m", "mm", "js", "ts", "tsx", "jsx", "php", "sh", "bash", "zsh",
        "fish", "html", "htm", "css", "scss", "sass", "less", "sql", "graphql", "vue", "svelte",
    ];
    path.extension()
        .map(|e| EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
        .unwrap_or(false)
}

// ---------- read_file ----------

const READ_MAX_BYTES: u64 = 20 * 1024 * 1024;
const READ_BUDGET: usize = 200_000;

pub async fn read_file(arguments: &str, context: &ToolContext, reporter: &Reporter) -> String {
    let Some(raw_path) = args::string(arguments, "path") else {
        return t("读取失败：路径为空", "Read failed: empty path").to_string();
    };
    let expanded = expand_tilde(&raw_path);
    let is_absolute = Path::new(&expanded).is_absolute();

    let url: PathBuf = if let Some(root) = &context.workspace_root {
        if is_absolute {
            wspath::normalize(Path::new(&expanded))
        } else {
            match wspath::resolve(&raw_path, root) {
                Ok(p) => p,
                Err(e) => return e.to_string(),
            }
        }
    } else {
        if !is_absolute {
            return t(
                "读取失败：未选择工作区时请提供绝对路径。",
                "Read failed: provide an absolute path when no workspace is selected.",
            )
            .to_string();
        }
        wspath::normalize(Path::new(&expanded))
    };

    if !url.exists() {
        return format!("{}（{}）", t("读取失败：文件不存在", "Read failed: file not found"), url.display());
    }

    reporter.status(Some(t("正在读取文件…", "Reading file…").to_string()));
    let result = match std::fs::metadata(&url) {
        Ok(meta) if meta.len() > READ_MAX_BYTES => {
            format!("{}", t("读取失败：文件过大（超过 20MB）", "Read failed: file too large (>20MB)"))
        }
        _ => match std::fs::read(&url) {
            Ok(data) => {
                let text = String::from_utf8_lossy(&data).into_owned();
                let total_lines = text.split('\n').count();
                let mut sliced = slice_lines(&text, args::int(arguments, "offset"), args::int(arguments, "limit"));
                if sliced.chars().count() > READ_BUDGET {
                    let s: String = sliced.chars().take(READ_BUDGET).collect();
                    sliced = format!(
                        "{s}\n\n{} {} {}",
                        t("…（文件较长，已截断；全文共", "…(truncated; total"),
                        total_lines,
                        t("行。可用 offset/limit 继续读取。）", "lines. Use offset/limit to continue.)")
                    );
                }
                let name = url.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                format!("{}《{}》{}：\n\n{}", t("文件", "File"), name, t("的内容", "content"), sliced)
            }
            Err(_) => format!("{}：{}", t("读取失败", "Read failed"), url.display()),
        },
    };
    reporter.status(None);
    result
}

fn slice_lines(text: &str, offset: Option<i64>, limit: Option<i64>) -> String {
    if offset.is_none() && limit.is_none() {
        return text.to_string();
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let start = (offset.unwrap_or(1) - 1).max(0) as usize;
    if start >= lines.len() {
        return t("（起始行超出文件范围）", "(start line out of range)").to_string();
    }
    let end = limit
        .map(|l| (start + l.max(0) as usize).min(lines.len()))
        .unwrap_or(lines.len());
    lines[start..end].join("\n")
}

// ---------- write_file ----------

enum WritePlan {
    Error(String),
    Ok(PathBuf, String, String, String), // path, rel, old, content
}

fn plan_write(arguments: &str, context: &ToolContext) -> WritePlan {
    let root = match require_root(context) {
        Ok(r) => r,
        Err(e) => return WritePlan::Error(e),
    };
    let Some(raw_path) = args::string(arguments, "path") else {
        return WritePlan::Error(t("写入失败：路径为空", "Write failed: empty path").to_string());
    };
    let Some(content) = args::string(arguments, "content") else {
        return WritePlan::Error(t("写入失败：content 为空", "Write failed: empty content").to_string());
    };
    let url = match wspath::resolve(&raw_path, root) {
        Ok(p) => p,
        Err(e) => return WritePlan::Error(e.to_string()),
    };
    if url.is_dir() {
        return WritePlan::Error(format!("{}：{}", t("这是一个目录而非文件", "This is a directory"), raw_path));
    }
    let old = std::fs::read_to_string(&url).unwrap_or_default();
    let rel = wspath::relative(&url, root);
    WritePlan::Ok(url, rel, old, content)
}

pub fn write_detail(arguments: &str, context: &ToolContext) -> Option<String> {
    match plan_write(arguments, context) {
        WritePlan::Ok(url, rel, old, content) => {
            if url.exists() {
                Some(format!(
                    "{}：{}\n\n{}",
                    t("覆盖文件", "Overwrite file"),
                    rel,
                    diff::unified(&old, &content)
                ))
            } else {
                let preview = if content.chars().count() > 800 {
                    let s: String = content.chars().take(800).collect();
                    format!("{s}…")
                } else {
                    content
                };
                Some(format!("{}：{}\n\n{}", t("新建文件", "New file"), rel, preview))
            }
        }
        _ => None,
    }
}

pub async fn write_file(arguments: &str, context: &ToolContext, reporter: &Reporter) -> String {
    if !context.allow_write {
        return t("文件写入未启用（可在「设置 → 工作区」开启）。", "File writing is disabled (enable in Settings → Workspace).").to_string();
    }
    match plan_write(arguments, context) {
        WritePlan::Error(e) => e,
        WritePlan::Ok(url, rel, old, content) => {
            reporter.status(Some(t("正在写入…", "Writing…").to_string()));
            if let Some(parent) = url.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(&url, &content) {
                Ok(_) => {
                    if old.is_empty() {
                        format!("{}《{}》。", t("已创建", "Created"), rel)
                    } else {
                        let (a, r) = diff::summary(&old, &content);
                        format!("{}《{}》（+{} / -{} {}）。", t("已写入", "Wrote"), rel, a, r, t("行", "lines"))
                    }
                }
                Err(e) => format!("{}：{}", t("写入失败", "Write failed"), e),
            }
        }
    }
}

// ---------- edit_file ----------

enum EditPlan {
    Error(String),
    Ok(PathBuf, String, String, String),
}

fn plan_edit(arguments: &str, context: &ToolContext) -> EditPlan {
    let root = match require_root(context) {
        Ok(r) => r,
        Err(e) => return EditPlan::Error(e),
    };
    let Some(raw_path) = args::string(arguments, "path") else {
        return EditPlan::Error(t("编辑失败：路径为空", "Edit failed: empty path").to_string());
    };
    let Some(old_string) = args::string(arguments, "old_string") else {
        return EditPlan::Error(t("编辑失败：old_string 为空。如需覆盖整个文件请用 write_file。", "Edit failed: empty old_string. Use write_file to overwrite the whole file.").to_string());
    };
    let new_string = args::string(arguments, "new_string").unwrap_or_default();
    let url = match wspath::resolve(&raw_path, root) {
        Ok(p) => p,
        Err(e) => return EditPlan::Error(e.to_string()),
    };
    if !url.exists() {
        return EditPlan::Error(format!("{}：{}", t("文件不存在，如需新建请用 write_file", "File not found; use write_file to create it"), raw_path));
    }
    let Ok(old_text) = std::fs::read_to_string(&url) else {
        return EditPlan::Error(format!("{}：{}", t("无法读取文件（可能不是 UTF-8 文本）", "Cannot read file (not UTF-8 text?)"), raw_path));
    };
    let occurrences = old_text.matches(&old_string).count();
    if occurrences == 0 {
        return EditPlan::Error(t("编辑失败：old_string 在文件中未找到，请检查内容是否与文件完全一致。", "Edit failed: old_string not found in file.").to_string());
    }
    let replace_all = args::bool(arguments, "replace_all");
    if occurrences > 1 && !replace_all {
        return EditPlan::Error(format!(
            "{} {} {}",
            t("编辑失败：old_string 匹配到", "Edit failed: old_string matched"),
            occurrences,
            t("处，请提供更多上下文，或设置 replace_all=true。", "places; provide more context or set replace_all=true.")
        ));
    }
    let new_text = if replace_all {
        old_text.replace(&old_string, &new_string)
    } else {
        old_text.replacen(&old_string, &new_string, 1)
    };
    let rel = wspath::relative(&url, root);
    EditPlan::Ok(url, rel, old_text, new_text)
}

pub fn edit_detail(arguments: &str, context: &ToolContext) -> Option<String> {
    match plan_edit(arguments, context) {
        EditPlan::Ok(_, rel, old, new) => {
            Some(format!("{}：{}\n\n{}", t("文件", "File"), rel, diff::unified(&old, &new)))
        }
        _ => None,
    }
}

pub async fn edit_file(arguments: &str, context: &ToolContext, reporter: &Reporter) -> String {
    if !context.allow_write {
        return t("文件写入未启用（可在「设置 → 工作区」开启）。", "File writing is disabled.").to_string();
    }
    match plan_edit(arguments, context) {
        EditPlan::Error(e) => e,
        EditPlan::Ok(url, rel, old, new) => {
            reporter.status(Some(t("正在写入…", "Writing…").to_string()));
            match std::fs::write(&url, &new) {
                Ok(_) => {
                    let (a, r) = diff::summary(&old, &new);
                    format!("{}《{}》（+{} / -{} {}）。", t("已修改", "Edited"), rel, a, r, t("行", "lines"))
                }
                Err(e) => format!("{}：{}", t("写入失败", "Write failed"), e),
            }
        }
    }
}

// ---------- delete_file ----------

enum DeletePlan {
    Error(String),
    Ok(PathBuf, String, String),
}

fn plan_delete(arguments: &str, context: &ToolContext) -> DeletePlan {
    let root = match require_root(context) {
        Ok(r) => r,
        Err(e) => return DeletePlan::Error(e),
    };
    let Some(raw_path) = args::string(arguments, "path") else {
        return DeletePlan::Error(t("删除失败：路径为空", "Delete failed: empty path").to_string());
    };
    let url = match wspath::resolve(&raw_path, root) {
        Ok(p) => p,
        Err(e) => return DeletePlan::Error(e.to_string()),
    };
    if !url.exists() {
        return DeletePlan::Error(format!("{}：{}", t("文件不存在", "File not found"), raw_path));
    }
    if url.is_dir() {
        return DeletePlan::Error(format!("{}：{}", t("这是一个目录，不能这样删除", "This is a directory"), raw_path));
    }
    let size = std::fs::metadata(&url).map(|m| format_bytes(m.len())).unwrap_or_else(|_| "—".into());
    let rel = wspath::relative(&url, root);
    DeletePlan::Ok(url, rel, size)
}

pub fn delete_detail(arguments: &str, context: &ToolContext) -> Option<String> {
    match plan_delete(arguments, context) {
        DeletePlan::Ok(_, rel, size) => Some(format!(
            "{}：{}（{}）\n{}",
            t("将删除文件", "Will delete file"),
            rel,
            size,
            t("此操作不可恢复。", "This cannot be undone.")
        )),
        _ => None,
    }
}

pub async fn delete_file(arguments: &str, context: &ToolContext) -> String {
    if !context.allow_write {
        return t("文件写入未启用（可在「设置 → 工作区」开启）。", "File writing is disabled.").to_string();
    }
    match plan_delete(arguments, context) {
        DeletePlan::Error(e) => e,
        DeletePlan::Ok(url, rel, _) => match std::fs::remove_file(&url) {
            Ok(_) => format!("{}《{}》。", t("已删除", "Deleted"), rel),
            Err(e) => format!("{}：{}", t("删除失败", "Delete failed"), e),
        },
    }
}

// ---------- save_file ----------

pub async fn save_file(arguments: &str, reporter: &Reporter) -> String {
    let Some(content) = args::string(arguments, "content") else {
        return t("保存失败：内容为空", "Save failed: empty content").to_string();
    };
    reporter.status(Some(t("正在保存到文件…", "Saving to file…").to_string()));
    let format = args::string(arguments, "format");
    let base_name = args::string(arguments, "filename");
    let dir = output_directory();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return format!("{}：{}", t("保存失败", "Save failed"), e);
    }
    let url = unique_file(&dir, base_name.as_deref(), format.as_deref());
    let write_result: Result<(), String> = match crate::platform::doc_write::write_document(&url, &content) {
        Ok(true) => Ok(()),
        Ok(false) => std::fs::write(&url, &content).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    let result = match write_result {
        Ok(_) => format!("{}：{}", t("已保存到", "Saved to"), url.display()),
        Err(e) => format!("{}：{}", t("保存失败", "Save failed"), e),
    };
    reporter.status(None);
    result
}

pub(crate) fn output_directory() -> PathBuf {
    let base = dirs_documents();
    base.join(t("知言输出", "Verba Output"))
}

fn dirs_documents() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Documents"))
        .unwrap_or_else(|| wspath::home_dir())
}

fn unique_file(dir: &Path, base_name: Option<&str>, format: Option<&str>) -> PathBuf {
    let cleaned = sanitize(base_name);
    let (base, ext) = if cleaned.is_empty() {
        (format!("知言输出-{}", timestamp()), normalized_format(format))
    } else {
        let p = Path::new(&cleaned);
        match p.extension() {
            Some(e) => (
                p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| cleaned.clone()),
                e.to_string_lossy().into_owned(),
            ),
            None => (cleaned.clone(), normalized_format(format)),
        }
    };
    let final_base = if base.is_empty() { format!("知言输出-{}", timestamp()) } else { base };
    let mut candidate = dir.join(format!("{final_base}.{ext}"));
    let mut index = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{final_base} {index}.{ext}"));
        index += 1;
    }
    candidate
}

fn normalized_format(format: Option<&str>) -> String {
    let cleaned: String = format
        .unwrap_or("md")
        .trim_matches(|c| c == '.' || c == ' ')
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if cleaned.is_empty() {
        "md".to_string()
    } else {
        cleaned
    }
}

fn sanitize(name: Option<&str>) -> String {
    let Some(name) = name else { return String::new() };
    let cleaned: String = name
        .chars()
        .filter(|c| !"/\\:*?\"<>|\n\r\t".contains(*c) && !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    trimmed.chars().take(100).collect()
}

fn timestamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

// ---------- open ----------

pub async fn open(arguments: &str, reporter: &Reporter) -> String {
    let Some(target) = args::string(arguments, "target") else {
        return t("打开失败：目标为空", "Open failed: empty target").to_string();
    };
    reporter.status(Some(t("正在打开…", "Opening…").to_string()));

    let lower = target.to_lowercase();
    let is_url = lower.starts_with("http://") || lower.starts_with("https://");
    let result = if is_url {
        open_target(&target)
    } else {
        let path = expand_tilde(&target);
        if !Path::new(&path).exists() {
            return format!("{}（{}）", t("打开失败：文件不存在", "Open failed: file not found"), path);
        }
        open_target(&path)
    };
    reporter.status(None);
    match result {
        Ok(_) => format!("{}：{}", t("已打开", "Opened"), target),
        Err(_) => t("打开失败：系统无法打开该目标", "Open failed: system could not open it").to_string(),
    }
}

fn open_target(target: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(target).status().map(|_| ())
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", "", target]);
        crate::platform::no_window(&mut cmd);
        cmd.status().map(|_| ())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(target).status().map(|_| ())
    }
}

fn expand_tilde(path: &str) -> String {
    if path == "~" {
        return wspath::home_dir().to_string_lossy().into_owned();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return wspath::home_dir().join(rest).to_string_lossy().into_owned();
    }
    path.to_string()
}

// 避免未使用告警
#[allow(dead_code)]
fn _unused(e: crate::error::AppError) -> String {
    err_msg(e)
}
