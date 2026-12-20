# 任务：把 verba-desktop（Tauri v2）对齐到当前 SwiftUI 版 Verba —— 重点是「工作流图形化重做」

## 背景
- 本仓：`verba-desktop`（Tauri v2 + Rust 核心 + Svelte 5 前端）。
- 参考实现（**只读、唯一权威**）：`/Users/weihaoxuan/Desktop/code/Verba`（SwiftUI 原生版，**当前版本**）。
- 现状：本仓已追到 SwiftUI 的 **0.5.0**（工作流为「扁平步骤」表单式编辑）。SwiftUI 版在 0.5.0 之后又做了**大规模工作流图形化重做**，本任务是把本仓**追平到当前**。
- 先读本仓 `AGENTS.md` / `PLAN.md` / `CONTRACTS.md`，**严格沿用其约束**（纯移植、Tauri+Rust+Svelte、契约一致、里程碑交付、双语文案、不擅自加功能/换栈）。

## 硬约束
- 技术栈不变：Tauri v2 / Rust / Svelte 5 / Tailwind / bits-ui。
- **纯移植**：行为、文案、数据格式与当前 SwiftUI 版一致。
- **数据契约**：可**新增**字段/表，不破坏既有字段；存储 schema 与 `CONTRACTS.md` 保持同步。
- 面向用户字符串走 i18n（中文为源，英文参照 `Verba/en.lproj/Localizable.strings`）。
- 先审后写、**逐里程碑交付、每阶段结束暂停等待确认**；每阶段给出改动清单 + `cargo check` + 前端构建结果。
- **实现手段对齐**：SwiftUI 版用 **React Flow（`@xyflow/react`）** 做画布。本仓是 Svelte，请用**同族的 `@xyflow/svelte`**（同一个 xyflow 项目，API 基本一致）——这是本次唯一建议新增的前端依赖；Rust 侧目录监听建议用 `notify` crate（跨平台，mac 走 FSEvents、Windows 走 ReadDirectoryChangesW）。**引入前先说明利弊并等待确认。**

## 本次核心：工作流子系统「扁平表单」→「DAG 节点画布」

### 1. 数据模型（对齐 `Verba/Models/WorkflowGraph.swift`）
- `GraphNode { id:String, type, title, position{x,y}, outputVar, config:<StepConfig>, toolIDs?, skillIDs?, iterates:Bool }`。
- 节点类型枚举：`start | llm | agent | tool | knowledge | transform | aggregator | ifElse | approval | end`。
- `StepConfig`（复用现本仓步骤的配置字段）：`prompt, agentID, modelConfigID, toolName, toolArguments, template, message, itemsExpression, itemVar, condition`。
- `GraphEdge { id, source, target, sourceHandle?, targetHandle?, branch? }`（`branch` 用于 If-Else 的 `true/false` 输出）。
- `WorkflowGraph { version, id, name, description, inputs:[WorkflowInput], modelConfigID?, workspacePath?, trigger?, nodes:[GraphNode], edges:[GraphEdge], subgraphs:[String: SubGraph] }`。
  - `SubGraph { nodes:[GraphNode], edges:[GraphEdge] }`；**子流程体扁平存放在 `subgraphs` 映射里（key=迭代节点 id），避免递归类型**。
  - **容错解码**：以上所有新增字段缺省可读（旧数据不崩）。
- 变量语义（引擎侧）：`{{input.键}}` / `{{键}}`（开始节点输入）、`{{输出变量}}`（上游节点）、迭代内 `{{item}}` / `{{index}}`；变量名限 `A-Za-z0-9_.-`；**不支持 `{{prev}}`**。

### 2. 执行引擎（对齐 `Verba/Services/Workflow/GraphRunner.swift`）
- **拓扑调度 + 并行**：入边全部完成的节点就绪，无依赖者可并行。
- **条件**：`ifElse` 求值（`contains / == / != / 真值`，**支持 `and`/`or` 及中文“且/或”**），只激活命中分支的出边；未走分支的下游自动 `skipped`。
- **迭代**：`iterates` 节点按 `itemsExpression` 逐项执行；若 `subgraphs[nodeId]` 有 body，则对每项**跑子图**（注入 `item`/`index`，`seedVars` 传递上游变量），否则退回对“本节点动作”逐项执行。
- **聚合**：`aggregator` 合并上游各节点输出。
- **人工确认**：`approval` 暂停等待确认。
- **工具**：`tool/knowledge` 节点经统一工具分发执行；**工具参数 JSON 要“JSON 感知渲染”**（先解析模板 JSON，对字符串值做变量替换后再序列化，避免多行/引号破坏 JSON）。
- **产物**：按 `runID` 归集 save_file/write_file/另存为 的产物。
- **终止**：丢弃产物、历史记 `cancelled`、不发完成通知。
- **状态回调**：每次节点状态切换**即时回调**（供画布逐次点亮；不要靠“读整块状态 diff”，会漏中途态）。子流程体的节点状态也要回传（单独集合 `subStatus`）。

### 3. 运行控制器 + 历史 + 存储
- **并行 + 排队**：每次运行 = **独立 runner + 图快照**；**同一工作流可多次并行**；并发上限（默认 3、可配置）超出排队；完成/失败**系统通知**。
- **运行 id 统一**：`ActiveRun.id == runner.runID`（= 历史记录 id），否则结束后按同 id 找不到记录。
- **历史**：写 `workflow_runs` 表，新增列 **`graph_json`**（运行时的图快照）与 **`artifacts_json`**；步骤记录含 `kind`（节点类型）、`parent`（所属迭代节点 id，用于子流程嵌套展示）。
- 契约：更新本仓 `CONTRACTS.md` 的 schema（`workflow_runs` 增列）与工作流图模型。

### 4. 前端（Svelte，用 `@xyflow/svelte`）
- **三栏**：第二栏=「我的/内置工作流」列表 **+「运行」列表（运行中置顶 + 历史在下）**；第三栏=**编辑器** 或 **两栏只读运行视图**。
- **编辑器**：`@xyflow/svelte` 画布 + **左侧调色板（可拖拽/点击加节点）** + **右侧检查器** + 顶栏（名称/标签/**保存/运行/设置/? 帮助/运行历史**）。
  - 节点渲染：类型图标 + 标题 + 状态色；**迭代节点显示「⊞ 子流程」徽标**（可双击进入子流程编辑）；**校验徽标**（缺模型/工具/非法 JSON 等，红/橙角标 + tooltip）。
  - 交互：拖拽连线、**悬停连线中点「×」删线**（或选中按 Delete）、自动布局、**跨容器移动**（把节点拖到迭代节点上移入子流程；检查器也可移入/移出）。
- **检查器**：按节点类型编辑；**工具节点：选工具→按工具 JSON Schema 自动填参数骨架 + 列出参数字段（名/类型/必填/说明）+ 可切「直接编辑 JSON」**；**可用变量**芯片一键插入；**条件构建器（变量+运算符+值，支持 且/或）**；智能体的限定工具/技能；迭代节点的列表表达式/项变量名 + 「编辑子流程」。
- **运行视图（只读两栏）**：左侧**只读画布**（图快照、仅缩放/平移、隐藏添加节点/小地图）+ 右侧**运行记录**（步骤时间线 + **判断走向** + 输出 + 产物；**自动滚动/跟随当前节点居中**；迭代节点可**下钻查看子流程**并实时着色）；顶栏 复制 / 另存为（txt/md/pdf/docx/xlsx/csv/pptx）/ 停止。
- **未保存提醒**：编辑器脏状态时切换工作流/运行项/分区 → 弹「保存/放弃/取消」。
- **图 JSON 导入/导出**；**? 填写帮助窗口**（变量 + 各节点填法 + 工具 JSON 示例）。
- **运行态桥**：Rust → 前端 `emit` 节点状态（`run.status`）、聚焦（`focus.node`）、加载图（`load.graph`，含 `readonly`、每节点 `iterates`）；前端 → Rust：`node.selected / node.enter / node.move / node.addRequest / graph.changed`。参照 `Verba/Views/WorkflowCanvasView.swift` 的桥协议。

### 5. 触发器（对齐 `Verba/Services/Workflow/WorkflowTriggerService.swift`）
- 支持 **定时 / 每天 / 目录变化**；应用运行期触发**图运行**。
- **目录变化用 FSEvents 语义**（Rust：`notify`）：**递归子目录**、**感知内容修改**、取**实际变动的那个文件**、**稳定后触发**（等文件大小/mtime 稳定约 1s）；合并窗口 ~0.6s + 每工作流 2s 去抖。
- **输入预填**：触发器里按**开始节点各输入**预填自动运行的值（存 `trigger.inputValues`）；**目录路径注入仅限「路径类型输入」（filePath/dirPath），绝不覆盖文本/单选等**；路径注入优先级最高。

### 6. 设置 / 其它
- 设置：**并发上限**、「**运行视图跟随当前节点**」开关（默认开）。
- 版本：把本仓版本与 `RELEASE_NOTES` 同步到与当前 SwiftUI 版一致的新版本号（如 0.6.0），并写发行说明。

## 里程碑建议（逐阶段暂停确认）
1. **M-A 契约/存储**：`workflow_runs` 增列（`graph_json/artifacts_json`）；步骤记录增 `kind/parent`；图模型存储；更新 `CONTRACTS.md`。
2. **M-B 引擎**：DAG 调度（并行/分支/迭代子图/聚合/确认）、JSON 感知工具参数、产物、终止、状态即时回调、子流程状态。
3. **M-C 运行层**：并行+排队控制器、运行 id 统一、历史、通知。
4. **M-D 前端画布**：接入 `@xyflow/svelte`，实现编辑器（调色板/连线/删除/自动布局/检查器/工具参数表/变量/条件构建器/校验徽标/子流程下钻/跨容器移动/导入导出/帮助）。
5. **M-E 运行视图 + 三栏 + 未保存提醒**。
6. **M-F 触发器（FSEvents 语义 + 输入预填）** + 设置 + 版本/文档。
7. 双端（mac/Windows）打包验证。

## 验收（与 SwiftUI 版对拍）
- 同一份 `verba.sqlite` / `rag.sqlite` 两端可互读；`workflow_runs` 结构一致。
- 手绘内置模板可加载运行；并行/排队/通知、产物、终止、条件走向、迭代子图、两栏运行视图、跟随居中、子流程下钻、拖拽加节点/删线/自动布局、工具参数表+自动 JSON、变量插入、条件构建器、导入导出、帮助、触发器（递归/内容修改/实际变动文件/稳定后触发/输入预填且不覆盖非路径输入）均与 SwiftUI 版一致。
- 中英切换、深浅色正常。

## 参考文件（SwiftUI 仓，按此对照）
- 模型：`Verba/Models/WorkflowGraph.swift`、`Verba/Models/Workflow.swift`
- 引擎/服务：`Verba/Services/Workflow/{GraphStore,GraphRunner,GraphRunController,WorkflowRunStore,WorkflowTriggerService,GraphValidator,WorkflowEditCoordinator}.swift`、`Verba/Services/ArtifactStore.swift`、`Verba/Services/Tools/ToolSchema.swift`
- 视图：`Verba/Views/{WorkflowSidebar,WorkflowGraphDetail,WorkflowRunView,WorkflowNodeInspector,WorkflowCanvasView,WorkflowHelpView}.swift`
- 画布前端（React Flow 版，可映射到 @xyflow/svelte）：`Verba/web/workflow-canvas/src/*`
- 存储：`Verba/Services/Persistence/VerbaDB.swift`（`workflow_runs` 结构）
- 设置：`Verba/App/SettingsView.swift`

---

# 增量对齐（0.6.1 之后，本次 SwiftUI 侧新增/修复 —— 请一并移植）

> 下列为「工作流图形化」之外的新能力与修复，行为/文案/数据契约需与当前 SwiftUI 版一致。

## A. 多模态模型配置 + 图文生成（正式功能）
- `ModelConfig` 新增：`supportsVision:Bool`（多模态输入，预留）、`imageSize:String?`（图片模型默认尺寸）；容错解码。
- 设置：对话模型可勾「支持图片输入（多模态）」；图片模型可选「默认尺寸」；模型区新增「**默认图片模型**」选择（存 `settings.imageModelID`）。
- **内置工具 `generate_image`**（仅当配置了默认图片模型才对模型暴露）：
  - 参数：`prompt`（必填）、`count`(1–8，单次总张数)、`prompts`(数组，逐张不同描述)、`aspect`(1:1/3:2/2:3/4:3/3:4/16:9/9:16→映射到上限内的适度尺寸)、`size`(可精确)、`save`(bool，仅用户明确要求保存时 true)。
  - 尺寸优先级：`size` > `aspect` > 模型默认 > `1024x1024`。
  - 调用「默认图片模型」的 `POST {baseURL}/v1/images/generations`（`model/prompt/n=1/size`），取 `b64_json` 优先、否则下载 `url`；落盘到应用私有 images 目录（PNG）。
  - **并发**：一次调用内按「并发上限」分块并发发出多张；`save=true` 时另存一份到「知言输出」；结果返回 markdown 图片 + **纯文本文件名清单**（供后续复用）。
  - 工具描述强调：**要多张必须在同一次调用用 count/prompts，不要拆多次调用**。
- **并发生成上限**：`tools.parallelLimit`（默认 3，范围 1–8，设置里可调）；同一轮里多个 `generate_image` 调用也并发执行（其余工具仍串行）。
- **上下文策略（关键）**：送模型的历史与滚动摘要中，图片 markdown **一律替换为 `[图片]` 占位**（不回传图片字节/不浪费 token）；图片文件名清单为纯文本、可保留，供复用。
- **对话内渲染**：消息 Markdown 支持 `![alt](url)` → 内联 `<img>`（本地经自定义 scheme 加载）；`generate_image` 的结果以**网格**展示（复用知识库命中图的样式），点击**在独立窗口**查看。
- **独立图片窗口**：新增单例窗口（轮播/缩放/ **保存图片**）；知识库命中图与生成图**共用**；图片右键 → 保存；`NSSavePanel` 另存（PNG/JPG）。
- **移除旧「.image 会话」**：删除 `ImageViewModel`、`ConversationKind`；`Conversation` 去 `kind`；左下角模型选择器仅列对话模型；`Message.imageLocalPath*` 保留为休眠列（不再写）。

## B. 渲染文档 `compose_document`（由模型写 HTML → 自包含文件）
- **去偏置**：工具只陈述能力；**输出格式由 `filename` 扩展名决定**：`.html` / `.pdf` / `.png` / `.jpg`；由模型据用户需求自选（不再规定"必须 pdf/html"）。
- 入参：`html`（主）、或 `pages`/`images`+`texts`（简易兜底）；`filename`（含扩展名）；`title`。
- **图片内联**：`<img src="{{img:文件名}}">`、裸文件名/`verba-file://…`、**以及 CSS `url(...)`** → 一律解析为本地文件并替换为 **base64 data URI**（自包含）。
- **PDF 渲染（重点，避免切图/错位）**：离屏 `WKWebView`（视口=**A4 的 CSS 像素 794×1123，即按 96dpi**）→ `createPDF` 得"长单页" → 用 JS 量出**页面级区块边界**，按 **A4 高度在边界处切分**（**超高块等比缩小塞进一页**）→ 输出 A4（595.28×841.89pt），缩放系数 `595.28/794`。**不要用 `NSPrintOperation`**（离屏会卡死）。
- **PNG/JPG**：把整段内容光栅化成一张图（适合海报/封面）。
- 无内置模板（版式完全由模型写 HTML 决定）。

## C. 工作流「绘本 / 批量配图」模板 = 图文并茂
- 步骤：`开始 → 拆分每页文字(LLM) → 每页画面提示词(LLM) → 逐页生成插图(generate_image，迭代) → 编写绘本 HTML(LLM，用每页文字+{{img:文件名}}) → compose_document 保存`。

## D. 工作流运行视图（修复 + 补充）
- 点「运行」**自动进入运行视图**（便于看进度/染色）。
- **节点实时染色**（依赖 runner 的**逐次** `onNodeStatus` 回调 → 桥 `run.status`）。
- **跟随居中**：运行中节点自动居中（设置项 `workflow.followRunning`，默认开；桥 `focus.node`）——**必须有调用方**，别只定义不调用。
- **运行历史列表"完成仍 loading"**：活动运行行与历史行**必须有不同身份（id）**（记录 id 与运行 id 相同；两条 ForEach 同 id 会被 UI 复用导致陈旧）——给活动行 id 加前缀+状态、历史行 id 加前缀。
- `GraphRunController.maxConcurrent` 读取下限钳制 ≥1。

## E. 工具设置可改
- 「工具调用最大轮数」「并发上限」用**可观察绑定**（值变更即时刷新），内置工具开关同理；不要用"读 UserDefaults 的普通 Binding + 无观察源"（会表现为"点不动"）。

## F. 其它约定
- 内置模板缓存按语言；新增内置图 id 必须唯一（列表按 id 去重防御）。
- 面向用户文案中英双语（英文参照 `Verba/en.lproj/Localizable.strings`）。

