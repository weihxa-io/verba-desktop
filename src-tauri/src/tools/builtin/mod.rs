//! 内置工具清单与元数据。执行实现见各子模块。

pub mod command;
pub mod file;
pub mod git;
pub mod utility;
pub mod web;

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::i18n::t;
use crate::progress::Reporter;
use crate::tools::args;
use crate::tools::context::ToolContext;
use crate::tools::definition::*;
use crate::workspace::commands::WorkspaceCommandConfig;

/// 工具审批策略
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ToolPolicy {
    Auto,
    Ask,
    Deny,
}

impl Default for ToolPolicy {
    fn default() -> Self {
        ToolPolicy::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    ListDir,
    SearchText,
    ReadFile,
    WriteFile,
    EditFile,
    DeleteFile,
    SaveFile,
    Open,
    RunCommand,
    RunTask,
    GitStatus,
    GitDiff,
    Calculate,
    UnitConvert,
    TimezoneConvert,
    WebSearch,
    WebFetch,
    SearchKnowledge,
    SaveToKnowledge,
    GenerateImage,
    ComposeDocument,
    FetchFont,
}

impl Builtin {
    /// 全部内置工具（顺序即设置页展示顺序）
    pub const ALL: &'static [Builtin] = &[
        Builtin::WebSearch,
        Builtin::WebFetch,
        Builtin::SearchKnowledge,
        Builtin::Calculate,
        Builtin::UnitConvert,
        Builtin::TimezoneConvert,
        Builtin::SaveFile,
        Builtin::SaveToKnowledge,
        Builtin::ListDir,
        Builtin::SearchText,
        Builtin::ReadFile,
        Builtin::EditFile,
        Builtin::WriteFile,
        Builtin::DeleteFile,
        Builtin::RunCommand,
        Builtin::RunTask,
        Builtin::GitStatus,
        Builtin::GitDiff,
        Builtin::Open,
        Builtin::GenerateImage,
        Builtin::ComposeDocument,
        Builtin::FetchFont,
    ];

    pub fn from_name(name: &str) -> Option<Builtin> {
        Builtin::ALL.iter().copied().find(|t| t.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Builtin::ListDir => "list_dir",
            Builtin::SearchText => "search_text",
            Builtin::ReadFile => "read_file",
            Builtin::WriteFile => "write_file",
            Builtin::EditFile => "edit_file",
            Builtin::DeleteFile => "delete_file",
            Builtin::SaveFile => "save_file",
            Builtin::Open => "open",
            Builtin::RunCommand => "run_command",
            Builtin::RunTask => "run_task",
            Builtin::GitStatus => "git_status",
            Builtin::GitDiff => "git_diff",
            Builtin::Calculate => "calculate",
            Builtin::UnitConvert => "unit_convert",
            Builtin::TimezoneConvert => "timezone_convert",
            Builtin::WebSearch => "web_search",
            Builtin::WebFetch => "web_fetch",
            Builtin::SearchKnowledge => "search_knowledge",
            Builtin::SaveToKnowledge => "save_to_knowledge",
            Builtin::GenerateImage => "generate_image",
            Builtin::ComposeDocument => "compose_document",
            Builtin::FetchFont => "fetch_font",
        }
    }

    pub fn display_name(self) -> String {
        match self {
            Builtin::ListDir => t("列出目录", "List directory"),
            Builtin::SearchText => t("搜索文本", "Search text"),
            Builtin::ReadFile => t("读取文件", "Read file"),
            Builtin::WriteFile => t("写入文件", "Write file"),
            Builtin::EditFile => t("编辑文件", "Edit file"),
            Builtin::DeleteFile => t("删除文件", "Delete file"),
            Builtin::SaveFile => t("保存到文件", "Save to file"),
            Builtin::Open => t("打开链接或文件", "Open link or file"),
            Builtin::RunCommand => t("运行命令", "Run command"),
            Builtin::RunTask => t("构建 / 测试 / 运行", "Build / Test / Run"),
            Builtin::GitStatus => t("Git 状态", "Git status"),
            Builtin::GitDiff => t("Git 差异", "Git diff"),
            Builtin::Calculate => t("数学计算", "Calculator"),
            Builtin::UnitConvert => t("单位换算", "Unit convert"),
            Builtin::TimezoneConvert => t("时区换算", "Time zone convert"),
            Builtin::WebSearch => t("联网搜索", "Web search"),
            Builtin::WebFetch => t("网页抓取", "Web fetch"),
            Builtin::SearchKnowledge => t("检索知识库", "Search knowledge"),
            Builtin::SaveToKnowledge => t("存入知识库", "Save to knowledge"),
            Builtin::GenerateImage => t("生成图片", "Generate image"),
            Builtin::ComposeDocument => t("生成文档", "Compose document"),
            Builtin::FetchFont => t("下载字体", "Download font"),
        }
        .to_string()
    }

    pub fn enabled_by_default(self) -> bool {
        matches!(
            self,
            Builtin::ListDir
                | Builtin::SearchText
                | Builtin::ReadFile
                | Builtin::WriteFile
                | Builtin::EditFile
                | Builtin::DeleteFile
                | Builtin::RunCommand
                | Builtin::RunTask
                | Builtin::GitStatus
                | Builtin::GitDiff
                | Builtin::Calculate
                | Builtin::UnitConvert
                | Builtin::TimezoneConvert
                | Builtin::WebSearch
                | Builtin::WebFetch
                | Builtin::SearchKnowledge
                | Builtin::SaveToKnowledge
                | Builtin::GenerateImage
                | Builtin::ComposeDocument
                | Builtin::FetchFont
        )
    }

    /// 是否受聊天页「联网搜索」总开关约束
    pub fn gated_by_search(self) -> bool {
        matches!(self, Builtin::WebSearch)
    }

    /// 是否需先配置「默认图片模型」才对模型暴露（generate_image）。
    pub fn requires_image_model(self) -> bool {
        matches!(self, Builtin::GenerateImage)
    }

    pub fn default_policy(self) -> ToolPolicy {
        match self {
            Builtin::WriteFile | Builtin::EditFile | Builtin::DeleteFile | Builtin::RunCommand
            | Builtin::RunTask => ToolPolicy::Ask,
            _ => ToolPolicy::Auto,
        }
    }

    pub fn definition(self) -> serde_json::Value {
        match self {
            Builtin::ListDir => tool_def(
                self.name(),
                t(
                    "列出当前工作区内某个目录下的文件与子目录（不递归）。路径相对于工作区根目录，省略则列出根目录。",
                    "List files and subfolders of a directory inside the current workspace (non-recursive).",
                ),
                serde_json::json!({ "path": string_prop("相对工作区根目录的路径，省略则列出根目录") }),
                &[],
            ),
            Builtin::SearchText => tool_def(
                self.name(),
                t(
                    "在当前工作区的文本文件里检索关键字或正则，返回「相对路径:行号: 内容」。默认忽略大小写；可用 regex=true 指定正则。",
                    "Search text files in the current workspace for a keyword or regex; returns \"relativePath:line: text\".",
                ),
                serde_json::json!({
                    "query": string_prop("要检索的关键字或正则"),
                    "path": string_prop("相对工作区根目录的子目录，省略为整个工作区"),
                    "extensions": string_prop("可选，限定扩展名，逗号分隔不含点，如 swift,md"),
                    "regex": boolean_prop("可选，true 表示把 query 当作正则"),
                    "case_sensitive": boolean_prop("可选，是否区分大小写（默认否）"),
                }),
                &["query"],
            ),
            Builtin::ReadFile => tool_def(
                self.name(),
                t(
                    "读取文本文件的内容。优先使用相对工作区根目录的路径；也接受绝对路径。可用 offset/limit 读取部分内容。",
                    "Read the contents of a text file. Prefer a path relative to the workspace root; absolute paths are accepted.",
                ),
                serde_json::json!({
                    "path": string_prop("文件路径：相对工作区根目录，或绝对路径（支持 ~ 开头）"),
                    "offset": integer_prop("可选，起始行号（从 1 开始）"),
                    "limit": integer_prop("可选，读取的最大行数"),
                }),
                &["path"],
            ),
            Builtin::WriteFile => tool_def(
                self.name(),
                t(
                    "把内容写入工作区内的文件：文件不存在则创建，存在则整体覆盖。路径相对工作区根目录。",
                    "Write content to a file in the workspace: create if missing, otherwise overwrite.",
                ),
                serde_json::json!({
                    "path": string_prop("相对工作区根目录的文件路径"),
                    "content": string_prop("要写入的完整内容"),
                }),
                &["path", "content"],
            ),
            Builtin::EditFile => tool_def(
                self.name(),
                t(
                    "对工作区内的文本文件做精确替换：把 old_string 替换为 new_string。默认要求唯一匹配，否则设 replace_all=true。",
                    "Make a precise edit: replace old_string with new_string. old_string must match exactly and occur once unless replace_all=true.",
                ),
                serde_json::json!({
                    "path": string_prop("相对工作区根目录的文件路径"),
                    "old_string": string_prop("要被替换的原文（需精确匹配）"),
                    "new_string": string_prop("替换后的新内容"),
                    "replace_all": boolean_prop("可选，true 表示替换全部匹配"),
                }),
                &["path", "old_string", "new_string"],
            ),
            Builtin::DeleteFile => tool_def(
                self.name(),
                t(
                    "删除工作区内的一个文件（不可恢复）。仅用于用户明确要求删除时；不要删除目录。",
                    "Delete a file in the workspace (irreversible). Use only when the user explicitly asks.",
                ),
                serde_json::json!({ "path": string_prop("相对工作区根目录的文件路径") }),
                &["path"],
            ),
            Builtin::SaveFile => tool_def(
                self.name(),
                t(
                    "把一段文本内容保存为本地文件，保存到用户的「知言输出」目录。可指定 filename 与 format。",
                    "Save text as a local file into the user's output folder. filename and format are optional.",
                ),
                serde_json::json!({
                    "content": string_prop("要保存的完整文本内容"),
                    "filename": string_prop("文件名（可选，不含路径），如 今日新闻.md"),
                    "format": string_prop("可选，文件扩展名（如 md/txt/json）"),
                }),
                &["content"],
            ),
            Builtin::Open => tool_def(
                self.name(),
                t(
                    "用系统默认程序打开一个网址或本地文件。",
                    "Open a URL or local file with the system's default app.",
                ),
                serde_json::json!({ "target": string_prop("网址（http/https）或本地文件路径，支持 ~ 开头") }),
                &["target"],
            ),
            Builtin::RunCommand => tool_def(
                self.name(),
                t(
                    "在当前工作区根目录下执行一条 shell 命令，并返回其输出（会请你确认）。",
                    "Run a shell command in the workspace root and return its output (you will be asked to confirm).",
                ),
                serde_json::json!({
                    "command": string_prop("要执行的完整 shell 命令"),
                    "timeout": integer_prop("可选，超时秒数（默认 300）"),
                }),
                &["command"],
            ),
            Builtin::RunTask => tool_def(
                self.name(),
                t(
                    "在工作区执行一个语义化动作：build / test / run / lint。命令依据项目类型自动探测。",
                    "Run a semantic action in the workspace: build, test, run, or lint.",
                ),
                serde_json::json!({
                    "action": {
                        "type": "string",
                        "enum": ["build", "test", "run", "lint"],
                        "description": "要执行的动作",
                    },
                    "timeout": integer_prop("可选，超时秒数（默认 300）"),
                }),
                &["action"],
            ),
            Builtin::GitStatus => tool_def(
                self.name(),
                t(
                    "查看当前工作区的 Git 状态：当前分支与已修改/新增/删除的文件列表。",
                    "Show the Git status of the current workspace.",
                ),
                serde_json::json!({}),
                &[],
            ),
            Builtin::GitDiff => tool_def(
                self.name(),
                t(
                    "查看当前工作区的 Git 差异（未提交的改动）。可传 staged=true 或 path。",
                    "Show the Git diff of the current workspace. Use staged=true or path.",
                ),
                serde_json::json!({
                    "staged": boolean_prop("可选，true 表示查看已暂存的改动"),
                    "path": string_prop("可选，相对工作区根目录的路径，限定单个文件"),
                }),
                &[],
            ),
            Builtin::Calculate => tool_def(
                self.name(),
                t(
                    "当你需要进行精确的数学运算（加减乘除、括号、小数）时调用本工具。expression 只能包含数字与 + - * / ( ) 及空格。",
                    "Call this tool for accurate arithmetic (+, -, *, /, parentheses, decimals). expression may contain only numbers and + - * / ( ) and spaces.",
                ),
                serde_json::json!({ "expression": string_prop("数学表达式，如 (12.5 + 3) * 2 / 4") }),
                &["expression"],
            ),
            Builtin::UnitConvert => tool_def(
                self.name(),
                t(
                    "当需要进行单位换算时调用。支持长度、重量、温度以及常见货币代码之间的换算。",
                    "Call this tool to convert units: length, weight, temperature, and common currency codes.",
                ),
                serde_json::json!({
                    "value": number_prop("要换算的数值"),
                    "from": string_prop("源单位或货币代码，如 km、lb、c、USD"),
                    "to": string_prop("目标单位或货币代码，如 mi、kg、f、CNY"),
                }),
                &["value", "from", "to"],
            ),
            Builtin::TimezoneConvert => tool_def(
                self.name(),
                t(
                    "把某个时间从一个时区换算到另一个时区。时区用 IANA 标识或 UTC 偏移（如 UTC+8）。time 省略时使用当前时间。",
                    "Convert a time from one time zone to another using IANA identifiers or UTC offsets.",
                ),
                serde_json::json!({
                    "time": string_prop("源时间，格式 yyyy-MM-dd HH:mm；省略则用当前时间"),
                    "fromTZ": string_prop("源时区，如 Asia/Shanghai 或 UTC+8"),
                    "toTZ": string_prop("目标时区，如 America/New_York 或 UTC-5"),
                }),
                &["fromTZ", "toTZ"],
            ),
            Builtin::WebSearch => tool_def(
                self.name(),
                t(
                    "当需要最新信息、实时数据、或涉及具体事实但你无把握时，调用本工具进行网络搜索。query 应为精简关键词。",
                    "Call this tool to search the web for the latest information or concrete facts. Use concise keywords.",
                ),
                serde_json::json!({ "query": string_prop("搜索关键词，尽量精简准确") }),
                &["query"],
            ),
            Builtin::WebFetch => tool_def(
                self.name(),
                t(
                    "当用户给出一个具体网址、或你需要阅读某个已知 URL 的完整内容时，调用本工具抓取该网页正文。",
                    "Fetch the page text of a specific URL.",
                ),
                serde_json::json!({ "url": string_prop("要抓取的网页地址（需以 http/https 开头）") }),
                &["url"],
            ),
            Builtin::SearchKnowledge => tool_def(
                self.name(),
                t(
                    "在用户的本地知识库里检索与 query 最相关的片段（返回来源与片段）。当用户问题可能涉及已导入的本地资料时调用。",
                    "Search the user's local knowledge base for the most relevant snippets.",
                ),
                serde_json::json!({ "query": string_prop("检索关键词或问题") }),
                &["query"],
            ),
            Builtin::SaveToKnowledge => tool_def(
                self.name(),
                t(
                    "把一段整理好的内容作为笔记存入本地知识库。当用户要求“存入知识库/记下来”时调用。content 应为已组织好的文本。",
                    "Save organized content as a note into the local knowledge base.",
                ),
                serde_json::json!({
                    "content": string_prop("要保存的笔记正文（Markdown）"),
                    "title": string_prop("可选，笔记标题"),
                }),
                &["content"],
            ),
            Builtin::GenerateImage => tool_def(
                self.name(),
                t(
                    "根据文字描述生成图片。当用户要求“画一张/生成图片/插图/配图/海报/封面”等视觉内容时调用。调用前先把用户意图润色扩写为详细的视觉描述（主体、风格、构图、色彩、氛围）作为 prompt。**要一次生成多张必须在同一次调用里用 count（最多 8）或 prompts，不要拆多次调用**。结果直接显示在对话中，默认只展示不保存；仅当用户明确要求保存时才设 save=true。",
                    "Generate an image from a text description. Refine the user's intent into a detailed visual prompt. To generate several images at once, use a single call with count (max 8) or prompts; do not split into multiple calls.",
                ),
                serde_json::json!({
                    "prompt": string_prop("详细、润色过的图片描述（主体、风格、构图、色彩、氛围）"),
                    "count": { "type": "integer", "description": "要生成的图片数量（1-8，默认 1）" },
                    "prompts": { "type": "array", "items": { "type": "string" }, "description": "可选的描述数组：为每张指定不同描述（优先于 count）" },
                    "size": string_prop("可选，图片尺寸，如 1024x1024（仅在需要精确尺寸时传）"),
                    "aspect": string_prop("可选比例：1:1 / 3:2 / 2:3 / 4:3 / 3:4 / 16:9 / 9:16"),
                    "save": { "type": "boolean", "description": "仅在用户明确要求保存时设 true；会另存一份到「知言输出」" }
                }),
                &["prompt"],
            ),
            Builtin::ComposeDocument => tool_def(
                self.name(),
                t(
                    "把内容合成为自包含文档，输出格式由 filename 的扩展名决定：.html / .pdf / .png / .jpg。版式完全由你写的 HTML 决定。可用 <img src=\"{{img:文件名}}\"> 或 CSS url(...) 引用本地图片（会自动内联为 data URI）。注意：图片务必完整显示、不要裁切——避免 object-fit:cover，请用 contain 或让容器比例贴合图片。",
                    "Compose a self-contained document; the output format is decided by the filename extension: .html / .pdf / .png / .jpg. Layout is fully determined by the HTML you write. Images must be shown in full (avoid object-fit:cover; use contain).",
                ),
                serde_json::json!({
                    "html": string_prop("完整 HTML 内容（可含内联 CSS 与本地图片引用）"),
                    "pages": { "type": "array", "items": { "type": "string" }, "description": "可选：逐页 HTML 片段（简易兜底）" },
                    "images": { "type": "array", "items": { "type": "string" }, "description": "可选：图片文件名列表（配合 texts 生成图文并茂的简易文档）" },
                    "texts": { "type": "array", "items": { "type": "string" }, "description": "可选：与图片逐张对应的文字" },
                    "title": string_prop("可选，文档标题"),
                    "filename": string_prop("输出文件名（含扩展名），如 报告.pdf / 绘本.html")
                }),
                &["filename"],
            ),
            Builtin::FetchFont => tool_def(
                self.name(),
                t(
                    "按需从公网下载一款字体（如儿童体/圆体），供随后编写 HTML 使用。传 family（内置「站酷快乐体/站酷庆科黄油体/站酷小薇/马善政/龙藏/刘建毛草/志莽行书/思源黑体/思源宋体」映射）或直接传字体文件 url（须为 https）。返回一个**很短的** @font-face 片段（其中 src 用 `{{font:名字}}` 占位，渲染时会自动内联为 base64，无需你粘贴 data URI）。把该字体放在 CSS 字体栈首位并保留系统回退。",
                    "Download a font (e.g. a kids rounded face) from the public internet for use in the HTML you write. Pass `family` (built-in mapping) or a direct font-file `url` (https). Returns the family name and a paste-ready, self-contained @font-face snippet.",
                ),
                serde_json::json!({
                    "family": string_prop("字体名（走内置映射），如 站酷快乐体 / 思源黑体"),
                    "url": string_prop("直接字体文件地址（https，.woff2/.ttf/.otf）"),
                }),
                &[],
            ),
        }
    }

    /// 二次确认时展示的补充说明（diff / 命令）。无则 None。
    pub fn confirmation_detail(self, arguments: &str, context: &ToolContext) -> Option<String> {
        match self {
            Builtin::WriteFile => file::write_detail(arguments, context),
            Builtin::EditFile => file::edit_detail(arguments, context),
            Builtin::DeleteFile => file::delete_detail(arguments, context),
            Builtin::RunCommand => {
                let root = context.workspace_root.as_ref()?;
                let command = args::string(arguments, "command")?;
                Some(format!(
                    "{}：{}\n\n{}：\n{}",
                    t("工作目录", "Directory"),
                    root.display(),
                    t("命令", "Command"),
                    command
                ))
            }
            Builtin::RunTask => run_task_detail(arguments, context),
            _ => None,
        }
    }

    pub async fn execute(
        self,
        arguments: &str,
        context: &ToolContext,
        reporter: &Reporter,
        cancel: Arc<AtomicBool>,
        search: &crate::search::starry::StarryService,
    ) -> String {
        match self {
            Builtin::ListDir => file::list_dir(arguments, context).await,
            Builtin::SearchText => file::search_text(arguments, context, reporter).await,
            Builtin::ReadFile => file::read_file(arguments, context, reporter).await,
            Builtin::WriteFile => file::write_file(arguments, context, reporter).await,
            Builtin::EditFile => file::edit_file(arguments, context, reporter).await,
            Builtin::DeleteFile => file::delete_file(arguments, context).await,
            Builtin::SaveFile => file::save_file(arguments, reporter).await,
            Builtin::Open => file::open(arguments, reporter).await,
            Builtin::RunCommand => command::run_command(arguments, context, reporter, cancel).await,
            Builtin::RunTask => command::run_task(arguments, context, reporter, cancel).await,
            Builtin::GitStatus => git::git_status(context).await,
            Builtin::GitDiff => git::git_diff(arguments, context).await,
            Builtin::Calculate => utility::calculate(arguments),
            Builtin::UnitConvert => utility::unit_convert(arguments).await,
            Builtin::TimezoneConvert => utility::timezone_convert(arguments),
            Builtin::WebSearch => web::web_search(arguments, reporter, search).await,
            Builtin::WebFetch => web::web_fetch(arguments).await,
            // 知识库 / 图片 / 文档工具在 registry::execute_call 中经 AppState 处理
            Builtin::SearchKnowledge | Builtin::SaveToKnowledge | Builtin::GenerateImage
            | Builtin::ComposeDocument | Builtin::FetchFont => String::new(),
        }
    }
}

fn run_task_detail(arguments: &str, context: &ToolContext) -> Option<String> {
    let root = context.workspace_root.as_ref()?;
    let action = crate::workspace::commands::ProjectAction::parse(&args::string(arguments, "action")?)?;
    let config = WorkspaceCommandConfig::detected(root);
    let command = config.command(action)?;
    let type_ = if config.detected_type.is_empty() {
        t("未知", "Unknown")
    } else {
        &config.detected_type
    };
    Some(format!(
        "{}：{}\n{}：{}\n{}：{}\n\n{}：\n{}",
        t("项目类型", "Project type"),
        type_,
        t("动作", "Action"),
        action.display_name(),
        t("工作目录", "Directory"),
        display_dir(root),
        t("命令", "Command"),
        command
    ))
}

fn display_dir(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::starry::StarryService;

    async fn run(tool: Builtin, args: &str) -> String {
        tool.execute(
            args,
            &ToolContext::default(),
            &Reporter::noop(),
            Arc::new(AtomicBool::new(false)),
            &StarryService::new(Default::default()),
        )
        .await
    }

    #[tokio::test]
    async fn calculate_tool() {
        let out = run(Builtin::Calculate, "{\"expression\":\"(12.5 + 3) * 2 / 4\"}").await;
        assert!(out.contains("7.75"), "got: {out}");
    }

    #[tokio::test]
    async fn unit_temperature() {
        let out = run(
            Builtin::UnitConvert,
            "{\"value\":100,\"from\":\"c\",\"to\":\"f\"}",
        )
        .await;
        assert!(out.contains("212"), "got: {out}");
    }

    #[tokio::test]
    async fn list_dir_without_workspace() {
        let out = run(Builtin::ListDir, "{}").await;
        assert!(out.contains("工作区") || out.contains("workspace"), "got: {out}");
    }

    #[test]
    fn all_tools_have_unique_names() {
        let mut names: Vec<&str> = Builtin::ALL.iter().map(|t| t.name()).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn definitions_are_objects() {
        for tool in Builtin::ALL {
            let def = tool.definition();
            assert_eq!(def["type"], "function");
            assert!(def["function"]["name"].is_string());
        }
    }
}
