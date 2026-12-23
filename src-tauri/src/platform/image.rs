//! 图片生成：调用「默认图片模型」的 OpenAI 兼容 `/v1/images/generations`（对齐 Verba/ImageService.swift）。

use std::path::PathBuf;

fn http_message(code: u16, body: &str) -> String {
    let body = body.trim();
    match code {
        401 | 403 => "API Key 无效或权限不足".to_string(),
        404 => "模型不存在或未开通".to_string(),
        429 => "请求过于频繁，请稍后再试".to_string(),
        500..=599 => "服务端错误，请稍后重试".to_string(),
        _ => {
            let detail = if body.is_empty() {
                String::new()
            } else {
                format!("：{}", &body[..body.len().min(500)])
            };
            format!("服务器返回错误（HTTP {code}）{detail}")
        }
    }
}

/// 生成单张图片，返回 (原始字节, 服务端 usage(prompt_tokens, completion_tokens)——部分网关不返回)。
pub async fn generate(
    base_url: &str,
    api_key: &str,
    model_id: &str,
    prompt: &str,
    size: &str,
) -> Result<(Vec<u8>, Option<(i64, i64)>), String> {
    if api_key.is_empty() {
        return Err("未配置 API Key，请在设置中填写并保存".to_string());
    }
    let base = base_url.trim_end_matches('/');
    let url = format!("{base}/v1/images/generations");
    let client = crate::platform::proxy::client_builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    let body = serde_json::json!({ "model": model_id, "prompt": prompt, "n": 1, "size": size });
    let resp = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "生成超时，图片可能较大，请稍后重试".to_string()
            } else {
                e.to_string()
            }
        })?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(http_message(status.as_u16(), &text));
    }
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "接口返回格式不支持".to_string())?;
    // 服务端 usage（OpenAI images API 与主流兼容网关返回；缺省由调用方估算）
    let api_usage = v.get("usage").and_then(|u| {
        Some((
            u.get("prompt_tokens").and_then(|x| x.as_i64()).unwrap_or(0),
            u.get("completion_tokens")
                .or_else(|| u.get("output_tokens"))
                .and_then(|x| x.as_i64())
                .unwrap_or(0),
        ))
    });
    let item = v
        .get("data")
        .and_then(|d| d.get(0))
        .ok_or_else(|| "接口未返回图片数据".to_string())?;
    if let Some(b64) = item.get("b64_json").and_then(|x| x.as_str()) {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| "图片数据解析失败".to_string())?;
        return Ok((bytes, api_usage));
    }
    if let Some(u) = item.get("url").and_then(|x| x.as_str()) {
        let dl = crate::platform::proxy::client_builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let r = dl.get(u).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("图片下载失败（HTTP {}）", r.status().as_u16()));
        }
        let bytes = r.bytes().await.map_err(|e| e.to_string())?.to_vec();
        return Ok((bytes, api_usage));
    }
    Err("接口返回格式不支持".to_string())
}

/// 生成图片的应用私有目录（`<data_dir>/images`）。
pub fn images_dir(data_dir: &std::path::Path) -> PathBuf {
    let dir = data_dir.join("images");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 落盘为 PNG，返回绝对路径。
pub fn save_png(dir: &std::path::Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let name = format!("{}.png", uuid::Uuid::new_v4());
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}
