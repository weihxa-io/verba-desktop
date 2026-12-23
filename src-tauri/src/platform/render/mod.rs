//! HTML→PDF/PNG/JPG 渲染：用 chrome-headless-shell sidecar（真 Chromium 打印管线）。
//! - PDF：`--print-to-pdf`（矢量文字、图片完美、按 `@page` 自动分页/横竖版）；
//! - PNG/JPG：先出 PDF 得到内容高度，再 `--screenshot` 整篇长图并裁掉底部空白。
//! 任一步失败 → Err，由调用方兜底（输出自包含 HTML）。

use std::path::{Path, PathBuf};

use crate::progress::Reporter;
use crate::store::db::VerbaDb;

/// 渲染 PDF（矢量、按 @page 自动分页）。
pub async fn render_pdf(
    reporter: &Reporter,
    db: &VerbaDb,
    data_dir: &Path,
    html: String,
    target: &Path,
) -> Result<(), String> {
    let bin = crate::platform::chrome::ensure(db, data_dir, reporter)
        .await
        .map_err(|e| e.to_string())?;
    let tmp = write_temp(&html)?;
    run_chrome(
        &bin,
        &[
            "--headless".to_string(),
            "--disable-gpu".to_string(),
            "--no-pdf-header-footer".to_string(),
            format!("--print-to-pdf={}", target.display()),
            tmp.to_string_lossy().into_owned(),
        ],
    )
    .await?;
    if !target.exists() {
        return Err("未生成 PDF".to_string());
    }
    let _ = std::fs::remove_file(&tmp);
    Ok(())
}

/// 渲染 PNG/JPG（整篇一张长图，自动裁掉底部空白）。
pub async fn render_image(
    reporter: &Reporter,
    db: &VerbaDb,
    data_dir: &Path,
    html: String,
    target: &Path,
    jpg: bool,
) -> Result<(), String> {
    let bin = crate::platform::chrome::ensure(db, data_dir, reporter)
        .await
        .map_err(|e| e.to_string())?;
    let tmp = write_temp(&html)?;

    // 第一遍：print-to-pdf 到临时文件，取页数与页面尺寸 → 推算整篇内容高度
    let pdf_tmp = std::env::temp_dir().join(format!("verba-render-{}.pdf", uuid::Uuid::new_v4()));
    run_chrome(
        &bin,
        &[
            "--headless".to_string(),
            "--disable-gpu".to_string(),
            "--no-pdf-header-footer".to_string(),
            format!("--print-to-pdf={}", pdf_tmp.display()),
            tmp.to_string_lossy().into_owned(),
        ],
    )
    .await?;
    let (pages, page_w_px, page_h_px) = pdf_pages_and_size(&pdf_tmp)?;
    let _ = std::fs::remove_file(&pdf_tmp);
    if pages == 0 || page_w_px == 0 || page_h_px == 0 {
        return Err("无法测量内容尺寸".to_string());
    }
    let total_h = (pages as u32) * page_h_px;

    // 第二遍：screenshot 整篇
    let png_tmp = std::env::temp_dir().join(format!("verba-render-{}.png", uuid::Uuid::new_v4()));
    run_chrome(
        &bin,
        &[
            "--headless".to_string(),
            "--disable-gpu".to_string(),
            "--hide-scrollbars".to_string(),
            format!("--window-size={page_w_px},{total_h}"),
            format!("--screenshot={}", png_tmp.display()),
            tmp.to_string_lossy().into_owned(),
        ],
    )
    .await?;
    let _ = std::fs::remove_file(&tmp);

    // 裁掉底部空白并写出
    let img = image::open(&png_tmp).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&png_tmp);
    let cropped = trim_bottom(img, 20);
    let mut out: Vec<u8> = Vec::new();
    if jpg {
        let rgb = cropped.to_rgb8();
        image::DynamicImage::ImageRgb8(rgb)
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                image::ImageFormat::Jpeg,
            )
            .map_err(|e| e.to_string())?;
    } else {
        cropped
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    }
    std::fs::write(target, out).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_temp(html: &str) -> Result<PathBuf, String> {
    let tmp = std::env::temp_dir().join(format!("verba-render-{}.html", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, html.as_bytes()).map_err(|e| e.to_string())?;
    Ok(tmp)
}

async fn run_chrome(bin: &Path, args: &[String]) -> Result<(), String> {
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(args);
    crate::platform::no_window(&mut cmd);
    let output = tokio::time::timeout(std::time::Duration::from_secs(180), cmd.output())
        .await
        .map_err(|_| "渲染超时".to_string())?
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "渲染失败：{}",
            err.lines().last().unwrap_or("未知错误")
        ));
    }
    Ok(())
}

/// 从 PDF 读页数与页面尺寸（pt → CSS px = pt × 96/72）。
fn pdf_pages_and_size(pdf: &Path) -> Result<(usize, u32, u32), String> {
    let d = std::fs::read(pdf).map_err(|e| e.to_string())?;
    let re_pages = regex::Regex::new(r"/Type\s*/Page[^s]").unwrap();
    let text = String::from_utf8_lossy(&d);
    let pages = re_pages.find_iter(&text).count();
    let re_mb = regex::Regex::new(r"/MediaBox\s*\[\s*0\s+0\s+([\d.]+)\s+([\d.]+)").unwrap();
    let (w_pt, h_pt) = match re_mb.captures(&String::from_utf8_lossy(&d)) {
        Some(c) => (
            c.get(1).unwrap().as_str().parse().unwrap_or(595.28),
            c.get(2).unwrap().as_str().parse().unwrap_or(841.89),
        ),
        None => (595.28_f64, 841.89_f64),
    };
    Ok((
        pages,
        (w_pt * 4.0 / 3.0).round() as u32,
        (h_pt * 4.0 / 3.0).round() as u32,
    ))
}

/// 裁掉底部连续空白（近似纯白）行。
fn trim_bottom(img: image::DynamicImage, pad: u32) -> image::DynamicImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut last = h;
    'outer: for y in (0..h).rev() {
        for x in 0..w {
            let o = ((y * w + x) * 4) as usize;
            let (r, g, b) = (rgba.get_pixel(x, y).0[0], rgba.get_pixel(x, y).0[1], rgba.get_pixel(x, y).0[2]);
            if r < 243 || g < 243 || b < 243 {
                last = (y + pad + 1).min(h);
                break 'outer;
            }
        }
    }
    let full = image::RgbaImage::from_raw(w, h, rgba.into_raw()).unwrap();
    if last == h {
        return image::DynamicImage::ImageRgba8(full);
    }
    let sub = image::imageops::crop_imm(&full, 0, 0, w, last);
    image::DynamicImage::ImageRgba8(sub.to_image())
}
