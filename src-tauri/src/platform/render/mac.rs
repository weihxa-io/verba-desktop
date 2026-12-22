//! macOS 原生渲染：WKWebView + NSPrintOperation → PDF（spike：验证打印管线是否绘制 <img>）。
//! 仅支持 PDF；PNG/JPG 先回退到前端捕获。

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2_app_kit::{NSPrintInfo, NSPrintJobSavingURL, NSPrintSaveJob};
use objc2_foundation::{NSObjectNSKeyValueCoding, NSSize, NSString, NSURL};
use objc2_web_kit::WKWebView;

use tauri::webview::PlatformWebview;

pub fn render(
    pw: &PlatformWebview,
    format: &str,
    target: &PathBuf,
    width_px: u32,
    height_px: u32,
) -> Result<(), String> {
    if format != "pdf" {
        return Err("macOS 原生渲染暂仅支持 PDF".to_string());
    }
    let _ = (width_px, height_px);
    let ptr = pw.inner();
    if ptr.is_null() {
        return Err("无法获取 WKWebView 句柄".to_string());
    }
    let wk: &WKWebView = unsafe { &*(ptr as *const WKWebView) };

    unsafe {
        let info = NSPrintInfo::sharedPrintInfo();
        // 纸张尺寸：从 webview 页面 @page（由前端/调用方保证 HTML 已含 @page）。
        // 这里用默认共享纸张，交由打印管线按 @page 分页。
        info.setTopMargin(0.0);
        info.setLeftMargin(0.0);
        info.setRightMargin(0.0);
        info.setBottomMargin(0.0);
        info.setJobDisposition(NSPrintSaveJob);

        let path = target.to_string_lossy().to_string();
        let ns_path = NSString::from_str(&path);
        let url = NSURL::fileURLWithPath(&ns_path);
        let key: &NSString = NSPrintJobSavingURL;
        info.setValue_forKey(Some(&*url as &objc2::runtime::AnyObject), key);

        let op = wk.printOperationWithPrintInfo(&info);
        op.setShowsPrintPanel(false);
        op.setShowsProgressPanel(false);
        let _ = op.setCanSpawnSeparateThread(false);
        let ok = op.runOperation();
        if !ok {
            return Err("打印操作未成功".to_string());
        }
    }
    if target.exists() {
        Ok(())
    } else {
        Err("未生成 PDF 文件".to_string())
    }
}

// 避免未使用告警
#[allow(dead_code)]
fn _touch(_: Retained<NSURL>, _: NSSize) {}
