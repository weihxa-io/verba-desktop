# Verba 跨端重写 · 详细计划（PLAN）

本计划是 `verba-desktop` 的执行依据。**先读 `CONTRACTS.md`**（存储 schema / 消息桥 / 工具定义 / i18n / 资源）。

---

## 1. 目标与原则
- 把原生 macOS 版「知言 / Verba」（Swift，仓库 `/Users/weihaoxuan/Desktop/code/Verba`）用 **Tauri v2** 重写为
  **Windows + macOS 一套代码**的桌面应用。
- **纯移植**：行为、文案、数据格式与旧版一致；不加新功能。
- 宗旨：**性能好、占用磁盘小** → 系统 WebView、Rust 核心、无 Electron。
- 旧 Swift 仓**保留并行**，直到本仓达 parity 再归档。

## 2. 锁定决策
| 项 | 决定 |
|---|---|
| 外壳 | Tauri v2（Rust + 系统 WebView：WKWebView / WebView2） |
| 前端 | Svelte 5 + Vite + TypeScript |
| 类型联动 | specta / ts-rs |
| 存储 | `verba.sqlite` / `rag.sqlite`（schema 与旧版一致，见 CONTRACTS） |
| 密钥 | `keyring`（Keychain / 凭据管理器） |
| OCR | 分平台原生：mac Vision(`objc2-vision`) / win `Windows.Media.Ocr` |
| 搜索 | starry **sidecar 二进制**（不改写引擎）+ firecrawl/ddg/tavily/searxng/custom/webfetch |
| 消息区 | 复用旧版 `Resources/Transcript/*`，桥改 Tauri `emit`，图片走 `asset:` |
| 分发 | 开源免费；macOS ad-hoc 不公证；Windows 不签名；Win10+ |
| 更新 | `tauri-plugin-updater` + GitHub Releases |

## 3. 架构
```
┌──────────────────── Tauri v2 App ────────────────────┐
│ WebView (WKWebView / WebView2)                        │
│  ├─ Svelte UI：外壳/侧栏/对话/管理窗/设置             │
│  └─ 消息区：复用 Transcript(html/js/css)              │
│                 ↕ Tauri IPC (invoke / emit)           │
│ Rust 核心                                             │
│  ├─ 网络 SSE / 服务商模型 / 存储(sqlite) / 工具/工作区 │
│  ├─ RAG+向量+OCR / MCP / Agent / Skill / Workflow     │
│  └─ starry sidecar（子进程 + PORT 握手 + /search）    │
└───────────────────────────────────────────────────────┘
```

## 4. 技术选型（crate / 插件）
- Rust：`tokio`、`reqwest`(+`eventsource-stream`)、`serde`/`serde_json`、`rusqlite`(bundled)、`keyring`、
  `blake3`、`tracing`+`tracing-subscriber`、`tokio::process`、`objc2-vision`(mac)、`windows`(win, OCR/Job/WinHTTP)。
- Tauri 插件：`dialog fs opener shell store updater clipboard-manager global-shortcut notification single-instance window-state os`。
- 前端：`svelte` `vite` `typescript` `markdown-it` `dompurify`，类型由 `specta`/`ts-rs` 生成。

## 5. 模块移植映射（Swift → Rust）

**核心（Services + Models ≈13k 行）**
| 旧 (Swift) | 新 (Rust) |
|---|---|
| `LLMService` | `src/llm/`（SSE 客户端、流式事件、超时/取消、计时日志） |
| `ModelsStore` / `Provider` / `ModelConfig` | `src/providers/`（keyring 存取 Key） |
| `ConversationStore` / `VerbaDB` / `PersistKV` | `src/store/`（sqlite + kv + 旧 JSON 迁移） |
| `UsageStore` / `TraceStore` | `src/usage/` `src/trace/` |
| `Tools/*`（20+） | `src/tools/`（含 `ToolContext`/`ToolConfirmation`/`ToolPresentation`） |
| `Workspace/*`（进程/Job/diff/RunSession） | `src/tools/workspace*` |
| `RAG/*`（embedding/rag.sqlite/检索/图片/OCR/扫描） | `src/rag/` |
| `Search/*`（starry + 各提供方 + webfetch） | `src/search/` |
| `MCP/*` | `src/mcp/` |
| `Agent/*` / `Skills/*` / `Workflow/*` / `Guardrails/*` | 对应目录 |
| `CustomTools/*` | `src/customtools/` |
| `ConversationSummarizer` / `TokenEstimator` / `UpdateChecker` / `LogExporter` / `ImageStore` / `ImageService` / `FileContentLoader` | 对应模块 |

**前端（Views ≈7k 行）→ Svelte 组件**
- 外壳与对话：`ConversationSidebar`、对话视图、`InputBar`（输入法/拖放/粘贴）、`RunPanel`、`KnowledgeIngest HUD`、
  `Transcript`（复用 iframe）+ `TranscriptImageViewer`。
- 管理/编辑：RAG、Agent（管理/编辑/生成）、Skill（管理/编辑/生成）、Workflow、MCP（管理/编辑）、
  CustomTool（管理/编辑）、Guardrail、Tools 管理、Usage、Settings、About、RunTrace、WorkspaceSettings、UserMessageEdit。
- 主题：`AppTheme` 令牌 → CSS 变量；深浅色用 `prefers-color-scheme`。

## 6. IPC 命令（按领域分组，用 specta 生成 TS 类型）
`llm_chat / llm_cancel`、`conv_list / conv_get / conv_create / conv_delete / conv_rename / conv_set_* / msg_*`、
`provider_list / provider_upsert / provider_delete / model_* / key_*`、
`rag_*`（import/refresh/remove/roots/files/chunks/search/settings/ocr）、
`tool_*`（list/enable/policy）、`toolrun_*`（confirm/respond）、
`workspace_*`（root/allow/run/cancel/session）、
`mcp_*`（list/upsert/refresh/toolcall）、
`agent_*`/`skill_*`/`workflow_*`/`guardrail_*`/`summary_*`、
`search_*`（providers/config/test）、`usage_*`、`trace_get`、
`customtool_*`（crud/secret/crud/test）、
`window_open`(管理窗) / `theme_*` / `i18n_*`。
事件（Rust→前端）：`llm://delta`、`llm://reasoning`、`llm://tool-status`、`llm://done`、`tool://confirm`、
`ingest://progress`、`run://output`、`notice://show`、`update://available`。

## 7. 里程碑（逐里程碑交付，结束暂停等待确认）

### M0 脚手架 + 打通（1–2 周）
- 初始化 Tauri v2 工程（`src-tauri` + `src`），配置插件与 `capabilities`。
- 放好 starry sidecar（命名/`externalBin`），Rust 起子进程读 `PORT:` 并调 `/search` 打通。
- `rusqlite` 打开/创建 `verba.sqlite`；`keyring` 存取一个测试 Key。
- 复用 `Resources/Transcript/*`：iframe 载入 + `window.verba.*` 适配到 Tauri IPC；渲染一条消息。
- SSE 单轮对话打通（真实服务商）。
- mac / win 各出一份包（`.dmg` / NSIS `.exe`）跑通。
- **交付**：可运行的壳 + 单轮对话 + starry 搜索 + 打包脚本。

### M1 存储 / 模型 / 用量 / 轨迹（4–6 周）
- `store`：conversations/messages/usage/traces/kv 全套 + 旧 JSON 迁移（`PersistKV` 语义）。
- `providers`：服务商/模型 CRUD、Key 存取、`chatEndpoint` 组装、搜索/向量模型类型。
- `llm`：SSE 解析（`data:` / `[DONE]` / 心跳跳过 / 非 2xx 读 body）、取消保留已生成、计时埋点。
- 会话发送流程：预检索/RAG/工具循环/摘要裁剪（对齐旧 `ChatViewModel`）。
- `usage` / `trace`（轨迹持久化，每会话保留最近 20 条）。
- **交付**：能像旧版一样多轮对话并存库。

### M2 工具 / 工作区 / 自定义工具 / MCP（3–4 周）
- 内置工具全量（搜索/抓取/知识库/计算/换算/时区/存读文件/打开/工作流/技能脚本…）。
- 工作区：`ToolContext`、目录沙箱、`edit_file` 锚点替换、diff 生成、命令执行（mac `zsh -lc` / win `cmd`|`powershell`，
  Windows 用 **Job Object** 随进程回收）、运行面板输出流、Git 工具。
- 自定义工具：HTTP（响应提取路径 + 命名密钥占位 + 长度上限）+ 本地命令（工作目录策略 + useShell + 超时）。
- MCP：stdio + HTTP，`tools/list` / `tools/call`，工具名 `mcp__{slug}__{tool}`。
- **交付**：工作区可读写文件/跑命令，自定义工具与 MCP 可被模型调用。

### M3 RAG / 搜索 / 代理（3–5 周）
- `rag`：rag.sqlite（roots/files/chunks/file_images/notes）、导入文件/目录/Obsidian、hash 变更检测、
  Markdown 分块、向量检索（SIMD 点积）、图片缩略、**OCR 分平台**、启动后台扫描、整理进知识库（虚拟笔记）。
- `search`：starry sidecar + firecrawl/duckduckgo/tavily/searxng/custom/webfetch；触发模式（自动/每题必搜）；代理检测注入。
- **交付**：知识库可检索命中并回显来源/图片；联网搜索可用。

### M4 智能体层（2–3 周）
- `agent`（提示词+模型+工具+技能、规划、子代理委派、交接）、`skills`（SKILL.md、资源、脚本）、
  `workflow`（模型步骤+人工确认）、`guardrails`（输入/输出规则 + 工具审批策略）、`summary`（长对话压缩）。
- **交付**：Agent/Skill/Workflow/Guardrail 全可用。

### M5 前端 parity（6–8 周）
- 全部界面与旧版对齐：侧栏、对话、composer（输入法组合、拖放、粘贴图片/文件）、消息区、图片查看器、
  全部管理窗与编辑/生成弹窗、RunPanel、HUD、Usage、Settings、About、RunTrace、WorkspaceSettings、UserMessageEdit。
- 主题（CSS 变量，深浅色）、中英双语 i18n、快捷键、菜单/托盘、单实例、窗口状态。
- **交付**：功能与观感对齐旧版，双端一致。

### M6 收尾（3–4 周）
- 与旧版**对拍测试**（同库/同输入，逐功能核对）。
- 打包（mac `.dmg` ad-hoc、win NSIS `.exe` + 便携 zip）、`tauri-plugin-updater` + GitHub Releases + `latest.json`。
- 文档：本仓 README/PLAN/CONTRACTS、发布说明模板。
- **交付**：可发布的双端产物 + 自动更新通道。

## 8. CI（.github/workflows）
- 触发：push/PR + tag。
- 矩阵：`macos-latest` + `windows-latest`。
- 用 `tauri-apps/tauri-action` 构建并（tag 时）发布到 GitHub Releases（mac `.dmg`、win `.exe`/zip）。
- 前端 `npm ci && npm run build`；Rust `cargo check`/`cargo test`。

## 9. 风险与对策
1. **WebView 差异**（文本选择/滚动/输入法）：消息区沿用旧实现已验证；输入框用 `contenteditable`/`textarea` 做好 IME 测试。
2. **Windows 进程回收**：必须用 Job Object，否则命令子进程残留。
3. **starry sidecar 命名/Signing**：Tauri 需 target-triple 后缀命名；未签名的 sidecar 在 mac 上需保留可执行权限（打包脚本设置 0755）。
4. **OCR**：分平台实现 + 各自回归。
5. **代理**：mac `scutil --proxy`、win WinHTTP 两端都要测。
6. **无签名装机体验**：已接受；README 给出指引。
7. **parity 漂移**：以 `CONTRACTS.md` + 对拍测试为准，旧仓只读参考。

## 10. 参考文件（读旧仓实现时按此对照）
- 架构/流程：`Verba/ViewModels/ChatViewModel.swift`（发送、工具循环、预检索/RAG、计时）。
- SSE：`Verba/Services/LLMService.swift`。
- 存储：`Verba/Services/Persistence/{VerbaDB,PersistKV}.swift`、`Verba/Services/ConversationStore.swift`。
- 消息区桥：`Verba/Views/Transcript/{TranscriptController,TranscriptWebView,TranscriptHTML,TranscriptCSS}.swift` +
  `Verba/Resources/Transcript/{index.html,app.js,style.css}`。
- 工具/工作区：`Verba/Services/Tools/*`、`Verba/Services/Workspace/*`。
- RAG：`Verba/Services/RAG/*`。搜索：`Verba/Services/Search/*`。
- 自定义工具：`Verba/Services/CustomTools/*`、`Verba/Views/CustomToolManagerView.swift`。
