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
- **自动更新未接入**（按分发设定）：「关于」窗口不再提供检查更新入口。

## 安装与分发
### Windows
- 安装包**不做代码签名**：首次运行如遇 SmartScreen 提示，点击「更多信息」→「仍要运行」。
- 需 Windows 10+；系统缺少 WebView2 时安装器会引导联网安装。
- `starry` 搜索运行时随包分发；`compose_document` 导出 PDF/长图时首次使用会联网下载 chrome-headless-shell（约 110MB，含镜像回退，失败自动回退为生成自包含 HTML）。

### macOS
- 采用 ad-hoc 签名、不公证：首次打开若提示「已损坏/无法验证」，**右键 → 打开**，或在终端执行：
  `xattr -dr com.apple.quarantine /Applications/Verba.app`

## 说明 / 未完成
- **文档渲染走 chrome-headless-shell sidecar**（真 Chromium 打印管线：矢量文字、`@page` 分页、图片/字体保真）。首次使用联网下载（官方源 + 镜像回退，失败标记 24h 内不重试），离线/弱网时导出回退为自包含 HTML。
- Windows 端为首次发布，已知限制：不支持 PAC 自动配置代理；`.sh` 技能脚本无法在 Windows 执行；输出目录跟随 `%USERPROFILE%\Documents`（OneDrive 文档重定向的用户需注意）；Windows OCR 依赖系统已安装的 OCR 语言包。
