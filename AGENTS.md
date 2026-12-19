# AGENTS.md — 知言 / Verba（跨端桌面版）

本文件是本仓库（`verba-desktop`）的工作约定与上下文，opencode 启动时会自动加载。
**先读 `PLAN.md`（完整计划）与 `CONTRACTS.md`（接口/数据契约），再动手。**

## 项目定位
把现有原生 macOS 应用「知言 / Verba」**跨端重写**为 **Tauri v2** 桌面应用（Windows + macOS 一套代码），
**纯移植、不加新功能**。宗旨：**性能好、占用磁盘小**（因此用系统 WebView，不用 Electron）。
参考实现（只读、保留并行）：`/Users/weihaoxuan/Desktop/code/Verba`（Swift）。
starry 搜索服务：`/Users/weihaoxuan/Desktop/code/starry`（含 `starry-arm64`、`starry-amd64`、`starry.exe`）。

## 技术栈（硬约束，不要替换）
- 外壳：**Tauri v2**（Rust 核心 + 系统 WebView：macOS WKWebView / Windows WebView2）
- 核心：**Rust**（`tokio` `reqwest` `serde` `rusqlite`(bundled) `keyring` `blake3` `tracing`）
- 前端：**Svelte 5 + Vite + TypeScript**
- 类型联动：**specta / ts-rs**（Rust 结构 → TS 类型，禁止手动维护两份类型）
- Markdown：`markdown-it` + `DOMPurify`
- Tauri 插件：`dialog fs opener shell store updater clipboard-manager global-shortcut notification single-instance window-state os`

## 目录结构（严格遵守）
```
verba-desktop/
├─ src-tauri/
│  ├─ src/{main,lib}.rs
│  ├─ src/commands/            # 仅做参数校验 + 调用领域模块，按领域分文件
│  ├─ src/llm/                 # SSE 客户端、流式事件、请求组装、计时
│  ├─ src/providers/           # 服务商 / 模型（keyring 存 Key）
│  ├─ src/store/               # verba.sqlite + kv + 旧 JSON 迁移
│  ├─ src/rag/                 # rag.sqlite、embedding、检索、图片、OCR、后台扫描
│  ├─ src/tools/               # 内置工具 + 工作区/进程/diff/run panel/git
│  ├─ src/customtools/         # HTTP/命令工具 + 命名密钥 + 提取/占位
│  ├─ src/mcp/                 # stdio + http JSON-RPC
│  ├─ src/{agent,skills,workflow,guardrails,summary}/
│  ├─ src/search/              # starry sidecar 管理 + firecrawl/ddg/tavily/searxng/custom/webfetch
│  ├─ src/{usage,trace,update,logging}/
│  ├─ src/platform/            # keyring/reveal/open/proxy/ocr 跨平台封装
│  ├─ binaries/                # starry sidecar（见下）
│  ├─ capabilities/  tauri.conf.json  Cargo.toml
├─ src/                        # 前端
│  ├─ {shell,chat,transcript,managers,theme,i18n,ipc,types}/
├─ shared/                     # 契约与测试向量
└─ .github/workflows/
```

## starry（sidecar，禁止改写其引擎）
- 三份二进制按 Tauri 命名放入 `src-tauri/binaries/`：
  - `starry-aarch64-apple-darwin`（← `starry-arm64`）
  - `starry-x86_64-apple-darwin`（← `starry-amd64`）
  - `starry-x86_64-pc-windows-msvc.exe`（← `starry.exe`）
- 在 `tauri.conf.json` 的 `bundle.externalBin` 声明 `binaries/starry`。
- Rust 照搬参考实现 `StarryService` 的逻辑：懒启动子进程 → 读 stdout 首行 `PORT:<n>` →
  调 `http://127.0.0.1:<port>/search?q=&limit=`；注入系统代理（mac 走 scutil、win 走 WinHTTP）；退出时终止子进程。

## 编码规范
- **纯移植**：行为、文案、数据格式与原 Mac 版一致；不要擅自改 UI 结构或加功能。
- 面向用户的字符串一律走 i18n `t()`；中文为源，英文为译文（参照旧仓 `Verba/en.lproj/Localizable.strings`）。
- 关键逻辑加简短中文注释，不要逐行注释。
- 错误类型实现可读消息；网络/工具错误转为可读文本返回给模型（不 panic）。
- 存储 schema 必须与 `CONTRACTS.md` 完全一致。
- 不引入无关第三方库；需要引库（Markdown 除外已批准）先说明利弊。

## 构建 / 运行（目标命令）
```bash
npm install
npm run tauri dev            # 桌面开发运行
npm run tauri build          # 打包（mac .dmg / win NSIS .exe）
cd src-tauri && cargo check  # Rust 语法检查
```
CI：GitHub Actions 矩阵 `macos-latest` + `windows-latest`，用 `tauri-action`。

## 里程碑（详见 PLAN.md）
M0 脚手架+打通 → M1 存储/模型/用量/轨迹 → M2 工具/工作区/自定义工具/MCP →
M3 RAG/搜索/代理 → M4 Agent/Skill/Workflow/Guardrail/摘要 → M5 前端 parity → M6 QA/打包/更新/文档。
**逐里程碑交付，每个里程碑结束暂停等待确认。每个文件输出完整内容。**

## 分发设定
- 开源免费版；**macOS：ad-hoc 签名、不公证**（发行说明含右键打开 / `xattr -dr com.apple.quarantine` 指引）。
- **Windows：不签名**（接受 SmartScreen 提示）；Win10+。
- 自动更新：`tauri-plugin-updater` + GitHub Releases + `latest.json`。

## 不要做
- 不要用 Electron / 其它跨端框架（已定 Tauri）。
- 不要改写 starry 引擎（沿用二进制）。
- 不要改存储 schema、不要重命名契约字段（保证与旧版数据兼容）。
- 不要删除旧仓 `Verba`（它继续维护，作为对照与回退）。
