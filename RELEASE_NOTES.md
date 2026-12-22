# Verba v0.7.1

追平 macOS 原生版 **0.7.1**：新增字体下载、内置技能库与从链接导入技能，工作流智能体节点落实限定工具/技能，并完善文档渲染（纸张/方向、图片不裁切、打印中和）。

## 新增

### 字体 `fetch_font`
- 内置工具 **`fetch_font`**：按字体名（站酷快乐体/庆科黄油体/小薇/马善政/龙藏/刘建毛草/志莽行书/思源黑体/思源宋体，含中英别名）或直传字体文件 `url` 获取字体。
- **CDN 镜像逐个回退**（fastly → gcore → jsdmirror → jsdelivr），jsdelivr 直链自动改写 host。
- **先查本地缓存**（命中不联网）；落盘到应用私有 `fonts/` 目录；返回可直接粘贴的、**已内联为 data URI** 的 `@font-face` 片段（离线可用）；失败提示回退系统字体。
- 设置新增「**字体**」区（已下载数量 / 清空）。

### 内置技能库 + 从链接导入
- 内置技能补齐为：绘本 / 图文册（含 `book.css`）、翻译润色、摘要与笔记、数据分析、html-report（含 `report.css`）、code-review、meeting-notes、web-research、writing-polish。
- **从链接导入技能**：raw `SKILL.md` 直链，或**公开 Git 仓库**（`git clone --depth 1` 后取其 `SKILL.md` 及其目录为资源）。

### 工作流智能体节点
- 智能体节点**真正落实 `toolIDs`/`skillIDs`**：按限定工具收窄工具集，并把限定技能的指令与资源清单注入该节点。

### 文档渲染（`compose_document`）
- **纸张/方向随 `@page`**：A4/A3/A5/Letter/Legal/Tabloid + 横竖 + `宽x高mm`；无 `@page` 时按内容宽度推断（>950px 视作横版），否则 A4 竖版。
- **图片不裁切兜底**：内容图强制 `object-fit: contain`（全幅背景图保持），避免被 `cover` 切图。
- **打印中和**：注入 `@media print` 中和 body 间距/居中，缺 `@page` 补 `margin:0`。
- 分页式文档逐页渲染，超大块等比缩小到一页内。

## 其它
- 版本 → 0.7.1。

## 说明 / 未完成
- **§六 PDF 原生截图（WebView `takeSnapshot`）未实现**：`wry` 未暴露 `takeSnapshot`，需引入平台原生 `objc2-web-kit`（mac）/ `webview2-com`（win）离屏窗口 + 主线程泵 + NSImage→PNG + `printpdf` 合成，属较大原生工程且本机无法验证 Windows。当前采用**前端 WebView 渲染 + 捕获**（html-to-image）合成 PDF/PNG/JPG，可正确绘制 `<img>`（§六所忌的 `createPDF` 不绘制图片的问题不适用本实现），并保留失败回退。
