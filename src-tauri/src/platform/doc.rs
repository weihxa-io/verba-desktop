//! 文档文本提取：PDF / docx / xlsx / pptx（跨平台，纯 Rust），
//! 旧版 Office（doc/rtf/odt）在 macOS 走系统 `textutil`。
//! 供输入栏附件读取使用（对齐 Swift 的 DocumentTextExtractor）。

use std::io::Read;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;

/// 文档体积上限（50MB）。
const MAX_BYTES: u64 = 50 * 1024 * 1024;
/// 提取文本上限（字符数）。
const MAX_CHARS: usize = 2_000_000;

/// 该路径是否为“可提取文本的文档”。
pub fn is_document(path: &str) -> bool {
    document_kind(path).is_some()
}

fn document_kind(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "pdf" => "pdf",
        "docx" => "docx",
        "xlsx" => "xlsx",
        "pptx" => "pptx",
        "doc" | "rtf" | "odt" => "legacy",
        _ => return None,
    })
}

/// 提取文档纯文本；失败返回可读错误。
pub fn extract_text(path: &str) -> Result<String, String> {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).map_err(|e| e.to_string())?;
    if meta.len() > MAX_BYTES {
        return Err("文档过大（超过 50MB）".to_string());
    }
    let kind = document_kind(path).ok_or_else(|| "不支持的文件类型".to_string())?;
    let text = match kind {
        "pdf" => pdf_text(path)?,
        "docx" => {
            let xml = read_zip_entry(path, "word/document.xml")?;
            xml_text(&xml, "t", Some("p"))
        }
        "xlsx" => xlsx_text(path)?,
        "pptx" => pptx_text(path)?,
        "legacy" => legacy_text(path)?,
        _ => return Err("不支持的文件类型".to_string()),
    };
    Ok(truncate(text.trim(), MAX_CHARS))
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push_str("\n…（内容过长，已截断）");
    out
}

// ---------- PDF ----------

fn pdf_text(path: &str) -> Result<String, String> {
    pdf_extract::extract_text(path).map_err(|e| format!("PDF 解析失败：{e}"))
}

// ---------- zip + xml 通用 ----------

type Zip = zip::ZipArchive<std::fs::File>;

fn open_zip(path: &str) -> Result<Zip, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(file).map_err(|e| format!("压缩包解析失败：{e}"))
}

fn zip_names(zip: &mut Zip) -> Vec<String> {
    (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().map(|f| f.name().to_string()))
        .collect()
}

fn read_entry(zip: &mut Zip, name: &str) -> Result<Vec<u8>, String> {
    let mut f = zip
        .by_name(name)
        .map_err(|e| format!("缺少 {name}：{e}"))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn read_zip_entry(path: &str, name: &str) -> Result<Vec<u8>, String> {
    let mut zip = open_zip(path)?;
    read_entry(&mut zip, name)
}

/// 从 XML 中提取指定局部名元素的文本；`break_on` 元素结束时插入换行。
fn xml_text(xml: &[u8], text_tag: &str, break_on: Option<&str>) -> String {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut out = String::new();
    let mut depth = 0usize; // 进入 text_tag 的嵌套计数
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                match break_on {
                    Some(b) if name == b.as_bytes() => {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    _ => {}
                }
                if name == text_tag.as_bytes() {
                    depth += 1;
                }
            }
            Ok(Event::Empty(e)) => {
                let local = e.local_name();
                if local.as_ref() == text_tag.as_bytes() {
                    // 空文本节点
                }
            }
            Ok(Event::Text(t)) => {
                if depth > 0 {
                    if let Ok(s) = t.unescape() {
                        out.push_str(&s);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == text_tag.as_bytes() && depth > 0 {
                    depth -= 1;
                }
                if let Some(b) = break_on {
                    if name == b.as_bytes() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

// ---------- xlsx ----------

fn xlsx_text(path: &str) -> Result<String, String> {
    let mut zip = open_zip(path)?;
    let names = zip_names(&mut zip);
    let shared = match read_entry(&mut zip, "xl/sharedStrings.xml") {
        Ok(bytes) => shared_strings(&bytes),
        Err(_) => Vec::new(),
    };
    let mut sheet_names: Vec<String> = names
        .into_iter()
        .filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml"))
        .collect();
    sheet_names.sort();
    let mut out = String::new();
    for name in sheet_names {
        let bytes = read_entry(&mut zip, &name)?;
        out.push_str(&sheet_text(&bytes, &shared));
        out.push('\n');
    }
    Ok(out)
}

fn shared_strings(xml: &[u8]) -> Vec<String> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut list = Vec::new();
    let mut cur = String::new();
    let mut in_si = false;
    let mut depth = 0usize;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let n = e.local_name();
                let name = n.as_ref();
                if name == b"si" {
                    in_si = true;
                    cur.clear();
                } else if name == b"t" {
                    depth += 1;
                }
            }
            Ok(Event::Text(t)) => {
                if in_si && depth > 0 {
                    if let Ok(s) = t.unescape() {
                        cur.push_str(&s);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let n = e.local_name();
                let name = n.as_ref();
                if name == b"t" && depth > 0 {
                    depth -= 1;
                } else if name == b"si" {
                    in_si = false;
                    list.push(cur.clone());
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    list
}

fn sheet_text(xml: &[u8], shared: &[String]) -> String {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut out = String::new();
    let mut cell = String::new();
    let mut cell_shared = false;
    let mut in_v = false;
    let mut in_is_t = false;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let n = e.local_name();
                let name = n.as_ref();
                if name == b"c" {
                    cell.clear();
                    cell_shared = false;
                    for a in e.attributes().flatten() {
                        if a.key.local_name().as_ref() == b"t" {
                            if let Ok(v) = a.unescape_value() {
                                cell_shared = v.as_ref() == "s";
                            }
                        }
                    }
                } else if name == b"v" {
                    in_v = true;
                } else if name == b"t" {
                    in_is_t = true;
                }
            }
            Ok(Event::Text(t)) => {
                if in_v || in_is_t {
                    if let Ok(s) = t.unescape() {
                        cell.push_str(&s);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let n = e.local_name();
                let name = n.as_ref();
                if name == b"v" {
                    in_v = false;
                } else if name == b"t" {
                    in_is_t = false;
                } else if name == b"c" {
                    if cell_shared {
                        if let Ok(idx) = cell.trim().parse::<usize>() {
                            if let Some(s) = shared.get(idx) {
                                cell = s.clone();
                            }
                        }
                    }
                    out.push_str(cell.trim());
                    out.push('\t');
                } else if name == b"row" {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

// ---------- pptx ----------

fn pptx_text(path: &str) -> Result<String, String> {
    let mut zip = open_zip(path)?;
    let names = zip_names(&mut zip);
    let mut slides: Vec<String> = names
        .into_iter()
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .collect();
    slides.sort_by_key(|n| slide_index(n));
    let mut out = String::new();
    for name in slides {
        let bytes = read_entry(&mut zip, &name)?;
        let text = xml_text(&bytes, "t", None);
        if !text.trim().is_empty() {
            out.push_str(text.trim());
            out.push_str("\n\n");
        }
    }
    Ok(out)
}

fn slide_index(name: &str) -> u32 {
    name.trim_end_matches(".xml")
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0)
}

// ---------- 旧版 Office（macOS textutil）----------

fn legacy_text(path: &str) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("textutil")
            .args(["-convert", "txt", "-stdout", path])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        return Err("无法解析该旧版 Office 文档".to_string());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("暂不支持该旧版 Office 格式（请另存为 docx/xlsx/pptx）".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docx_roundtrip() {
        let p = std::env::temp_dir().join(format!("verba-docx-test-{}.docx", std::process::id()));
        crate::platform::doc_write::write_document(&p, "第一行\n第二行 & <tag>").unwrap();
        let text = extract_text(&p.to_string_lossy()).unwrap();
        let _ = std::fs::remove_file(&p);
        assert!(text.contains("第一行"), "got: {text}");
        assert!(text.contains("第二行 & <tag>"), "got: {text}");
    }

    #[test]
    fn xlsx_roundtrip() {
        let p = std::env::temp_dir().join(format!("verba-xlsx-test-{}.xlsx", std::process::id()));
        crate::platform::doc_write::write_document(&p, "Alpha\nBeta").unwrap();
        let text = extract_text(&p.to_string_lossy()).unwrap();
        let _ = std::fs::remove_file(&p);
        assert!(text.contains("Alpha"), "got: {text}");
        assert!(text.contains("Beta"), "got: {text}");
    }

    #[test]
    fn pptx_roundtrip() {
        let p = std::env::temp_dir().join(format!("verba-pptx-test-{}.pptx", std::process::id()));
        crate::platform::doc_write::write_document(&p, "标题\n\n第一页正文\n第二行\n\n第二页").unwrap();
        let text = extract_text(&p.to_string_lossy()).unwrap();
        let _ = std::fs::remove_file(&p);
        assert!(text.contains("标题"), "got: {text}");
        assert!(text.contains("第一页正文"), "got: {text}");
        assert!(text.contains("第二页"), "got: {text}");
    }

    #[test]
    fn pdf_writes() {
        let p = std::env::temp_dir().join(format!("verba-pdf-test-{}.pdf", std::process::id()));
        crate::platform::doc_write::write_document(&p, "标题\n正文 - test").unwrap();
        let bytes = std::fs::read(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.len() > 200);
    }
}
