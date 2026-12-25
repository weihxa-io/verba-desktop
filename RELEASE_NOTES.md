# Verba v0.7.3

## 0.7.3 变更

### mac 安装包拆分为双架构下载
- **Apple 芯片（M1–M4）**：下载 `Verba-aarch64.app.zip`（原生）。
- **Intel 芯片**：下载 `Verba-x64.app.zip`（原生）。
- 查询本机芯片：「 → 关于本机 → 芯片」。两包各约 17MB（替代原 universal 单包 34MB）。

### CI 精简
- 构建管线精简为单段（移除独立检查 job），时长约减半；出包前保留 `cargo test` 作为最后闸门。

## 安装与分发
### Windows
- 安装包**不做代码签名**：首次运行如遇 SmartScreen 提示，点击「更多信息」→「仍要运行」。
- 需 Windows 10+；系统缺少 WebView2 时安装器会引导联网安装。
- `starry` 搜索运行时随包分发；`compose_document` 导出 PDF/长图时首次使用会联网下载 chrome-headless-shell（约 110MB，含镜像回退，失败自动回退为生成自包含 HTML）。

### macOS
- 采用 ad-hoc 签名、不公证：首次打开若提示「已损坏/无法验证」，**右键 → 打开**，或在终端执行：
  `xattr -dr com.apple.quarantine /Applications/Verba.app`

## 0.7.2 变更

### mac 安装包升级 universal 双架构
- 一个安装包同时原生支持 **Intel 与 Apple Silicon**（M1–M4），不再依赖 Rosetta 转译。
- 内置搜索 starry 与 OCR 助手 verbocr 均为双架构原生执行。

### Windows 首个正式版
- 安装器**内嵌 WebView2 运行时（离线安装）**：无网/受限网络机器也能完成安装并启动（安装包体积相应增大）。
- NSIS 安装向导支持中文；perUser / perMachine 两种安装模式可选。
- 平台兼容修复：stdio MCP 服务器启动、内置 git 工具、子进程不再闪控制台黑框、本地图片加载路径、`Ctrl+Shift+P` 计划/工作模式切换、Python 项目探测（`python`）等。
- 已知限制：不支持 PAC 自动配置代理；`.sh` 技能脚本无法在 Windows 执行；输出目录位于 `%USERPROFILE%\Documents`（OneDrive 重定向用户注意）。

### 新增
- **图片生成 token 用量统计**：文生图模型计入「用量」页（服务端 usage 优先，无则按 prompt 估算）。
- **多图生成保序**：一次生成多张图片时按请求顺序编号返回，失败项显式占位，杜绝图文错位。
- **工作流迭代工具节点并发**：批量插图等按设置的并行数并发执行，结果按序合并。
- **技能「限定工具」折叠选择器**：中文名勾选、悬停显示英文名，替代手写英文工具名。

### 修复
- 模型编辑弹窗切换服务商后保存不生效（弹回原服务商）。
- 文档渲染：剔除模型输出的说明文字/代码围栏污染页；打印时遮罩不再盖住文字。

### 移除
- 自动更新链路整体下线（含「关于」窗口的检查更新入口）；发布以 GitHub Release 为准。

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

## 说明 / 未完成
- **文档渲染走 chrome-headless-shell sidecar**（真 Chromium 打印管线：矢量文字、`@page` 分页、图片/字体保真）。首次使用联网下载（官方源 + 镜像回退，失败标记 24h 内不重试），离线/弱网时导出回退为自包含 HTML。
- Windows 端为首次发布，已知限制：不支持 PAC 自动配置代理；`.sh` 技能脚本无法在 Windows 执行；输出目录跟随 `%USERPROFILE%\Documents`（OneDrive 文档重定向的用户需注意）；Windows OCR 依赖系统已安装的 OCR 语言包。
