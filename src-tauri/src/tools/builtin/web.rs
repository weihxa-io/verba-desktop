//! 联网类内置工具：web_search / web_fetch

use crate::i18n::t;
use crate::progress::Reporter;
use crate::search::starry::StarryService;
use crate::tools::args;

const SEARCH_BUDGET: usize = 8000;

pub async fn web_search(arguments: &str, reporter: &Reporter, search: &StarryService) -> String {
    let Some(query) = args::string(arguments, "query") else {
        return t("搜索失败：查询参数为空", "Search failed: empty query").to_string();
    };
    reporter.status(Some(format!("{}：{}", t("正在联网搜索", "Searching the web"), query)));

    let output = match search.search(&query, 8).await {
        Ok(results) => format_results(&results),
        Err(e) => format!("{}：{}", t("搜索失败", "Search failed"), e),
    };
    reporter.status(None);
    output
}

pub fn format_results(results: &[crate::search::models::SearchResult]) -> String {
    if results.is_empty() {
        return t("未找到相关结果", "No results found").to_string();
    }
    let per_result = (SEARCH_BUDGET / results.len()).max(800);
    let mut lines = vec![format!(
        "{} {} {}",
        t("搜索到", "Found"),
        results.len(),
        t("条结果，供你参考：", "results for reference:")
    )];
    for (index, result) in results.iter().enumerate() {
        let base = if result.content.trim().is_empty() {
            result.snippet.trim()
        } else {
            result.content.trim()
        };
        let mut content = base.to_string();
        if content.chars().count() > per_result {
            content = content.chars().take(per_result).collect::<String>() + "…";
        }
        lines.push(format!("[{}] {}\n{}\n{}", index + 1, result.title, result.url, content));
    }
    lines.join("\n\n")
}

pub async fn web_fetch(arguments: &str) -> String {
    const LIMIT: usize = 4000;
    let Some(url) = args::string(arguments, "url") else {
        return t("抓取失败：网址参数为空", "Fetch failed: empty URL").to_string();
    };
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return t("抓取失败：网址需以 http/https 开头", "Fetch failed: URL must start with http/https").to_string();
    }
    // 优先用 Firecrawl（Markdown，保真），未配置则回退直接抓取
    if let Some(md) = crate::search::providers::scrape(&url).await {
        let truncated: String = md.chars().take(8000).collect();
        return format!("{} {}：\n\n{}", t("以下为", "Content of"), url, truncated);
    }
    let client = crate::platform::proxy::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .build();
    let client = match client {
        Ok(c) => c,
        Err(e) => return format!("{}：{}", t("抓取失败", "Fetch failed"), e),
    };
    let resp = match client.get(&url).header("User-Agent", "Mozilla/5.0 Verba").send().await {
        Ok(r) => r,
        Err(e) => return format!("{}：{}", t("抓取失败", "Fetch failed"), e),
    };
    let status = resp.status();
    if !status.is_success() {
        return format!("{}（HTTP {}）", t("抓取失败", "Fetch failed"), status.as_u16());
    }
    let html = resp.text().await.unwrap_or_default();
    let text = html_to_text(&html);
    let truncated: String = text.chars().take(LIMIT).collect();
    format!("{} {}：\n\n{}", t("以下为", "Content of"), url, truncated)
}

/// 极简 HTML → 文本：去脚本/样式、去标签、解基本实体。
fn html_to_text(html: &str) -> String {
    let script = regex::Regex::new(r"(?is)<(script|style)[^>]*>.*?</\1>").unwrap();
    let without = script.replace_all(html, " ");
    let tags = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let stripped = tags.replace_all(&without, " ");
    let decoded = stripped
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    let ws = regex::Regex::new(r"[ \t]+").unwrap();
    let collapsed = ws.replace_all(&decoded, " ");
    let nl = regex::Regex::new(r"\n\s*\n\s*\n+").unwrap();
    nl.replace_all(&collapsed, "\n\n").trim().to_string()
}
