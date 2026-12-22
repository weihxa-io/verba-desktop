// 消息 → 会话 HTML（移植自 TranscriptHTML.swift / ToolPresentation.swift）。
import type { Message_Serialize } from "../ipc/bindings";
import { convertFileSrc } from "../ipc";
import { escapeAttr, escapeText, markdownToHtml, localImageSrc } from "./markdown";
import { t } from "../lib/i18n.svelte";
import { baseName } from "../lib/utils";

export type LinkInfo = {
  derivedFrom?: string;
  fromLabel?: string;
  derivedChild?: string;
  childLabel?: string;
};

const ACTION_NAMES = new Set([
  "edit_file", "write_file", "delete_file", "run_command", "run_task",
  "git_status", "git_diff", "save_to_knowledge", "save_file",
  "generate_image", "compose_document",
]);
const READ_NAMES = new Set(["read_file", "search_text", "list_dir"]);
const TOOL_ZH: Record<string, string> = {
  list_dir: "列出目录",
  search_text: "搜索文本",
  read_file: "读取文件",
  write_file: "写入文件",
  edit_file: "编辑文件",
  delete_file: "删除文件",
  save_file: "保存到文件",
  open: "打开链接或文件",
  run_command: "运行命令",
  run_task: "构建 / 测试 / 运行",
  git_status: "Git 状态",
  git_diff: "Git 差异",
  calculate: "数学计算",
  unit_convert: "单位换算",
  timezone_convert: "时区换算",
  web_search: "联网搜索",
  web_fetch: "网页抓取",
  search_knowledge: "检索知识库",
  save_to_knowledge: "存入知识库",
  generate_image: "生成图片",
  compose_document: "生成文档",
};

export function toolDisplayName(name?: string | null): string {
  if (!name) return t("工具");
  const zh = TOOL_ZH[name];
  return zh ? t(zh) : name;
}
export function isShown(name?: string | null): boolean {
  if (!name) return false;
  return ACTION_NAMES.has(name) || READ_NAMES.has(name);
}

function ico(name: string, act: string, extra: string, label: string): string {
  return `<button class="ico" data-act="${act}" ${extra}>${svg(name)}<span class="lbl">${escapeText(label)}</span></button>`;
}

function svg(name: string): string {
  switch (name) {
    case "copy":
      return '<svg viewBox="0 0 16 16"><rect x="5.5" y="5.5" width="7" height="7" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M10.5 5.5V4A1.5 1.5 0 0 0 9 2.5H4A1.5 1.5 0 0 0 2.5 4v5A1.5 1.5 0 0 0 4 10.5h1.5" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>';
    case "retry":
      return '<svg viewBox="0 0 16 16"><path d="M13 8a5 5 0 1 1-1.6-3.7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M13.2 2.6V6h-3.4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    case "edit":
      return '<svg viewBox="0 0 16 16"><path d="M11.4 2.6l2 2L6 12l-3 1 1-3z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>';
    case "trace":
      return '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 4.5V8l2.5 1.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>';
    case "up":
      return '<svg viewBox="0 0 16 16"><path d="M8 12V5M4.5 8.5L8 5l3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    case "down":
      return '<svg viewBox="0 0 16 16"><path d="M8 4v7M4.5 7.5L8 11l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    default:
      return "";
  }
}

export function timeString(iso: string): string {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return "";
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  return `${hh}:${mm}`;
}

function srcFor(ref: string): string {
  if (/^https?:\/\//i.test(ref)) return ref;
  try {
    return convertFileSrc(ref);
  } catch {
    return ref;
  }
}

// ---------- 用户 ----------

function userArticle(message: Message_Serialize, link?: LinkInfo): string {
  const id = message.id;
  let actions = ico("copy", "copy", `data-copy="${escapeAttr(message.content)}"`, t("复制"));
  actions += ico("edit", "edit", `data-id="${id}"`, t("编辑"));
  actions += ico("retry", "retry", `data-id="${id}"`, t("重答"));
  return (
    `<article class="msg user" data-id="${id}">` +
    `<div class="bubble">${escapeText(message.content).replace(/\n/g, "<br>")}</div>` +
    `<div class="footer"><div class="toolbar">${actions}</div>${derivedHTML(link)}</div>` +
    `</article>`
  );
}

// ---------- 助手 ----------

function reasoningHTML(message: Message_Serialize): string {
  const reasoning = message.reasoning;
  if (!reasoning || !reasoning.trim()) return "";
  let label = t("思考过程");
  if (message.reasoningTokens != null) label += ` · ${message.reasoningTokens} tokens`;
  return `<details class="reasoning"><summary>${escapeText(label)}</summary><div class="reason-text">${escapeText(reasoning)}</div></details>`;
}

function knowledgeHTML(message: Message_Serialize): string {
  const sources = message.knowledgeSources;
  if (!sources || sources.length === 0) return "";
  const names = message.knowledgeSourceNames;
  let html = `<div class="kb"><div class="kb-title">📚 ${escapeText(t("知识库命中"))} · ${sources.length} ${escapeText(t("篇"))}</div>`;
  sources.forEach((path, index) => {
    const isNote = path.startsWith("note://");
    const name =
      names && index < names.length
        ? names[index]
        : baseName(path);
    if (isNote) {
      html += `<span class="kb-file note">${escapeText(name)}</span>`;
    } else {
      html += `<span class="kb-file" data-act="reveal" data-path="${escapeAttr(path)}">${escapeText(name)}</span>`;
    }
  });
  const images = message.knowledgeImages;
  if (images && images.length) {
    html += '<div class="kb-grid">';
    for (const ref of images) {
      html += `<img class="kb-img" src="${escapeAttr(srcFor(ref))}" data-ref="${escapeAttr(ref)}" alt="">`;
    }
    html += "</div>";
  }
  html += "</div>";
  return html;
}

function assistantArticle(message: Message_Serialize, link?: LinkInfo): string {
  const id = message.id;
  let toolbar = ico("copy", "copy", `data-copy="${escapeAttr(message.content)}"`, t("复制"));
  if (message.traceRunID) {
    toolbar += ico("trace", "trace", `data-id="${id}"`, t("运行详情"));
  }
  let head =
    '<div class="head"><img class="logo" src="logo.png" alt="">' +
    `<span class="brand">${escapeText(t("知言"))}</span> · ` +
    `<time>${timeString(message.createdAt)}</time>`;
  if (message.duration != null) {
    head += ` · ${escapeText(t("用时"))} ${message.duration.toFixed(1)}s`;
  }
  head += `<div class="toolbar">${toolbar}</div></div>`;

  let body = reasoningHTML(message);
  body += knowledgeHTML(message);
  if (message.content.trim()) {
    body += `<div class="body">${markdownToHtml(message.content)}</div>`;
  }
  const derived = derivedHTML(link);
  const footer = derived ? `<div class="footer">${derived}</div>` : "";
  return `<article class="msg assistant" data-id="${id}">${head}${body}${footer}</article>`;
}

// ---------- 工具卡片 ----------

function summaryLine(text: string): string {
  const first = text.split("\n").find((l) => l.trim()) ?? text;
  const trimmed = first.trim();
  return trimmed.length > 80 ? trimmed.slice(0, 80) + "…" : trimmed;
}
export function isDiff(text: string): boolean {
  return text.split("\n").some((l) => l.startsWith("+ ") || l.startsWith("- ") || l.startsWith("@@"));
}
export function renderDiff(text: string): string {
  return text
    .split("\n")
    .map((s) => {
      if (s.startsWith("+ ")) return `<span class="diff-add">${escapeText(s)}</span>`;
      if (s.startsWith("- ")) return `<span class="diff-del">${escapeText(s)}</span>`;
      if (s.startsWith("@@")) return `<span class="diff-ctx">${escapeText(s)}</span>`;
      return escapeText(s);
    })
    .join("\n");
}

function toolArticle(message: Message_Serialize): string {
  const title = toolDisplayName(message.name);
  const detail = message.toolDetail ?? message.content;
  let summary = summaryLine(detail);
  if (isDiff(detail)) {
    const lines = detail.split("\n");
    const added = lines.filter((l) => l.startsWith("+ ")).length;
    const removed = lines.filter((l) => l.startsWith("- ")).length;
    summary += ` · +${added} / -${removed} ${t("行")}`;
  }
  // 生成图片：把结果渲染成图片网格
  if (message.name === "generate_image") {
    const srcs: string[] = [];
    const re = /!\[[^\]]*\]\(([^)\s]+)\)/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(detail)) !== null) srcs.push(m[1]);
    if (srcs.length) {
      const grid = `<div class="img-grid">${srcs
        .map((s) => `<img class="mdimg" src="${escapeAttr(localImageSrc(s))}" data-ref="${escapeAttr(s)}">`)
        .join("")}</div>`;
      const label = `${t("已生成")} ${srcs.length} ${t("张图片")}`;
      return (
        `<article class="msg tool" data-id="${message.id}">` +
        `<details class="toolcard" open><summary>${escapeText(label)}<span class="spacer"></span></summary>` +
        `${grid}</details></article>`
      );
    }
  }
  const detailHTML = isDiff(detail) ? renderDiff(detail) : escapeText(detail);
  return (
    `<article class="msg tool" data-id="${message.id}">` +
    `<details class="toolcard"><summary>${escapeText(title)}<span class="spacer"></span>${escapeText(summary)}</summary>` +
    `<pre class="tool-detail">${detailHTML}</pre></details></article>`
  );
}

// ---------- 派生链接 ----------

function derivationLabel(kind?: string | null): string {
  return kind === "edit" ? t("编辑") : t("重新回答");
}

export function linkMap(messages: Message_Serialize[]): Record<string, LinkInfo> {
  const map: Record<string, LinkInfo> = {};
  for (const m of messages) {
    if (!m.derivedFromMessageID || !m.derivation) continue;
    const from = m.derivedFromMessageID;
    const d = derivationLabel(m.derivation);
    map[m.id] = { ...(map[m.id] ?? {}), derivedFrom: from, fromLabel: `${d}${t("自上方消息")}` };
    map[from] = { ...(map[from] ?? {}), derivedChild: m.id, childLabel: `${t("已被")}${d}` };
  }
  return map;
}

function derivedHTML(link?: LinkInfo): string {
  if (!link) return "";
  let html = "";
  if (link.derivedFrom && link.fromLabel) {
    html += `<button class="derived" data-jump="${link.derivedFrom}">${svg("up")}${escapeText(link.fromLabel)}</button>`;
  }
  if (link.derivedChild && link.childLabel) {
    html += `<button class="derived" data-jump="${link.derivedChild}">${escapeText(link.childLabel)}${svg("down")}</button>`;
  }
  return html;
}

// ---------- 顶层 ----------

export function article(message: Message_Serialize, link?: LinkInfo): string | null {
  switch (message.role) {
    case "user":
      return userArticle(message, link);
    case "assistant": {
      const hasContent = message.content.trim().length > 0;
      const hasReasoning = (message.reasoning ?? "").trim().length > 0;
      const hasCalls = (message.toolCalls?.length ?? 0) > 0;
      const hasKnowledge = (message.knowledgeSources?.length ?? 0) > 0;
      if (!hasContent && !hasReasoning && !hasCalls && !hasKnowledge) return null;
      return assistantArticle(message, link);
    }
    case "tool":
      return isShown(message.name) ? toolArticle(message) : null;
    default:
      return null;
  }
}

export function transcriptHTML(messages: Message_Serialize[]): string {
  const links = linkMap(messages);
  return messages
    .map((m) => article(m, links[m.id]))
    .filter((x): x is string => x !== null)
    .join("\n");
}

export function streamingHead(start: Date): string {
  const ms = start.getTime();
  return (
    '<div class="head"><img class="logo" src="logo.png" alt="">' +
    `<span class="brand">${escapeText(t("知言"))}</span> · ` +
    `<time>${timeString(start.toISOString())}</time> · ${escapeText(t("用时"))} <span data-elapsed-start="${ms}">0.0s</span></div>`
  );
}
