// Markdown → HTML：移植旧版 MarkdownHTML.swift，产出与消息区 style.css 完全匹配的标记。
import DOMPurify from "dompurify";
import { convertFileSrc } from "@tauri-apps/api/core";
import { t } from "../lib/i18n.svelte";

/** 解码 verba-file:// 引用为本地绝对路径（Windows 盘符路径剥掉协议层补的前导 /）。 */
export function decodeVerbaFile(ref: string): string {
  try {
    let p = decodeURIComponent(ref.slice("verba-file://".length));
    if (/^\/[A-Za-z]:[/\\]/.test(p)) p = p.slice(1);
    return p;
  } catch {
    return ref;
  }
}

/** 把本地图片引用（verba-file:// 或绝对路径）转成可在 WebView 加载的 asset URL。 */
export function localImageSrc(ref: string): string {
  if (ref.startsWith("verba-file://")) {
    const p = decodeVerbaFile(ref);
    try {
      return convertFileSrc(p);
    } catch {
      return ref;
    }
  }
  return ref;
}

type Block =
  | { kind: "heading"; level: number; text: string }
  | { kind: "paragraph"; text: string }
  | { kind: "bullet"; items: string[] }
  | { kind: "ordered"; items: string[] }
  | { kind: "quote"; text: string }
  | { kind: "code"; language: string | null; content: string }
  | { kind: "table"; header: string[]; rows: string[][] }
  | { kind: "rule" };

const CODE_COPY_SVG =
  '<svg viewBox="0 0 16 16"><rect x="5.5" y="5.5" width="7" height="7" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M10.5 5.5V4A1.5 1.5 0 0 0 9 2.5H4A1.5 1.5 0 0 0 2.5 4v5A1.5 1.5 0 0 0 4 10.5h1.5" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>';

export function escapeText(text: string): string {
  return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}
export function escapeAttr(text: string): string {
  return escapeText(text).replace(/"/g, "&quot;");
}

function headingLevel(line: string): { level: number; text: string } | null {
  let level = 0;
  for (const ch of line) {
    if (ch === "#") level++;
    else break;
  }
  if (level < 1 || level > 6) return null;
  const rest = line.slice(level);
  if (rest.length > 0 && rest[0] !== " " && rest[0] !== "\t") return null;
  return { level, text: rest.trim() };
}

function isRule(line: string): boolean {
  const compact = line.replace(/ /g, "");
  if (compact.length < 3) return false;
  const first = compact[0];
  if (first !== "-" && first !== "*" && first !== "_") return false;
  return [...compact].every((c) => c === first);
}

function isTableSeparator(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes("-")) return false;
  return [...trimmed].every((c) => "|-: ".includes(c));
}

function parseCells(line: string): string[] {
  let s = line.trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|")) s = s.slice(0, -1);
  return s.split("|").map((c) => c.trim());
}

function bulletItem(line: string): string | null {
  for (const m of ["- ", "* ", "+ "]) {
    if (line.startsWith(m)) return line.slice(m.length).trim();
  }
  return null;
}

function orderedItem(line: string): string | null {
  let i = 0;
  while (i < line.length && /\d/.test(line[i])) i++;
  if (i === 0 || i >= line.length || line[i] !== ".") return null;
  i++;
  if (i >= line.length || line[i] !== " ") return null;
  return line.slice(i + 1).trim();
}

function parseBlocks(text: string): Block[] {
  const blocks: Block[] = [];
  let paragraph: string[] = [];
  const flush = () => {
    if (paragraph.length) {
      const joined = paragraph.join("\n");
      if (joined.trim()) blocks.push({ kind: "paragraph", text: joined });
      paragraph = [];
    }
  };
  const lines = text.split("\n");
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();
    if (trimmed.startsWith("```")) {
      flush();
      const lang = trimmed.slice(3).trim();
      const buffer: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith("```")) {
        buffer.push(lines[i]);
        i++;
      }
      if (i < lines.length) i++;
      blocks.push({ kind: "code", language: lang || null, content: buffer.join("\n") });
      continue;
    }
    if (!trimmed) {
      flush();
      i++;
      continue;
    }
    const h = headingLevel(trimmed);
    if (h) {
      flush();
      blocks.push({ kind: "heading", level: h.level, text: h.text });
      i++;
      continue;
    }
    if (isRule(trimmed)) {
      flush();
      blocks.push({ kind: "rule" });
      i++;
      continue;
    }
    if (
      trimmed.includes("|") &&
      i + 1 < lines.length &&
      isTableSeparator(lines[i + 1]) &&
      (trimmed.startsWith("|") || lines[i + 1].includes("|"))
    ) {
      flush();
      const header = parseCells(line);
      const rows: string[][] = [];
      let j = i + 2;
      while (j < lines.length) {
        const cand = lines[j];
        if (!cand.trim() || !cand.includes("|")) break;
        rows.push(parseCells(cand));
        j++;
      }
      blocks.push({ kind: "table", header, rows });
      i = j;
      continue;
    }
    if (trimmed.startsWith(">")) {
      flush();
      const buffer: string[] = [];
      while (i < lines.length) {
        const tt = lines[i].trim();
        if (!tt.startsWith(">")) break;
        let content = tt.slice(1);
        if (content.startsWith(" ")) content = content.slice(1);
        buffer.push(content);
        i++;
      }
      blocks.push({ kind: "quote", text: buffer.join("\n") });
      continue;
    }
    const bi = bulletItem(trimmed);
    if (bi !== null) {
      flush();
      const items = [bi];
      i++;
      while (i < lines.length) {
        const t2 = lines[i].trim();
        const next = bulletItem(t2);
        if (next !== null) {
          items.push(next);
          i++;
        } else if (!t2) break;
        else if (lines[i].startsWith(" ") || lines[i].startsWith("\t")) {
          items[items.length - 1] += " " + t2;
          i++;
        } else break;
      }
      blocks.push({ kind: "bullet", items });
      continue;
    }
    const oi = orderedItem(trimmed);
    if (oi !== null) {
      flush();
      const items = [oi];
      i++;
      while (i < lines.length) {
        const t2 = lines[i].trim();
        const next = orderedItem(t2);
        if (next !== null) {
          items.push(next);
          i++;
        } else if (!t2) break;
        else if (lines[i].startsWith(" ") || lines[i].startsWith("\t")) {
          items[items.length - 1] += " " + t2;
          i++;
        } else break;
      }
      blocks.push({ kind: "ordered", items });
      continue;
    }
    paragraph.push(trimmed);
    i++;
  }
  flush();
  return blocks;
}

/** 行内：code / bold / italic / strike / link（与旧版正则一致） */
export function inline(text: string): string {
  let out = "";
  const parts = text.split("`");
  parts.forEach((part, index) => {
    if (index % 2 === 1) {
      out += `<code class="inline">${escapeText(part)}</code>`;
    } else {
      let s = escapeText(part);
      s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
      s = s.replace(/__([^_]+)__/g, "<strong>$1</strong>");
      s = s.replace(/~~([^~]+)~~/g, "<del>$1</del>");
      s = s.replace(/(?<![*\w])\*([^*]+)\*(?!\w)/g, "<em>$1</em>");
      s = s.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (_m, alt, url) => `<img class="mdimg" src="${localImageSrc(url)}" data-ref="${url}" alt="${alt}">`);
      s = s.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2">$1</a>');
      out += s;
    }
  });
  return out;
}

function renderBlock(block: Block): string {
  switch (block.kind) {
    case "heading": {
      const tag = `h${Math.min(Math.max(block.level, 1), 4)}`;
      return `<${tag}>${inline(block.text)}</${tag}>`;
    }
    case "paragraph":
      return `<p>${inline(block.text).replace(/\n/g, "<br>")}</p>`;
    case "bullet":
      return "<ul>" + block.items.map((i) => `<li>${inline(i)}</li>`).join("") + "</ul>";
    case "ordered":
      return "<ol>" + block.items.map((i) => `<li>${inline(i)}</li>`).join("") + "</ol>";
    case "quote":
      return "<blockquote>" + inline(block.text).replace(/\n/g, "<br>") + "</blockquote>";
    case "code": {
      const lang = escapeText(block.language ?? t("代码"));
      const body = escapeText(block.content);
      return (
        `<div class="code"><div class="code-head"><span>${lang}</span><span class="spacer"></span>` +
        `<button data-act="copy" data-copy="${escapeAttr(block.content)}">${CODE_COPY_SVG}<span class="lbl">${escapeText(t("复制"))}</span></button></div>` +
        `<pre><code>${body}</code></pre></div>`
      );
    }
    case "table": {
      const head = "<tr>" + block.header.map((c) => `<th>${inline(c)}</th>`).join("") + "</tr>";
      const body = block.rows
        .map((r) => "<tr>" + r.map((c) => `<td>${inline(c)}</td>`).join("") + "</tr>")
        .join("");
      return `<table><thead>${head}</thead><tbody>${body}</tbody></table>`;
    }
    case "rule":
      return "<hr>";
  }
}

/** Markdown → 净化后的 HTML（含代码块复制按钮）。 */
export function markdownToHtml(text: string): string {
  if (!text) return "";
  const raw = parseBlocks(text).map(renderBlock).join("");
  return DOMPurify.sanitize(raw, {
    ADD_ATTR: ["data-act", "data-copy", "data-id", "data-path", "data-jump", "data-ref", "target"],
    ALLOWED_URI_REGEXP:
      /^(?:(?:https?|mailto|tel|asset|verba-file|data|blob):|[^a-z]|[a-z+.-]+(?:[^a-z+.-:]|$))/i,
  });
}
