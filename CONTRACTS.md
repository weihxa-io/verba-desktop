# 契约（CONTRACTS）

平台无关的接口/数据契约。**两端实现必须严格遵循**，保证与旧版数据兼容、消息区可复用。

---

## 1. 本地存储 schema（与旧版完全一致）

数据库文件名：`verba.sqlite`（会话/用量/配置/轨迹）与 `rag.sqlite`（知识库），放在应用数据目录：
- macOS：`~/Library/Application Support/com.verba.verba/`
- Windows：`%APPDATA%\com.verba.verba\`（沿用 bundle id `com.verba.verba`，便于将来导入）

```sql
-- verba.sqlite
CREATE TABLE IF NOT EXISTS kv(store TEXT PRIMARY KEY, data BLOB);

CREATE TABLE IF NOT EXISTS conversations(
  id TEXT PRIMARY KEY, title TEXT, kind TEXT, model_config_id TEXT,
  created_at REAL, updated_at REAL, summary TEXT, summary_cutoff_message_id TEXT,
  agent_mode INTEGER, agent_id TEXT, workspace_path TEXT, knowledge_enabled INTEGER,
  workspace_mode TEXT);

CREATE TABLE IF NOT EXISTS messages(
  id TEXT PRIMARY KEY, conversation_id TEXT, ord INTEGER, role TEXT, content TEXT,
  tool_calls BLOB, tool_call_id TEXT, name TEXT, created_at REAL,
  image_local_path TEXT, image_width INTEGER, image_height INTEGER, status TEXT,
  duration REAL, derived_from_message_id TEXT, derivation TEXT, trace_run_id TEXT,
  tool_detail TEXT, reasoning TEXT, reasoning_tokens INTEGER,
  knowledge_sources BLOB, knowledge_scores BLOB, knowledge_images BLOB, knowledge_source_names BLOB);
CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, ord);

CREATE TABLE IF NOT EXISTS usage(
  id TEXT PRIMARY KEY, day REAL, provider_id TEXT, provider_name TEXT,
  model_config_id TEXT, model_name TEXT, prompt_tokens INTEGER, completion_tokens INTEGER, estimated INTEGER);
CREATE INDEX IF NOT EXISTS idx_usage_day ON usage(day);

CREATE TABLE IF NOT EXISTS traces(
  id TEXT PRIMARY KEY, conversation_id TEXT, started_at REAL, finished_at REAL, data BLOB);
CREATE INDEX IF NOT EXISTS idx_traces_conv ON traces(conversation_id, started_at);

CREATE TABLE IF NOT EXISTS workflow_runs(
  id TEXT PRIMARY KEY, workflow_id TEXT, name TEXT,
  started_at REAL, finished_at REAL, status TEXT,
  input_json TEXT, steps_json TEXT, final_output TEXT, artifacts_json TEXT, graph_json TEXT);
CREATE INDEX IF NOT EXISTS idx_wfrun_wf ON workflow_runs(workflow_id, started_at);
```

```sql
-- rag.sqlite
CREATE TABLE IF NOT EXISTS roots(id TEXT PRIMARY KEY, path TEXT, kind TEXT, addedAt REAL);
CREATE TABLE IF NOT EXISTS files(source TEXT PRIMARY KEY, rootID TEXT, relativePath TEXT, hash TEXT, chunkCount INTEGER);
CREATE TABLE IF NOT EXISTS chunks(id TEXT PRIMARY KEY, source TEXT, ord INTEGER, text TEXT, dim INTEGER, vector BLOB);
CREATE INDEX IF NOT EXISTS idx_chunks_source ON chunks(source);
CREATE TABLE IF NOT EXISTS file_images(source TEXT, ord INTEGER, ref TEXT);
CREATE INDEX IF NOT EXISTS idx_file_images_source ON file_images(source);
CREATE TABLE IF NOT EXISTS notes(source TEXT PRIMARY KEY, title TEXT, content TEXT, created_at REAL);
```

> 复合字段（`tool_calls` / `knowledge_*`）为 JSON 编码的 BLOB，字段顺序/类型参照旧仓 `VerbaDB.upsertMessage`。
> 迁移：旧版 `*.json`（conversations/messages/usage/rag.json 等）读取后写入对应表，旧文件改名 `.bak`。
>
> **0.7.0 增列/字段（容错，旧数据兼容）**：
> - `conversations.workspace_mode TEXT`：`"plan"`/`"work"`/NULL（NULL 视为 `work`）。
> - `ModelConfig`（KV `providers`）新增：`supportsVision: bool`（默认 false）、`imageSize: String?`。
> - 设置键（KV `settings`）：`imageModelID: String?`、`toolsParallelLimit: Int`（1–8，默认 3）、`workflowFollowRunning: Bool`（默认 true）、`workspaceModeShortcutKey/Mods/Disabled`（默认 `p` + cmd+shift）。

### 1b. 工作流契约

> 工作流已统一为**图式模型（DAG）**，扁平步骤已移除；契约见下「1c」及 1d。

### 1c. 图式工作流模型（DAG，对齐 Verba/Models/WorkflowGraph.swift）
- `WorkflowGraph { version, id, name, description, inputs: WorkflowInput[], modelConfigID?, workspacePath?, trigger?, nodes: GraphNode[], edges: GraphEdge[], subgraphs: {nodeId: SubGraph} }`
- `WorkflowNodeType = start|llm|agent|tool|knowledge|transform|aggregator|ifElse|approval|end`
- `GraphNode { id, type, title, position{x,y}, outputVar, config: StepConfig, toolIDs?, skillIDs?, iterates }`
- `GraphEdge { id, source, target, sourceHandle?, targetHandle?, branch? }`
- `SubGraph { nodes: GraphNode[], edges: GraphEdge[] }`（迭代节点体，扁平存放于 `subgraphs` 映射，避免递归）
- 变量：`{{input.键}}` / `{{键}}` / `{{输出变量}}` / 迭代内 `{{item}}` / `{{index}}`；名称限 `A-Za-z0-9_.-`；**不支持 `{{prev}}`**。
- 存储：用户图以 JSON 存 KV `workflowGraphs`（旧文件 `workflowGraphs.json`）；内置模板由代码提供（只读）。
- 一次性迁移：切换图式模型时清空旧「扁平」用户工作流（KV `workflows`）与运行历史，并写入标记 `workflow.graphModel.v1`。

## 2. starry 内置搜索契约（sidecar）
- 启动：`starry [-proxy URL] [-engines ...] ...`，就绪时向 **stdout** 打印唯一一行 `PORT:<n>`（日志全走 stderr）。
- 查询：`GET http://127.0.0.1:<port>/search?q=<query>&limit=<n>`（limit 默认 5，上限 20）。
- 响应：
```json
{ "results": [ { "title": "...", "url": "...", "snippet": "...", "content": "..." } ], "error": "可选" }
```
- Rust 侧：懒启动子进程 → 读 `PORT:` → HTTP 调用；注入系统代理（mac `scutil --proxy` / win WinHTTP）；App 退出时终止子进程。
- 二进制（Tauri sidecar 命名）放 `src-tauri/binaries/`：`starry-aarch64-apple-darwin`、`starry-x86_64-apple-darwin`、`starry-x86_64-pc-windows-msvc.exe`。

## 3. 消息区（Transcript）桥契约
消息区为独立 Web 资源（复用旧仓 `Verba/Resources/Transcript/*`）。宿主（Rust/前端）调用其中的 **JS API**，消息区通过 **事件**回调宿主。

**宿主 → 消息区（`window.verba.*`）**
| 方法 | 说明 |
|---|---|
| `setStrings({toBottom,copied})` | 注入文案 |
| `setVars(cssText)` | 注入 CSS 变量（仅强调色等） |
| `setAll(html)` | 整段重建（历史消息 HTML） |
| `upsert(id, html)` | 新增/替换某条消息（保留 details 展开态） |
| `remove(id)` | 移除某条消息 |
| `order(ids[])` | 校正可见消息顺序（流式文章恒在末尾） |
| `streamBegin(id, headHtml, placeholderText)` | 开始流式（幂等：同 id 替换） |
| `streamBlock(id, html)` | 追加一个已完成块（Markdown HTML） |
| `streamTail(id, text)` | 设置进行中尾部（纯文本） |
| `streamFinalize(id, html)` | 用完整 HTML 替换流式文章 |
| `setStatus(text\|null)` | 状态行（思考中/搜索中等，转圈 + 文案） |
| `setPinned(bool)` / `scrollToBottom()` | 贴底控制 |
| `tickDurations()` | 刷新耗时显示 |

**消息区 → 宿主（bridge 事件）**
`{type}`：`ready`（就绪，宿主据此 load）、`rendered`(count)、`error`(message)、`atBottom`(value)、
`edit`(id)、`retry`(id)、`trace`(id)、`reveal`(path)、`openURL`(url)、`openImage`(images[], index)。
> 适配：旧版经 `window.webkit.messageHandlers.bridge`；本仓改为 Tauri `emit`；本地图片由自定义 scheme 改 `asset:`（`convertFileSrc`）。

**视觉约定**：用户消息右对齐气泡；助手/工具消息左对齐带左侧竖线；消息区背景与主题由 CSS 变量 + `prefers-color-scheme` 控制。

## 4. 工具定义与命名
- 工具定义遵循 OpenAI function-calling：`{ name, description, parameters(JSON Schema) }`。
- 内置工具名与旧版一致（`list_dir`、`search_text`、`read_file`、`edit_file`、`write_file`、`delete_file`、
  `run_command`、`run_task`、`git_status`、`git_diff`、`search_web`、`web_fetch`、`search_knowledge`、
  `save_to_knowledge`、`calculator`、`unit_convert`、`timezone_convert`、`save_file`、`open`、`run_workflow`、
  `load_skill`、`read_skill_resource`、`run_skill_script`、`todo_write`、`delegate`、`handoff` …）。
- **自定义工具**暴露名：`custom__<sanitized_name>`。
- **MCP 工具**暴露名：`mcp__<server_slug>__<tool>`。

## 5. i18n 与文案
- 中文为源；英文译文参照旧仓 `Verba/en.lproj/Localizable.strings`。
- 前端统一 `t(key)`；Rust 侧面向用户/模型的文本也需双语（参照旧仓 `L()` / `toolText()` 用法）。
- 品牌名随语言：中文「知言」/ 英文「Verba」（窗口/应用菜单名保持 Verba）。

## 6. 需从旧仓拷贝的资产
- `Verba/Resources/Transcript/{index.html,app.js,style.css,logo.png}`
- 品牌图：`docs/assets/logo.png`（及 `Verba` 内其它图标）
- i18n 源：`Verba/en.lproj/Localizable.strings`（转本仓 i18n）
- 可参考的测试服务：`Verba/scripts/customtools-test-server.py`（自定义工具 HTTP 测试）

## 7. 自定义工具占位符标准（沿用旧版）
- `{参数名}`：模型提供的参数。
- `{{secret:名称}}`：命名密钥（Keychain / 凭据管理器）。
- `{{workspace}}` / `{{cwd}}` / `{{home}}`：路径占位。
- 响应提取路径：简单子集 `a.b.c` / `a[0].b`；留空=原始响应；未命中回退原始响应。

## 8. 前缀缓存通用纪律（prompt cache）

DeepSeek / OpenAI 兼容服务的提示词缓存按请求前缀**逐字节匹配**（system → 消息序列 → 工具定义）。命中部分按约 1/10 计价且延迟更低。为保证前缀可缓存，所有动态内容遵守：

1. **system 与消息序列一旦发送过，永不改动其字节**；只允许在尾部追加新消息。
2. **禁止把任何逐轮变化的动态内容放进 system 头部**（当前时间、天气、随机数等一律不行）。
3. **动态内容的注入方式**：按事件时刻固化、随消息/节点走——
   - Chat：每条 user 消息在**请求 payload 序列化时**按其 `created_at` 现算时间 marker（`[消息时间：YYYY-MM-DD 星期三 HH:MM UTC+8]`，不入库）。同一消息同一语言/时区下字节恒定。
   - Workflow：run 开始时固化一次时间上下文进变量池（`date/weekday/time/datetime/now`），迭代子图透传；`.llm/.agent` 节点首条 user 消息末尾追加 `[当前时间：…]`（run 内一致）。
4. **容忍的一次性 miss**：语言切换（marker 文案变化）、时区变更、`[较早对话已省略]` 翻转、历史跨预算线裁剪、摘要更新、工具/技能开关变化——均会使缓存 miss 一次，之后恢复；属功能固有，不算违规。
5. **缓存观测**：解析 DeepSeek `usage.prompt_cache_hit_tokens / prompt_cache_miss_tokens` 与 OpenAI `usage.prompt_tokens_details.cached_tokens`，逐轮输出到 `verba_lib::llm` 日志；对拍标准：同会话第二轮请求 hit ≈ system + 全部旧历史长度。
