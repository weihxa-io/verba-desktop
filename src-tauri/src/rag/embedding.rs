//! OpenAI 兼容向量嵌入（/v1/embeddings）。移植自 EmbeddingService.swift。

use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct EmbeddingCtx {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        crate::platform::proxy::client_builder()
            .timeout(Duration::from_secs(60))
            .build()
            .expect("embedding client")
    })
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'a str,
    input: &'a [String],
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    data: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    #[serde(default)]
    embedding: Vec<f32>,
    #[serde(default)]
    index: i64,
}

/// 批量嵌入；返回与输入等长、按 index 排序的向量数组。
pub async fn embed(texts: &[String], ctx: &EmbeddingCtx) -> AppResult<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let resp = client()
        .post(&ctx.base_url)
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&Request {
            model: &ctx.model,
            input: texts,
        })
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::msg(format!(
            "向量接口错误（HTTP {}）{}",
            status.as_u16(),
            &body.chars().take(300).collect::<String>()
        )));
    }
    let decoded: Response = resp.json().await?;
    if decoded.data.is_empty() {
        return Err(AppError::msg("向量接口未返回数据"));
    }
    let mut items = decoded.data;
    items.sort_by_key(|i| i.index);
    Ok(items.into_iter().map(|i| i.embedding).collect())
}
