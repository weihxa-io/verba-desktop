# 知言 / Verba（跨端桌面版）

**Windows + macOS 一套代码的原生桌面大模型对话客户端 · Cross-platform desktop LLM chat client**

调用任意 OpenAI 兼容接口。用 **Tauri v2 + Rust 核心 + 系统 WebView** 构建：体积小、性能好、无 Electron 运行时。

> 这是本项目从原生 macOS 版（Swift，仓库 `Verba`）**跨端重写**而来的版本，目标是 **Windows 与 macOS 共用一套代码**。当前处于重写进行中；功能以旧版为准，**纯移植、不加新功能**。

## 为什么是 Tauri
- 复用系统 WebView（macOS WKWebView / Windows WebView2）→ 安装包小（约 5–15MB）、内存低。
- Rust 核心承载网络、存储、工具、RAG、MCP 等全部逻辑。
- **消息区直接复用**旧版的 HTML/CSS/JS 渲染（`Resources/Transcript`）。

## 技术栈
- 外壳：Tauri v2（Rust + 系统 WebView）
- 前端：Svelte 5 + Vite + TypeScript
- 核心：Rust（tokio / reqwest / serde / rusqlite / keyring / blake3 / tracing）
- 类型联动：specta / ts-rs
- 搜索：内置 starry（作为 sidecar 二进制，见 `AGENTS.md`）

## 功能（与旧版一致）
流式对话、多服务商/多模型、联网搜索、**工作区（读写文件 / 命令 / diff / Git）**、思考过程、内置工具、
技能 Skills、智能体 Agents、MCP、护栏 + 人在环、工作流、本地知识库（RAG，含图片/OCR/笔记）、
自定义工具（HTTP/命令、密钥占位、响应提取）、运行详情（轨迹持久化）、用量统计、中英双语、深浅色。

## 目录
```
src-tauri/   Rust 核心 + Tauri 外壳
src/         前端（Svelte）
shared/      契约与测试向量
```
（详见 `AGENTS.md` 与 `PLAN.md`。）

## 开发
```bash
npm install
npm run tauri dev
```

### Windows 前置
- **Rust**（rustup，默认 `x86_64-pc-windows-msvc`）+ **Visual Studio C++ Build Tools**（MSVC + Windows SDK）。
- **Node.js** LTS。
- **WebView2 Runtime**：Win11 与较新 Win10 一般自带；否则安装 Evergreen WebView2 Runtime。
- 侧车二进制已随仓库提供：`src-tauri/binaries/starry-x86_64-pc-windows-msvc.exe`（打包时自动改名为 `starry.exe` 放到主程序旁）。

## 打包
```bash
npm run tauri build           # mac: .dmg（ad-hoc 签名）/ win: NSIS .exe
# Windows 也可用： pwsh scripts/build-windows.ps1
```
- macOS 为 ad-hoc 签名、未公证。首次打开若被拦截：右键「知言」→ 打开，或
  `xattr -dr com.apple.quarantine "/Applications/知言.app"`。
- Windows 未签名，首次运行会有 SmartScreen 提示，选择"仍要运行"。
- Windows 产物：`src-tauri\target\release\bundle\nsis\Verba_<版本>_x64-setup.exe`（及 `bundle\msi\`）；直接运行 `src-tauri\target\release\verba.exe` 亦可（同目录需有 `starry.exe`）。

### 平台能力对照
| 能力 | macOS | Windows |
| --- | --- | --- |
| 系统代理注入（LLM/搜索/嵌入/工具） | `scutil` | 注册表 `Internet Settings`（WinINet） |
| 图片 OCR | 随包 `verbocr`（Vision） | 系统 WinRT `Windows.Media.Ocr` |
| 命令执行 | `/bin/zsh -lc` | `cmd /C` |
| 结束进程（含子进程） | 直接 kill | `taskkill /T /F`（连进程树） |
| 密钥存储 | Keychain | 凭据管理器 |
| 附件文档解析（PDF/docx/xlsx/pptx） | 支持（纯 Rust；旧版 doc/rtf/odt 走 `textutil`） | 支持（纯 Rust；旧版格式暂不支持） |

> `save_file` / 运行页「另存为」可生成真正的 **docx / xlsx / pptx**（纯 Rust，zip+OOXML）；**pdf** 采用非嵌入 CJK CID 字体（`STSong-Light`/`UniGB-UCS2-H`），离线打开依赖阅读器自带中文字体。

## 数据与隐私
- 对话、用量、配置、运行轨迹存于本地 SQLite（`verba.sqlite`；知识库为独立的 `rag.sqlite`）。
- API Key / 密钥存系统凭据存储（macOS Keychain / Windows 凭据管理器）。
- 所有请求直连你配置的服务商；应用不收集、不上传任何数据。

## 相关仓库
- `Verba`：原生 macOS 版（Swift，参考与回退）。
- `starry`：内置本地搜索服务（Go 单二进制）。

## 许可
MIT
