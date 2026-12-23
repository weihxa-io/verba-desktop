//! `compose_document`：把模型写的 HTML 合成为自包含文档（图片内联为 data URI）。
//! 说明：本构建输出 `.html`（PDF/PNG/JPG 的光栅化需平台 WebView 能力，暂由浏览器“打印为 PDF”替代）。

use std::path::{Path, PathBuf};

use crate::state::AppState;
use crate::tools::context::ToolContext;
use crate::progress::Reporter;

fn mime_for(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

fn data_uri(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
    if let Some((mime, data)) = optimize_image(&bytes, ext) {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
        return Some(format!("data:{mime};base64,{b64}"));
    }
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{};base64,{}", mime_for(ext), b64))
}

/// 降采样 + 重编码，显著缩小内联体积（大图会给 PDF 渲染的 foreignObject 造成卡死/空白）。
/// 仅处理位图（png/jpg/jpeg/webp）；有透明通道保留 PNG，否则转 JPEG。失败则返回 None（保留原图）。
fn optimize_image(bytes: &[u8], ext: &str) -> Option<(&'static str, Vec<u8>)> {
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" => {}
        _ => return None,
    }
    let img = image::load_from_memory(bytes).ok()?;
    const MAX_EDGE: u32 = 1500;
    let img = if img.width().max(img.height()) > MAX_EDGE {
        img.resize(MAX_EDGE, MAX_EDGE, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let mut out: Vec<u8> = Vec::new();
    if img.color().has_alpha() {
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .ok()?;
        Some(("image/png", out))
    } else {
        let rgb = img.to_rgb8();
        image::DynamicImage::ImageRgb8(rgb)
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                image::ImageFormat::Jpeg,
            )
            .ok()?;
        Some(("image/jpeg", out))
    }
}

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

/// 解析一个可能为本地文件名的引用（支持绝对路径 / file:// / 搜索目录内文件名）。
fn resolve_local(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let name = name.trim().trim_matches('"').trim_matches('\'');
    if name.is_empty() {
        return None;
    }
    // 远程/内联资源不处理
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
    {
        return None;
    }
    // file:///abs → 去 scheme 与可能的百分号编码
    let raw = if let Some(rest) = name.strip_prefix("file://") {
        percent_decode(rest)
    } else {
        name.to_string()
    };
    let p = PathBuf::from(&raw);
    if p.is_absolute() && p.exists() {
        return Some(p);
    }
    // 直接命中
    for d in dirs {
        let cand = d.join(&raw);
        if cand.exists() {
            return Some(cand);
        }
    }
    // 按“文件主名”匹配（占位符常省略扩展名，如 {{font:zcool-kuaile}} → zcool-kuaile.woff2）
    if !raw.contains('.') {
        for d in dirs {
            if let Ok(rd) = std::fs::read_dir(d) {
                for e in rd.flatten() {
                    let path = e.path();
                    if path.file_stem().and_then(|s| s.to_str()) == Some(raw.as_str()) {
                        return Some(path);
                    }
                }
            }
        }
    }
    None
}

fn inline_images(html: &str, dirs: &[PathBuf]) -> String {
    let mut out = html.to_string();

    // 1) verba-file://<encoded>
    let re_file = regex::Regex::new(r#"verba-file://([^\s"'()<>\\]+)"#).unwrap();
    out = re_file
        .replace_all(&out, |caps: &regex::Captures| {
            let raw = percent_decode(&caps[1]);
            match data_uri(Path::new(&raw)) {
                Some(u) => u,
                None => caps[0].to_string(),
            }
        })
        .into_owned();

    // 2) {{img:name}} / {{font:name}}
    let re_img = regex::Regex::new(r#"\{\{(?:img|font):([^}]+)\}\}"#).unwrap();
    out = re_img
        .replace_all(&out, |caps: &regex::Captures| {
            match resolve_local(&caps[1], dirs).and_then(|p| data_uri(&p)) {
                Some(u) => u,
                None => caps[0].to_string(),
            }
        })
        .into_owned();

    // 3) src="name" / url(name)（值为存在的本地文件时内联）
    let re_src = regex::Regex::new(r#"(?i)(src\s*=\s*")([^"]+)(")"#).unwrap();
    out = re_src
        .replace_all(&out, |caps: &regex::Captures| {
            match resolve_local(&caps[2], dirs).and_then(|p| data_uri(&p)) {
                Some(u) => format!("{}{}{}", &caps[1], u, &caps[3]),
                None => caps[0].to_string(),
            }
        })
        .into_owned();
    let re_url = regex::Regex::new(r#"(?i)url\(\s*['"]?([^'")]+)['"]?\s*\)"#).unwrap();
    out = re_url
        .replace_all(&out, |caps: &regex::Captures| {
            match resolve_local(&caps[1], dirs).and_then(|p| data_uri(&p)) {
                Some(u) => format!("url(\"{u}\")"),
                None => caps[0].to_string(),
            }
        })
        .into_owned();

    out
}

fn build_html(arguments: &str) -> Option<(String, String, String)> {
    let title = crate::tools::args::string(arguments, "title").unwrap_or_default();
    let filename = crate::tools::args::string(arguments, "filename").unwrap_or_default();
    if let Some(html) = crate::tools::args::string(arguments, "html") {
        return Some((extract_html(&html), title, filename));
    }
    // 兜底：pages 或 images+texts
    let pages: Vec<String> = crate::tools::args::value(arguments, "pages")
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let images: Vec<String> = crate::tools::args::value(arguments, "images")
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let texts: Vec<String> = crate::tools::args::value(arguments, "texts")
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();

    let mut body = String::new();
    if !pages.is_empty() {
        for p in &pages {
            body.push_str("<section class=\"page\">");
            body.push_str(p);
            body.push_str("</section>");
        }
    } else {
        for (i, text) in texts.iter().enumerate() {
            body.push_str("<section class=\"page\">");
            if let Some(img) = images.get(i) {
                body.push_str(&format!("<img src=\"{{{{img:{img}}}}}\" />"));
            }
            body.push_str(&format!("<p>{text}</p></section>"));
        }
    }
    if body.is_empty() {
        return None;
    }
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:-apple-system,Segoe UI,PingFang SC,sans-serif;margin:0}}\
         .page{{padding:32px;page-break-after:always}}img{{max-width:100%;height:auto;display:block;margin:12px auto}}</style>\
         </head><body>{body}</body></html>"
    );
    Some((html, title, filename))
}

/// 自动内联字体：扫描 HTML 引用的 font-family，命中本地字体缓存（或内置可下载字体）时注入 @font-face。
/// 让工作流产出的 HTML 无需 fetch_font 也能用上真实字体；系统字体跳过、失败静默回退。
async fn inject_fonts(html: &str, state: &AppState, reporter: &Reporter) -> String {
    let re = regex::Regex::new(r"(?i)font-family\s*:\s*([^;{}]+)").unwrap();
    let mut names: Vec<String> = Vec::new();
    for cap in re.captures_iter(html) {
        for part in cap[1].split(',') {
            let n = part.trim().trim_matches('"').trim_matches('\'').trim();
            if !n.is_empty() && !names.iter().any(|x: &String| x.eq_ignore_ascii_case(n)) {
                names.push(n.to_string());
            }
        }
    }
    let mut faces = String::new();
    for n in &names {
        if let Some((path, ext)) =
            crate::tools::registry::resolve_font_for_inline(state, n, reporter).await
        {
            if let Some(uri) = data_uri(&path) {
                let fmt = crate::tools::registry::font_format(&ext);
                faces.push_str(&format!(
                    "@font-face{{font-family:\"{n}\";src:url(\"{uri}\") format(\"{fmt}\");font-weight:400;font-style:normal}}"
                ));
            }
        }
    }
    if faces.is_empty() {
        return html.to_string();
    }
    let style = format!("<style>{faces}</style>");
    let lower = html.to_lowercase();
    if let Some(pos) = lower.find("</head>") {
        format!("{}{}{}", &html[..pos], style, &html[pos..])
    } else {
        format!("{style}{html}")
    }
}

/// 从模型原始输出中提取纯 HTML：剔除 markdown 围栏与前后说明文字。
/// 优先取 ```html 围栏内内容；否则取 <!doctype/<html 到最后一个 </html> 的片段。
fn extract_html(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return s.to_string();
    }
    let lower = s.to_lowercase();
    // 1) 遍历所有 ``` 围栏，取包含 <!doctype / <html 的那一段
    let mut search_from = 0usize;
    while let Some(fs) = lower[search_from..].find("```") {
        let start = search_from + fs;
        let after = start + 3;
        // 跳过语言标记行（如 ```html ）
        let line_end = lower[after..].find('\n').map(|n| after + n).unwrap_or(after);
        let marker = lower[after..line_end].trim();
        let body_start = if marker.len() <= 12 && !marker.contains('<') {
            line_end + 1
        } else {
            after
        };
        if body_start >= s.len() {
            break;
        }
        if let Some(cs) = lower[body_start..].find("```") {
            let candidate = s[body_start..body_start + cs].trim();
            let cl = candidate.to_lowercase();
            if cl.contains("<!doctype") || cl.contains("<html") {
                return candidate.to_string();
            }
        }
        search_from = body_start;
    }
    // 2) 无围栏：从 <!doctype / <html 开始，到最后一个 </html> 结束（丢弃前后说明）
    let start = lower.find("<!doctype").or_else(|| lower.find("<html"));
    if let Some(st) = start {
        let end = lower.rfind("</html>").map(|p| p + 7).unwrap_or(s.len());
        return s[st..end].to_string();
    }
    s.to_string()
}

/// 打印中和：注入 @media print 中和 body 间距/居中；缺 @page 时补 margin:0，使浏览器「打印为 PDF」保持分页。
fn inject_normalizer(html: &str) -> String {
    let mut css = String::from(
        "@media print{html,body{margin:0!important;padding:0!important;height:auto!important;background:transparent!important}\
         body{display:block!important;place-items:initial!important;align-items:initial!important;justify-content:initial!important}\
         .page{isolation:isolate!important}\
         .page img{z-index:0!important}\
         .page .veil,.page .scrim,.page .veil-top{z-index:1!important}\
         .page .text,.page .txt,.page .titlebox,.page .cover-title,.page .end-wrap,.page .end{z-index:2!important}\
         .page .pageno{z-index:3!important}}",
    );
    if !regex::Regex::new(r"(?i)@page").unwrap().is_match(html) {
        css.push_str("@page{margin:0;}");
    }
    let style = format!("<style>{css}</style>");
    if let Some(pos) = html.to_lowercase().find("</head>") {
        let mut out = String::with_capacity(html.len() + style.len());
        out.push_str(&html[..pos]);
        out.push_str(&style);
        out.push_str(&html[pos..]);
        out
    } else {
        format!("{style}{html}")
    }
}

/// 生成不覆盖的唯一输出路径：存在同名则依次尝试「名字 2.ext」「名字 3.ext」…
fn unique_output_path(dir: &Path, filename: &str) -> PathBuf {
    let p = Path::new(filename);
    let (base, ext) = match p.extension() {
        Some(e) => (
            p.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| filename.to_string()),
            e.to_string_lossy().into_owned(),
        ),
        None => (filename.to_string(), String::new()),
    };
    let mut cand = dir.join(filename);
    let mut i = 2;
    while cand.exists() {
        let name = if ext.is_empty() {
            format!("{base} {i}")
        } else {
            format!("{base} {i}.{ext}")
        };
        cand = dir.join(name);
        i += 1;
    }
    cand
}

pub async fn compose_document_tool(state: &AppState, arguments: &str, reporter: &Reporter) -> String {
    let Some((html, _title, filename)) = build_html(arguments) else {
        return "生成文档失败：缺少 html（或 pages / images+texts）。".to_string();
    };
    let html = inject_normalizer(&html);
    let dirs = vec![
        crate::platform::image::images_dir(&state.data_dir),
        crate::platform::font::directory(&state.data_dir),
        crate::tools::builtin::file::output_directory(),
    ];
    let html = inline_images(&html, &dirs);
    // 自动内联字体：HTML 引用了可解析的字体族名时注入 @font-face（工作流无需 fetch_font）
    let html = inject_fonts(&html, state, reporter).await;

    let filename = if filename.trim().is_empty() {
        "文档.html".to_string()
    } else {
        filename.trim().to_string()
    };
    let ext = Path::new(&filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let out_dir = crate::tools::builtin::file::output_directory();
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        return format!("生成文档失败：{e}");
    }

    // HTML：直接写。
    if ext == "html" {
        let target = unique_output_path(&out_dir, &filename);
        if let Err(e) = std::fs::write(&target, html.as_bytes()) {
            return format!("写入文档失败：{e}");
        }
        return format!("已生成文档：{}", target.display());
    }

    // PDF/PNG/JPG：chrome-headless-shell sidecar（真 Chromium 打印管线：矢量文字、图片、@page 分页全保真）。
    // 任一步失败 → 兜底输出自包含 HTML（绝不卡死）。
    let target = unique_output_path(&out_dir, &filename);
    let res = if ext == "pdf" {
        crate::platform::render::render_pdf(reporter, &state.db, &state.data_dir, html.clone(), &target).await
    } else {
        crate::platform::render::render_image(
            reporter,
            &state.db,
            &state.data_dir,
            html.clone(),
            &target,
            ext == "jpg" || ext == "jpeg",
        )
        .await
    };
    if let Err(e) = res {
        let stem = Path::new(&filename).file_stem().and_then(|s| s.to_str()).unwrap_or("文档");
        let html_path = unique_output_path(&out_dir, &format!("{stem}.html"));
        let _ = std::fs::write(&html_path, html.as_bytes());
        return format!(
            "渲染 {ext} 失败（{e}）；已改生成自包含 HTML：{}（可在浏览器中「打印为 PDF」）",
            html_path.display()
        );
    }
    format!("已生成文档：{}", target.display())
}

// 供注册表在无 context 时复用（保留签名一致性）。
pub fn _unused(_c: &ToolContext) {}

#[cfg(test)]
mod tests {
    use super::extract_html;

    #[test]
    fn extract_takes_fenced_html_and_drops_prose() {
        let raw = "这是为您生成的精装儿童绘本HTML代码，包含封面和12个正文页。\n```html\n<!DOCTYPE html><html><head><style>@page{size:A4 landscape}</style></head><body><section class=\"page\">正文</section></body></html>\n```\n\n**优化建议：** 可替换图片链接。";
        let out = extract_html(raw);
        assert!(out.starts_with("<!DOCTYPE html>"), "got: {out}");
        assert!(out.ends_with("</html>") || out.ends_with("</HTML>"), "got: {out}");
        assert!(!out.contains("这是为您生成"), "说明文字未剔除");
        assert!(!out.contains("优化建议"), "尾注未剔除");
        assert!(!out.contains("```"), "围栏未剔除");
    }

    #[test]
    fn extract_takes_doctype_boundary_when_no_fence() {
        let raw = "好的，下面是 HTML：\n<!doctype html><html><body><p>hi</p></body></html>\n希望你喜欢！";
        let out = extract_html(raw);
        assert!(out.starts_with("<!doctype html>"));
        assert!(out.ends_with("</html>"));
        assert!(!out.contains("好的"), "前缀说明未剔除");
        assert!(!out.contains("希望你喜欢"), "尾注未剔除");
    }

    #[test]
    fn extract_keeps_clean_html_unchanged() {
        let raw = "<!DOCTYPE html><html><body><p>ok</p></body></html>";
        assert_eq!(extract_html(raw), raw);
    }

    #[test]
    fn extract_prefers_html_fence_among_multiple() {
        let raw = "```text\n示例说明\n```\n```html\n<html><body><p>真身</p></body></html>\n```";
        let out = extract_html(raw);
        assert!(out.contains("真身"));
        assert!(!out.contains("示例说明"));
    }
}
