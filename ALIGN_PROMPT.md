# 任务：把 verba-desktop（Tauri v2）从 0.5.0 追平到 0.7.1

## 背景 / 权威参考
- 本仓：`verba-desktop`（Tauri v2 + Rust + Svelte 5）。当前实现停在 SwiftUI 版 **0.5.0**（工作流为扁平步骤表单）。
- 参考实现（**只读、唯一权威**）：`/Users/weihaoxuan/Desktop/code/Verba`（SwiftUI 原生版，**当前 0.7.1**）。
- 先读本仓 `AGENTS.md` / `PLAN.md` / `CONTRACTS.md`，严格沿用其约束（纯移植、Tauri+Rust+Svelte、契约一致、里程碑交付、双语文案、不擅自加功能/换栈）。
- 本文件取代旧的 `ALIGN_PROMPT.md`。

## 硬约束（不变）
- 技术栈不变：Tauri v2 / Rust（tokio·reqwest·serde·rusqlite(bundled)·keyring·blake3·tracing）/ Svelte 5 / Vite / TS / specta·ts-rs。
- **纯移植**：行为、文案、数据格式与 0.7.0 一致；存储 schema 与 `CONTRACTS.md` 同步。
- 用户可见字符串走 i18n（中文为源，英文参照 `Verba/en.lproj/Localizable.strings`）。
- **格式化字符串含多个占位符时一律用位置参数 `%1$@ %2$d %3$@`**（翻译可能调换语序；非位置参数会按位置取参导致类型错位崩溃）。
- 先审后写、逐里程碑交付、每阶段暂停确认；每阶段给改动清单 + `cargo check` + 前端构建结果。
- 不引入无关第三方库；需引库先说明利弊并等确认。

## 一、数据契约变更（同步 `CONTRACTS.md`）
1. `conversations` 表 **新增列 `workspace_mode TEXT`**（值 `"plan"`/`"work"`/NULL；NULL 视为 `work`）。
2. `ModelConfig` 新增字段：`supportsVision: Bool`（默认 false，容错）、`imageSize: String?`（图片模型默认尺寸，容错）。
3. 新增/沿用设置键（KV/UserDefaults 等价物）：
   - `settings.imageModelID`（默认图片模型，uuid 字符串；空=未配置）
   - `tools.parallelLimit`（Int，默认 3，范围 1–8）
   - `workflow.followRunning`（Bool，默认 true）
   - `workspace.modeShortcut.key` / `.mods` / `.disabled`（快捷键；默认 `p` + command+shift）
4. `workflow_runs` 已是图式（`graph_json`/`artifacts_json` 列 + 步骤 `kind`/`parent`）——保持；步骤 `parent` = 所属迭代节点 id。
5. 图片接口：`POST {provider.baseURL}/v1/images/generations`，body `{model,prompt,n:1,size}`，响应取 `data[0].b64_json`（优先）否则 `data[0].url` 下载。

## 二、里程碑 A：工作流图形化重做（0.5.0 → 0.6.0，若尚未做）
> 详见旧 `ALIGN_PROMPT.md` 的“工作流子系统”章节；要点：
- 数据：`WorkflowGraph/GraphNode/GraphEdge/SubGraph/StepConfig/WorkflowNodeType`（对齐 `Verba/Models/WorkflowGraph.swift`、`Workflow.swift`）；子流程体扁平存 `subgraphs`；全部容错解码。
- 引擎（对齐 `GraphRunner.swift`）：拓扑调度+按依赖并行；`ifElse` 真分支（`and/or/且/或`，未走分支跳过）；迭代（`iterates` + `itemsExpression`，有 `subgraphs[nodeId]` 则跑子图并注入 `item`/`index`）；聚合；人工确认；工具参数 **JSON 感知渲染**；产物按 runID 归集；终止丢弃产物；**状态逐次即时回调**（另 `subStatus` 回传子流程体状态）。
- 运行控制器：每次运行=独立 runner+图快照；同工作流可并行；并发上限（默认 3，可配）、超出排队；完成/失败系统通知；**`ActiveRun.id == runner.runID`（=历史记录 id）**。
- 前端（用 `@xyflow/svelte`，需先说明利弊并等确认）：三栏；编辑器（调色板拖拽/点击加节点、删连线、自动布局、检查器、工具参数表+自动 JSON、变量芯片、条件构建器、校验徽标、跨容器移动、图导入导出、? 帮助）；**只读两栏运行视图**（图快照 + 运行记录：步骤/走向/输出/产物）。
- 触发器（对齐 `WorkflowTriggerService`）：定时/每天/目录变化；目录变化用 **`notify`(FSEvents 语义)**：递归、感知内容修改、取实际变动文件、**稳定后触发**（~1s，**时长可配**）；输入预填 `trigger.inputValues`；路径注入仅限路径类型输入。
- 内置模板：写作流水线 / 会议→行动项 / 资料型报告 / 单文件整理 / 综合示例 / 逐项整理（迭代子图）。

## 三、里程碑 B：0.6.0 / 0.6.1 收尾修复
1. **触发器“稳定后触发”时长可配**：`WorkflowTrigger.stableWaitSeconds`（Int，默认 1，0–10；0=立即）。
2. **迭代子流程产物并入父运行**：子流程体运行沿用父运行 id（`GraphRunner.artifactRunID`）。
3. **运行历史窗口加单条删除**（右键→删除，二次确认）。
4. **工具设置可改**：最大轮数 / 并发上限用可观察绑定（值变更即时刷新）；内置工具开关同理（勿用“读存储的普通绑定 + 无观察源”，会表现为点不动）。
5. **运行历史行“完成仍 loading”**：活动行与历史行**必须不同身份（id）**（记录 id 与运行 id 相同；两条列表同 id 会被 UI 复用导致陈旧）——活动行 id 加前缀+状态、历史行 id 加前缀。
6. **工作流“绘本/批量配图”模板改为图文并茂**：`开始 → 拆分每页文字(LLM) → 每页画面提示词(LLM) → 逐页生成插图(generate_image 迭代) → 编写绘本 HTML(LLM，用每页文字+图片) → compose_document 保存`。
7. **运行视图**：点「运行」**自动进入运行视图**；节点**实时染色**；运行中节点**跟随居中**（设置 `workflow.followRunning`，桥 `focus.node`）。

## 四、里程碑 C：0.7.0 新功能
### C1. 多模态模型配置 + 图文生成
- 设置：对话模型可勾「支持图片输入（多模态）」；图片模型可选「默认尺寸」；模型区新增「**默认图片模型**」选择。
- **内置工具 `generate_image`**（**仅当配置了默认图片模型时**才对模型暴露）：
  - 参数：`prompt`(必填)、`count`(1–8)、`prompts[]`(逐张不同描述)、`aspect`(1:1/3:2/2:3/4:3/3:4/16:9/9:16 → 映射到上限内的适度尺寸，如 3:2→1200x800、16:9→1344x768)、`size`(可精确)、`save`(bool)。
  - 尺寸优先级：`size` > `aspect` > 模型默认 `imageSize` > `1024x1024`。
  - 调「默认图片模型」的 `images/generations`，落盘为 PNG（应用私有 images 目录）；**并发**：一次调用内按 `tools.parallelLimit` 分块并发；`save=true` 时另存一份到「知言输出」。
  - 返回：markdown 图片 + **纯文本文件名清单**（供后续复用，勿重复生成）。
  - 描述强调：要多张必须在**同一次调用**用 count/prompts，不要拆多次调用。
  - 同一轮里多个 `generate_image` 调用**并发执行**（其余工具仍串行）。
- **上下文策略**：送入模型的历史与滚动摘要中，图片 markdown **一律替换为 `[图片]` 占位**（不回传字节/不浪费 token）；纯文本文件名清单保留。
- **对话内渲染**：消息 Markdown 支持 `![alt](url)` → 内联 `<img>`（本地经自定义 scheme/协议加载）；`generate_image` 结果以**网格**展示；点击**独立窗口**查看。
- **独立图片窗口**：轮播/缩放/ **保存图片**；知识库命中图与生成图**共用**；图片右键→保存；`保存面板` 另存（PNG/JPG）。
- **移除旧「.image 会话」**：`Conversation.kind` 去掉、左下角模型选择器仅列对话模型。

### C2. 渲染文档 `compose_document`（去偏置）
- **输出格式由 `filename` 扩展名决定**：`.html` / `.pdf` / `.png` / `.jpg`（由模型据需求自选，不做规定）。
- 入参：`html`（主）；或 `pages`/`images`+`texts`（简易兜底）；`filename`；`title`。
- **图片内联**：`<img src="{{img:文件名}}">`、裸文件名/`verba-file://…`、**以及 CSS `url(...)`** → 解析本地文件并替换为 **base64 data URI**（自包含）。
- **纸张/方向随文档**：解析 `@page { size: … }` → **A4/A3/A5/Letter/Legal/Tabloid** 及 **横/竖**（也支持 `宽x高` mm）；无 `@page` 时按内容宽度推断（>950px 视作横版），都无则 A4 竖版。页面 CSS 视口按 `pt × 96/72` 换算。`HTMLRenderer.paperSize(named:)` / `paperFromHTML(_:)`。
- **PDF 渲染方式见第六节（已定）：用 WebView 渲染 + “截图”捕获再合成 PDF**（**不要用 `createPDF`/`printToPDF`——离屏下它不绘制 `<img>`**）。
- **PNG/JPG**：把整段内容渲成一张图。
- **无内置模板**：版式完全由模型写 HTML 决定。

### C3. 工作区「计划 / 工作」模式（仅对话）
- 仅当会话**绑定工作区**时，输入栏出现「**计划 | 工作**」切换（自绘分段；选中段实心强调色+白字；生成中置灰不可点）。默认 `work`。
- **计划模式**：硬移除 `write_file/edit_file/delete_file/save_file/save_to_knowledge/generate_image/compose_document/run_workflow/open` + 自定义/MCP/技能脚本；**保留** 只读+搜索+`read_file/search_text/list_dir/git_status/git_diff`+**`run_command/run_task`**（靠现有审批）；**禁用子代理/交接**；`allowWrite=false`；执行层兜底拒绝被禁工具；系统提示：只调研规划、可跑只读命令、**结尾提示“如需执行请切换到工作模式”**。
- **工作模式**：正常执行，需确认的仍停下。
- **快捷键 ⌘⇧P** 切换（仅绑定工作区、且未在生成时生效），**可在设置自定义**（录制控件，存 key+mods）。
- 工作区清除时隐藏并重置为 `work`。

### C4. 字体下载 `fetch_font` + 内置技能库（0.7.1 新增）
- **内置工具 `fetch_font`**：模型按需索取指定字体（儿童体/萌体/手写体…）时下载并**内联进渲染文档**。
  - **CDN 镜像逐个回退**（fastly / gcore / jsdmirror / jsdelivr）并内置“字体名→路径”映射；jsdelivr 链接自动改写 host 到可用镜像。
  - **先查本地缓存**（按 slug，不联网/不弹确认/离线可用）；**仅当需要真正下载时才弹确认**（尊重“记住/策略”，避免双弹）；失败回退系统字体。
  - 落盘到应用私有 fonts 目录；设置新增「**字体**」区可查看/清空；渲染时把字体文件内联（扩展字体 MIME）。`FontStore.swift`、`Tools/FetchFontTool.swift`。
- **内置技能**：**绘本 / 图文册**（满幅插画 + 文字悬浮 + 页码 + 封面/封底 + 萌体 + A4 横/竖，含 `book.css`）＋ **翻译润色** / **摘要与笔记** / **数据分析**（各含中英 `SKILL.md`）。
- **从链接导入技能**：raw `SKILL.md` 直链或 **Git 仓库**（浅克隆后取其中 `SKILL.md`）。`Services/Skills/SkillWriter.swift`、`SkillStore.swift`、`Views/SkillManagerView.swift`。
- **工作流智能体节点真正生效 `skillIDs`/`toolIDs`**，并把技能附带文件提供给该节点（`GraphRunner.runAgent`）。
- **渲染打印中和**：分页式 HTML 注入 `@media print` 中和 body 间距/居中 + 缺 `@page` 补 `margin:0`，使浏览器“打印为 PDF”保持分页（`ComposeDocumentTool` / `book.css`）。

## 五、验收（与 0.7.1 对拍）
- 同一份 `verba.sqlite`/`rag.sqlite` 两端互读；`conversations.workspace_mode`、`ModelConfig` 新字段存在。
- 工作流：图形化编排、并行/排队/通知、产物、终止、条件走向、迭代子图、两栏运行视图（自动打开/染色/跟随）、触发器（FSEvents 语义+稳定时长可配+输入预填）、绘本模板图文并茂。
- 图文生成：`generate_image`（并发/比例/保存）、对话内网格、独立图片窗口、上下文 `[图片]` 占位。
- 渲染文档：模型写 HTML → 自包含 HTML/PDF/PNG/JPG；**图片（含 `<img>`）在 PDF/PNG 中可见**；**纸张/方向随 `@page`**（A4/A5/横竖…）；分页式文档逐页不跑位、不丢页。
- 字体：`fetch_font` 下载并内联（镜像回退、缓存命中不联网）、失败回退系统字体。
- 技能：内置绘本/翻译/摘要/数据分析可用；从链接导入；工作流智能体节点遵守技能/工具子集。
- 计划/工作模式：计划模式拒绝写入/产出、放行只读命令；工作模式按审批执行；⌘⇧P 可自定义。
- 中英切换、深浅色正常。

## 六、PDF 渲染方案（已定——务必按此实现）
**结论：用 WebView 渲染网页，再用“截图”捕获每页位图，合成 PDF；不要用 `createPDF`/`printToPDF`。**
根因（Swift 侧实测）：离屏 WebView 的 `createPDF` **完全不绘制 `<img>`**（即便预解码；表现为图片空白，`bigDraws=0`），也能画出 CSS 背景图——但这是陷阱，不可依赖。浏览器“打印为 PDF”在离屏同样有丢图风险。**唯一稳定的是对视图“截图”**（会渲染 `<img>`）。

参考实现：`Verba/Services/HTMLRenderer.swift` 的 `pdf()` / `pdfBySnapshots()` / `tallPDFData()` / `makeSnapshotWebView()` / `snapshot()`。

### Tauri/wry 落地要点
1. **渲染容器**：离屏（或隐藏）WebView 加载自包含 HTML。**创建时就设定最终尺寸**，加载后**绝不改 frame**（改 frame 会触发崩溃）。
2. **截图 API**（等价于 `WKWebView.takeSnapshot`）：macOS 用 `takeSnapshot`；Windows 用 **WebView2 `CapturePreviewAsync`**（经 `wry` 暴露或 `webview2-com`）；Linux/WebKitGTK 视能力而定。**按 2× 纸宽**截图以保清晰（输出像素≈纸宽×2）。
3. **等图片就绪**：注入 JS `await document.fonts.ready;` + `await Promise.all([...document.images].map(im=>im.decode().catch(()=>{})))`（**带超时兜底**），再截图。
4. **合成 PDF**：把每页位图绘入目标纸张大小的 PDF 页（用 Rust PDF 库如 `printpdf`，或 macOS `CGPDFContext`）。多页 = 顺序绘制。
5. **分页式文档**（每个 `.page` 一页，特征：含 `@page` 且 `class="page"` 或 `break-after:page`）：渲染时注入样式**只显示当前页**、逐页切换→截图→写 PDF；**逐页拍照**可彻底避免切片错位/丢页。
6. **非分页文档**：把 WebView 撑到**整段内容高度**（先量高）→ 截成**一张长图** → 建成“长单页 PDF” → 再按**内容块边界**切成多页（单块高>一页则等比缩小塞进一页）。PNG 海报即“长单页”光栅化。
7. **`evaluateJavaScript` 陷阱（JS↔宿主）**：若某桥接的 async `evaluateJavaScript` 返回**非可选**值，注入脚本**必须 `return true`**（用 IIFE 包裹），否则脚本返回 `undefined` 会内部强解包崩溃。
8. **图片内联**：`<img>`/CSS `url(...)` 一律替换为 **base64 data URI**（自包含，离线可渲染）。

> 旧“待定项”（下方删除/改写）已由本节取代。


## 七、参考文件（SwiftUI 仓，按此对照）
- 模型：`Verba/Models/{WorkflowGraph,Workflow,ModelConfig,Conversation,WorkspaceMode,Message}.swift`
- 引擎/服务：`Verba/Services/Workflow/{GraphStore,GraphRunner,GraphRunController,WorkflowRunStore,WorkflowTriggerService,GraphValidator,WorkflowEditCoordinator}.swift`、`Verba/Services/{ArtifactStore,ImageService,ImageStore,ImageExporter,HTMLRenderer,FontStore,DocumentTextWriter,ConversationSummarizer}.swift`、`Verba/Services/Tools/{GenerateImageTool,ComposeDocumentTool,FetchFontTool,BuiltinToolRegistry,ToolInvoker,ToolContext}.swift`、`Verba/Services/Skills/{SkillStore,SkillWriter}.swift`
- 视图：`Verba/Views/{ChatView,Workflow*,ImageViewerWindow,ShortcutRecorderView,SkillManagerView,SettingsView}.swift`、`Verba/App/{VerbaApp,SettingsView,AppNavigation}.swift`、`Verba/Views/Transcript/{MarkdownHTML,TranscriptHTML}.swift`
- 内置技能资源：`Verba/Resources/Skills/{picture-book,translate,summarize,data-analysis}/`（含 `SKILL.md`/`SKILL.en.md`、`picture-book/book.css`）
- 画布前端（React Flow，映射到 @xyflow/svelte）：`Verba/web/workflow-canvas/src/*`
- 存储：`Verba/Services/Persistence/VerbaDB.swift`
- 本地化：`Verba/en.lproj/Localizable.strings`

## 八、里程碑建议（逐阶段暂停确认）
1. **M-A 契约/存储**：`conversations.workspace_mode`；`ModelConfig` 新字段；设置键；同步 `CONTRACTS.md`。
2. **M-B 工作流图形化**（若尚未做）：数据/引擎/运行控制器/前端画布/运行视图/触发器/模板。
3. **M-C 图文生成**：多模态配置、`generate_image`、并发、上下文占位、对话内网格、独立图片窗口、保存。
4. **M-D 渲染文档**：`compose_document`（**按第六节已定方案：WebView 渲染＋截图合成 PDF**、纸张/方向随 `@page`、图片正确渲染）+ 去偏置。
5. **M-E 计划/工作模式** + 快捷键 + 设置。
6. **M-F 字体与技能（0.7.1）**：`fetch_font`（镜像/缓存/确认）+ FontStore/设置字体区；内置技能库（绘本/翻译/摘要/数据分析）+ 从链接导入；工作流智能体节点遵守技能/工具子集；渲染打印中和。
7. **M-G 收尾修复**（第三节）+ i18n 位置参数 + 文档/截图。
8. 双端（mac/Windows）打包验证。
