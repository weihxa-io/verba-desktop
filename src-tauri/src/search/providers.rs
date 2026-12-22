//! 搜索提供方实现：bundled(starry) / firecrawl / duckduckgo / tavily / searxng / custom。

use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::search::config::{self, SearchConfig, SearchProviderKind};
use crate::search::models::SearchResult;
use crate::search::starry::StarryService;

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        crate::platform::proxy::client_builder()
            .timeout(Duration::from_secs(20))
            .build()
            .expect("search client")
    })
}

pub async fn perform(
    cfg: &SearchConfig,
    query: &str,
    count: u32,
    starry: &StarryService,
) -> AppResult<Vec<SearchResult>> {
    match cfg.provider_kind {
        SearchProviderKind::Bundled => starry.search(query, count).await,
        SearchProviderKind::Firecrawl => {
            let key = config::firecrawl_key().ok_or_else(|| AppError::msg("请先填写 Firecrawl API Key"))?;
            firecrawl(&key, query, count).await
        }
        SearchProviderKind::Tavily => {
            let key = config::tavily_key().ok_or_else(|| AppError::msg("请先填写 Tavily API Key"))?;
            tavily(&key, query, count).await
        }
        SearchProviderKind::Duckduckgo => duckduckgo(query, count).await,
        SearchProviderKind::Searxng => {
            if cfg.searxng_base_url.trim().is_empty() {
                return Err(AppError::msg("请先填写 SearXNG 实例地址"));
            }
            searxng(&cfg.searxng_base_url, query, count).await
        }
        SearchProviderKind::Custom => {
            if cfg.custom_url_template.trim().is_empty() {
                return Err(AppError::msg("请先填写自定义搜索地址"));
            }
            custom(&cfg.custom_url_template, query, count).await
        }
        SearchProviderKind::None => Err(AppError::msg("未启用联网搜索")),
    }
}

/// 用 Firecrawl 抓取网页正文（markdown）。失败返回 None。
pub async fn scrape(url: &str) -> Option<String> {
    let key = config::firecrawl_key()?;
    if key.is_empty() {
        return None;
    }
    let resp = client()
        .post("https://api.firecrawl.dev/v2/scrape")
        .header("Authorization", format!("Bearer {key}"))
        .json(&serde_json::json!({ "url": url, "formats": ["markdown"] }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    let md = json
        .get("data")
        .and_then(|d| d.get("markdown"))
        .and_then(|m| m.as_str())?;
    let t = md.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.chars().take(4000).collect())
    }
}

fn item(title: &str, url: &str, snippet: &str) -> SearchResult {
    SearchResult {
        title: title.to_string(),
        url: url.to_string(),
        snippet: snippet.to_string(),
        content: String::new(),
    }
}

async fn tavily(key: &str, query: &str, count: u32) -> AppResult<Vec<SearchResult>> {
    let resp = client()
        .post("https://api.tavily.com/search")
        .json(&serde_json::json!({ "api_key": key, "query": query, "max_results": count }))
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::msg(format!("搜索请求失败（HTTP {}）", status.as_u16())));
    }
    let json: Value = resp.json().await?;
    let mut out = Vec::new();
    if let Some(arr) = json.get("results").and_then(|r| r.as_array()) {
        for it in arr {
            out.push(item(
                it.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                it.get("url").and_then(|v| v.as_str()).unwrap_or(""),
                it.get("content").and_then(|v| v.as_str()).unwrap_or(""),
            ));
        }
    }
    if out.is_empty() {
        return Err(AppError::msg("没有找到相关结果"));
    }
    Ok(out)
}

async fn firecrawl(key: &str, query: &str, count: u32) -> AppResult<Vec<SearchResult>> {
    let resp = client()
        .post("https://api.firecrawl.dev/v2/search")
        .header("Authorization", format!("Bearer {key}"))
        .json(&serde_json::json!({ "query": query, "limit": count }))
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::msg(format!("搜索请求失败（HTTP {}）", status.as_u16())));
    }
    let json: Value = resp.json().await?;
    let mut out = Vec::new();
    if let Some(arr) = json
        .get("data")
        .and_then(|d| d.get("web"))
        .and_then(|w| w.as_array())
    {
        for it in arr {
            let url = it.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if url.is_empty() {
                continue;
            }
            out.push(item(
                it.get("title").and_then(|v| v.as_str()).unwrap_or(url),
                url,
                it.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            ));
        }
    }
    if out.is_empty() {
        return Err(AppError::msg("没有找到相关结果"));
    }
    Ok(out)
}

async fn searxng(base: &str, query: &str, count: u32) -> AppResult<Vec<SearchResult>> {
    let base = base.trim().trim_end_matches('/');
    let url = format!("{base}/search?q={}&format=json", urlencode(query));
    let resp = client().get(&url).header("Accept", "application/json").send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::msg(format!("搜索请求失败（HTTP {}）", status.as_u16())));
    }
    let json: Value = resp
        .json()
        .await
        .map_err(|_| AppError::msg("该实例未开启 JSON 格式输出"))?;
    let mut out = Vec::new();
    if let Some(arr) = json.get("results").and_then(|r| r.as_array()) {
        for it in arr.iter().take(count as usize) {
            let url = it.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if url.is_empty() {
                continue;
            }
            out.push(item(
                it.get("title").and_then(|v| v.as_str()).unwrap_or(url),
                url,
                it.get("content").and_then(|v| v.as_str()).unwrap_or(""),
            ));
        }
    }
    if out.is_empty() {
        return Err(AppError::msg("没有找到相关结果"));
    }
    Ok(out)
}

async fn custom(template: &str, query: &str, count: u32) -> AppResult<Vec<SearchResult>> {
    let url = if template.contains("{query}") {
        template
            .replace("{query}", &urlencode(query))
            .replace("{count}", &count.to_string())
    } else {
        let sep = if template.contains('?') { '&' } else { '?' };
        format!("{template}{sep}q={}&limit={count}", urlencode(query))
    };
    let resp = client().get(&url).header("Accept", "application/json").send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::msg(format!("搜索请求失败（HTTP {}）", status.as_u16())));
    }
    let json: Value = resp.json().await?;
    let arr = if let Some(a) = json.get("results").and_then(|r| r.as_array()) {
        a.clone()
    } else if let Some(a) = json.get("data").and_then(|r| r.as_array()) {
        a.clone()
    } else if let Some(a) = json.as_array() {
        a.clone()
    } else {
        return Err(AppError::msg("搜索结果解析失败"));
    };
    let out: Vec<SearchResult> = arr
        .iter()
        .filter_map(|it| {
            let url = it.get("url").and_then(|v| v.as_str())?;
            if url.is_empty() {
                return None;
            }
            let snippet = it
                .get("content")
                .and_then(|v| v.as_str())
                .or_else(|| it.get("description").and_then(|v| v.as_str()))
                .or_else(|| it.get("snippet").and_then(|v| v.as_str()))
                .unwrap_or("");
            Some(item(
                it.get("title").and_then(|v| v.as_str()).unwrap_or(url),
                url,
                snippet,
            ))
        })
        .collect();
    if out.is_empty() {
        return Err(AppError::msg("没有找到相关结果"));
    }
    Ok(out)
}

async fn duckduckgo(query: &str, count: u32) -> AppResult<Vec<SearchResult>> {
    // 轻微限速，避免触发 DDG 频率限制
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let url = format!("https://lite.duckduckgo.com/lite/?q={}", urlencode(query));
    let resp = client()
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15",
        )
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::msg(format!("搜索请求失败（HTTP {}）", status.as_u16())));
    }
    let html = resp.text().await.unwrap_or_default();

    let link_re =
        regex::Regex::new(r#"(?is)<a\b[^>]*class=['"]result-link['"][^>]*>(.*?)</a>"#).unwrap();
    let href_re = regex::Regex::new(r#"(?i)href=['"]([^'"]+)['"]"#).unwrap();
    let snippet_re =
        regex::Regex::new(r#"(?is)<td\b[^>]*class=['"]result-snippet['"][^>]*>(.*?)</td>"#).unwrap();
    let tag_re = regex::Regex::new(r"(?s)<[^>]+>").unwrap();

    let snippets: Vec<String> = snippet_re
        .captures_iter(&html)
        .map(|c| clean_text(&c[1]))
        .collect();

    let mut out = Vec::new();
    for (i, cap) in link_re.captures_iter(&html).enumerate() {
        if out.len() >= count as usize {
            break;
        }
        let full = &cap[0];
        let Some(href) = href_re.captures(full).map(|h| h[1].to_string()) else {
            continue;
        };
        let mut url = decode_entities(&href);
        if url.starts_with("//") {
            url = format!("https:{url}");
        }
        if url.is_empty() {
            continue;
        }
        let title = clean_text_li(&tag_re.replace_all(&cap[1], "").to_string());
        let snippet = snippets.get(i).cloned().unwrap_or_default();
        out.push(item(&title, &url, &snippet));
    }
    if out.is_empty() {
        return Err(AppError::msg("没有找到相关结果"));
    }
    Ok(out)
}

fn clean_text(html: &str) -> String {
    let tag_re = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let text = tag_re.replace_all(html, "");
    clean_text_li(&text)
}
fn clean_text_li(text: &str) -> String {
    decode_entities(text).trim().to_string()
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
