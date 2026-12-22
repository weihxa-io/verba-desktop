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
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{};base64,{}", mime_for(ext), b64))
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
        return Some((html, title, filename));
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

/// 打印中和：注入 @media print 中和 body 间距/居中；缺 @page 时补 margin:0，使浏览器「打印为 PDF」保持分页。
fn inject_normalizer(html: &str) -> String {
    let mut css = String::from(
        "@media print{html,body{margin:0!important;padding:0!important;height:auto!important;background:transparent!important}\
         body{display:block!important;place-items:initial!important;align-items:initial!important;justify-content:initial!important}}",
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

pub async fn compose_document_tool(state: &AppState, arguments: &str, _reporter: &Reporter) -> String {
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

    // 原生渲染暂关闭（mac NSPrintOperation spike 会崩溃/阻塞主线程），统一走前端系统 WebView 捕获。
    // 待以「捕获 ObjC 异常 + 非阻塞打印」重做后再启用。
    let _ = state.app_handle.get();

    if let Some(app) = state.app_handle.get() {
        use tauri::Emitter;
        let request_id = uuid::Uuid::new_v4().to_string();
        let target = unique_output_path(&out_dir, &filename);
        let (tx, rx) = tokio::sync::oneshot::channel::<(bool, String)>();
        state
            .compose_renders
            .lock()
            .unwrap()
            .insert(request_id.clone(), tx);
        let _ = app.emit(
            "compose://render",
            serde_json::json!({
                "requestId": request_id,
                "html": html,
                "format": ext,
                "targetPath": target.to_string_lossy(),
            }),
        );
        match tokio::time::timeout(std::time::Duration::from_secs(90), rx).await {
            Ok(Ok((true, _))) => return format!("已生成文档：{}", target.display()),
            Ok(Ok((false, err))) => {
                state.compose_renders.lock().unwrap().remove(&request_id);
                // 回退：写 HTML
                let stem = Path::new(&filename).file_stem().and_then(|s| s.to_str()).unwrap_or("文档");
                let html_path = unique_output_path(&out_dir, &format!("{stem}.html"));
                let _ = std::fs::write(&html_path, html.as_bytes());
                return format!(
                    "渲染 {ext} 失败（{err}）；已改生成自包含 HTML：{}（可在浏览器中「打印为 PDF」）",
                    html_path.display()
                );
            }
            _ => {
                state.compose_renders.lock().unwrap().remove(&request_id);
                let stem = Path::new(&filename).file_stem().and_then(|s| s.to_str()).unwrap_or("文档");
                let html_path = unique_output_path(&out_dir, &format!("{stem}.html"));
                let _ = std::fs::write(&html_path, html.as_bytes());
                return format!(
                    "渲染 {ext} 超时；已改生成自包含 HTML：{}（可在浏览器中「打印为 PDF」）",
                    html_path.display()
                );
            }
        }
    }

    // 无 app handle：回退 HTML
    let stem = Path::new(&filename).file_stem().and_then(|s| s.to_str()).unwrap_or("文档");
    let html_path = unique_output_path(&out_dir, &format!("{stem}.html"));
    let _ = std::fs::write(&html_path, html.as_bytes());
    format!("已生成自包含 HTML：{}", html_path.display())
}

// 供注册表在无 context 时复用（保留签名一致性）。
pub fn _unused(_c: &ToolContext) {}
