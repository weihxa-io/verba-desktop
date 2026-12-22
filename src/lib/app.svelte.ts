// 共享响应式状态 + 数据加载 + 事件接线（主窗口）。
import { commands, listen, Events, type UnlistenFn } from "../ipc";
import type {
  Provider_Serialize,
  ModelConfig_Serialize,
  Conversation_Serialize,
  Message_Serialize,
  MessageRole,
} from "../ipc/bindings";
import { Transcript } from "../transcript/controller";
import { article, isShown, streamingHead, transcriptHTML, toolDisplayName } from "../transcript/html";
import { markdownToHtml, escapeText } from "../transcript/markdown";
import { initLang, wireLangEvents, t } from "./i18n.svelte";
import { initTheme, accentHex } from "./theme.svelte";
import { openWindow, type WindowLabel } from "./windows";
import { baseName } from "./utils";
import { renderCompose } from "./composeRender";

export type ToolInfo = {
  name: string;
  displayName: string;
  enabled: boolean;
  policy: string;
  gatedBySearch: boolean;
};

export const transcript = new Transcript();

export const app = $state({
  providers: [] as Provider_Serialize[],
  models: [] as ModelConfig_Serialize[],
  conversations: [] as Conversation_Serialize[],
  selectedId: null as string | null,
  messages: [] as Message_Serialize[],
  notice: "",
  toolStatus: null as string | null,
  runOutput: "",
  runExit: null as string | null,
  confirmReq: null as { callId: string; title: string; message: string; detail?: string | null } | null,
  input: "",
  forcedSkillId: null as string | null,
  // 每会话的生成态 / 输入态 / 当前助手消息 id（支持多会话并发生成）
  generating: {} as Record<string, boolean>,
  inputs: {} as Record<string, string>,
  assistant: {} as Record<string, string>,
  streamingId: {} as Record<string, string>,
  unread: {} as Record<string, boolean>,
  ragEnabled: false,
  processingAttachment: false,
  pendingTruncation: null as { fileName: string; content: string } | null,
});

const IMAGE_EXT = ["png", "jpg", "jpeg", "gif", "webp", "heic", "bmp", "tiff", "tif"];
const DOC_EXT = ["pdf", "docx", "xlsx", "pptx", "doc", "rtf", "odt"];
const FILE_LIMIT = 20000;

function appendAttachmentText(text: string, fileName?: string) {
  const block = fileName ? `【文件：${fileName}】\n${text}\n\n` : `${text}\n\n`;
  if (!app.input) app.input = block;
  else if (app.input.endsWith("\n")) app.input += block;
  else app.input += `\n${block}`;
}

function handleOcrText(text: string) {
  if (!text.trim()) {
    app.notice = "图片中未识别到文字";
    return;
  }
  appendAttachmentText(text.trim());
}

/** 粘贴/选择图片数据（data URL）：OCR 后插入输入框 */
export async function ingestImageData(dataUrl: string) {
  app.processingAttachment = true;
  try {
    const text = await commands.ocrImageBytes(dataUrl);
    handleOcrText(text);
  } catch (e) {
    app.notice = String(e);
  }
  app.processingAttachment = false;
}

/** 粘贴/拖拽/选择文件：图片走 OCR，文本读内容（超长弹截断选择） */
export async function ingestFile(path: string) {
  const ext = path.toLowerCase().split(".").pop() ?? "";
  app.processingAttachment = true;
  try {
    if (IMAGE_EXT.includes(ext)) {
      const text = await commands.ocrImage(path);
      handleOcrText(text);
      return;
    }
    const content = DOC_EXT.includes(ext)
      ? await commands.readDocumentText(path)
      : await commands.readTextFile(path);
    const name = baseName(path);
    if (content.length > FILE_LIMIT) {
      app.pendingTruncation = { fileName: name, content };
    } else {
      appendAttachmentText(content, name);
    }
  } catch (e) {
    app.notice = String(e);
  }
  app.processingAttachment = false;
}

/** 应用截断方式（head/tail/both）后插入输入框 */
export function resolveTruncation(mode: "head" | "tail" | "both") {
  const p = app.pendingTruncation;
  app.pendingTruncation = null;
  if (!p) return;
  let out: string;
  if (mode === "head") out = p.content.slice(0, FILE_LIMIT);
  else if (mode === "tail") out = p.content.slice(-FILE_LIMIT);
  else {
    const half = Math.floor(FILE_LIMIT / 2);
    out = p.content.slice(0, half) + `\n\n……（此处省略 ${p.content.length - half * 2} 字）……\n\n` + p.content.slice(-half);
  }
  appendAttachmentText(out, p.fileName);
}

export function localMessage(role: MessageRole, content: string): Message_Serialize {
  return {
    id: crypto.randomUUID(),
    role,
    content,
    createdAt: new Date().toISOString(),
    toolCalls: null,
    toolCallID: null,
    name: null,
    imageLocalPath: null,
    imageWidth: null,
    imageHeight: null,
    status: null,
    duration: null,
    derivedFromMessageID: null,
    derivation: null,
    traceRunID: null,
    toolDetail: null,
    reasoning: null,
    reasoningTokens: null,
    knowledgeSources: null,
    knowledgeScores: null,
    knowledgeImages: null,
    knowledgeSourceNames: null,
  };
}

export async function reloadAll() {
  app.providers = await commands.providerList();
  app.models = await commands.modelList();
  app.conversations = await commands.convList();
}

export function renderMessages() {
  transcript.setAll(transcriptHTML(app.messages));
}

export function isGenerating(convId: string | null): boolean {
  return !!convId && app.generating[convId] === true;
}

export async function openConversation(id: string) {
  if (app.selectedId && app.selectedId !== id) app.inputs[app.selectedId] = app.input;
  app.selectedId = id;
  app.input = app.inputs[id] ?? "";
  app.toolStatus = null;
  delete app.unread[id];
  const conv = await commands.convGet(id);
  app.messages = conv?.messages ?? [];
  renderMessages();
  // 若该会话正在生成，重建其流式节点并回填已累积的文本/思考
  const sid = app.streamingId[id] ?? app.assistant[id];
  if (app.generating[id] && sid) {
    transcript.streamBegin(sid, streamingHead(new Date()), " ");
    const txt = streamText.get(sid);
    if (txt) transcript.streamRender(sid, markdownToHtml(txt));
    const rsn = streamReason.get(sid);
    if (rsn) transcript.streamReasoning(sid, rsn);
    app.streamingId[id] = sid;
    if (!txt && !rsn) transcript.streamStatus(sid, t("思考中…"));
  }
}

export async function refreshCurrentConversation() {
  if (!app.selectedId) return;
  const conv = await commands.convGet(app.selectedId);
  app.messages = conv?.messages ?? [];
  renderMessages();
}

export async function newConversation() {
  app.toolStatus = null;
  const model = app.models.find((m) => m.kind === "chat");
  if (!model) {
    app.notice = "请先在设置中添加一个对话模型";
    return;
  }
  const conv = await commands.convCreate(model.id);
  await reloadAll();
  if (app.selectedId) app.inputs[app.selectedId] = app.input;
  app.selectedId = conv.id;
  app.input = "";
  app.messages = [];
  renderMessages();
}

export function send() {
  sendText(app.input);
  app.input = "";
}

export function sendText(text: string, derivation?: { from: string; kind: "edit" | "reask" }) {
  const value = text.trim();
  const convId = app.selectedId;
  if (!value || !convId || app.generating[convId]) return;
  app.generating[convId] = true;
  app.inputs[convId] = "";

  const userMsg = localMessage("user", value);
  if (derivation) {
    userMsg.derivedFromMessageID = derivation.from;
    userMsg.derivation = derivation.kind;
  }
  app.messages = [...app.messages, userMsg];
  transcript.upsert(userMsg.id, article(userMsg) ?? "");

  const assistantId = crypto.randomUUID();
  const skillId = app.forcedSkillId;
  app.assistant[convId] = assistantId;
  app.streamingId[convId] = assistantId;
  streamText.delete(assistantId);
  streamReason.delete(assistantId);
  transcript.streamBegin(assistantId, streamingHead(new Date()), " ");
  transcript.streamStatus(assistantId, t("思考中…"));
  commands
    .llmChat(convId, assistantId, value, skillId, derivation?.from ?? null, derivation?.kind ?? null)
    .catch((e) => {
      app.generating[convId] = false;
      delete app.assistant[convId];
      if (convId === app.selectedId) app.notice = String(e);
    });
  app.forcedSkillId = null;
}

const streamText = new Map<string, string>();
const streamReason = new Map<string, string>();
const pendingTail = new Set<string>();
const pendingReason = new Set<string>();
let tailTimer: ReturnType<typeof setTimeout> | null = null;
function flushTail() {
  tailTimer = null;
  for (const id of pendingTail) {
    const text = streamText.get(id) ?? "";
    transcript.streamRender(id, markdownToHtml(text));
  }
  for (const id of pendingReason) {
    transcript.streamReasoning(id, streamReason.get(id) ?? "");
  }
  pendingTail.clear();
  pendingReason.clear();
}
function scheduleTail(id: string) {
  pendingTail.add(id);
  if (!tailTimer) tailTimer = setTimeout(flushTail, 90);
}
function scheduleReason(id: string) {
  pendingReason.add(id);
  if (!tailTimer) tailTimer = setTimeout(flushTail, 90);
}

export async function initApp(): Promise<UnlistenFn[]> {
  await initLang();
  await wireLangEvents();
  await initTheme();
  transcript.setVars(`:root{--accent:${accentHex()}}`);
  await reloadAll();
  try {
    const rs = await commands.ragState();
    app.ragEnabled = rs.enabled;
  } catch {
    /* ignore */
  }
  transcript.setStrings({ toBottom: "回到底部", copied: "已复制" });
  const un: UnlistenFn[] = [];
  un.push(
    await listen(Events.delta, (e) => {
      const p = e.payload as { conversationId: string; messageId: string; text: string };
      const had = streamText.get(p.messageId) ?? "";
      streamText.set(p.messageId, had + p.text);
      if (p.conversationId === app.selectedId) {
        scheduleTail(p.messageId);
      }
    }),
  );
  un.push(
    await listen("llm://reasoning", (e) => {
      const p = e.payload as { conversationId: string; messageId: string; text: string };
      streamReason.set(p.messageId, (streamReason.get(p.messageId) ?? "") + p.text);
      if (p.conversationId === app.selectedId) scheduleReason(p.messageId);
    }),
  );
  // 多轮：每轮开始为本轮助手消息创建流式节点（首轮由 sendText 创建）
  un.push(
    await listen("llm://begin", (e) => {
      const p = e.payload as { conversationId: string; messageId: string; head: string | null };
      streamText.set(p.messageId, "");
      streamReason.set(p.messageId, "");
      app.streamingId[p.conversationId] = p.messageId;
      if (p.conversationId !== app.selectedId) return;
      transcript.streamBegin(p.messageId, p.head ?? streamingHead(new Date()), " ");
      transcript.streamStatus(p.messageId, t("思考中…"));
    }),
  );
  un.push(
    await listen(Events.done, async (e) => {
      const p = e.payload as { conversationId: string; messageId: string };
      app.generating[p.conversationId] = false;
      delete app.assistant[p.conversationId];
      delete app.streamingId[p.conversationId];
      streamText.delete(p.messageId);
      streamReason.delete(p.messageId);
      await reloadAll(); // 刷新标题/列表（首条消息会自动命名）
      if (p.conversationId === app.selectedId) {
        app.toolStatus = null;
        await refreshCurrentConversation();
      } else {
        app.unread[p.conversationId] = true;
      }
    }),
  );
  un.push(
    await listen(Events.error, async (e) => {
      const p = e.payload as { conversationId: string; messageId: string; message: string };
      app.generating[p.conversationId] = false;
      delete app.assistant[p.conversationId];
      delete app.streamingId[p.conversationId];
      streamText.delete(p.messageId);
      streamReason.delete(p.messageId);
      if (p.conversationId === app.selectedId) {
        app.toolStatus = null;
        app.notice = p.message;
        await refreshCurrentConversation();
      } else {
        app.unread[p.conversationId] = true;
      }
    }),
  );
  // 工具轮实时卡片
  un.push(
    await listen("llm://tool", (e) => {
      const p = e.payload as {
        conversationId: string;
        id: string;
        name: string;
        status: string;
        output?: string;
        detail?: string;
      };
      if (p.conversationId !== app.selectedId) return;
      // 仅白名单工具内联卡片（其余只走状态行文案），避免孤立转圈卡片
      if (!isShown(p.name)) return;
      if (p.status === "running") {
        const label = p.name === "generate_image" ? t("正在生成图片…") : toolDisplayName(p.name);
        const html =
          `<article class="msg tool" data-id="${p.id}"><details class="toolcard">` +
          `<summary>${escapeText(label)}<span class="spacer"></span><span class="mini-spin"></span></summary>` +
          `<pre class="tool-detail">${escapeText(t("运行中…"))}</pre></details></article>`;
        transcript.upsert(p.id, html);
      } else {
        const msg = {
          ...localMessage("tool", p.output ?? ""),
          id: p.id,
          name: p.name,
          toolDetail: p.detail ?? p.output ?? "",
        };
        transcript.upsert(p.id, article(msg) ?? "");
      }
    }),
  );
  un.push(
    await listen("llm://tool-status", (e) => {
      const p = e.payload as { conversationId: string; text: string | null };
      if (p.conversationId !== app.selectedId) return;
      app.toolStatus = p.text;
      const sid = app.streamingId[p.conversationId];
      if (sid) transcript.streamStatus(sid, p.text);
    }),
  );
  un.push(
    await listen("tool://confirm", (e) => {
      const p = e.payload as { callId: string; title: string; message: string; detail?: string | null };
      app.confirmReq = p;
    }),
  );
  un.push(
    await listen("compose://render", (e) => {
      void renderCompose(e.payload as any);
    }),
  );
  un.push(
    await listen("run://begin", (e) => {
      const p = e.payload as { command: string };
      app.runOutput = `$ ${p.command}\n`;
      app.runExit = null;
    }),
  );
  un.push(
    await listen("run://output", (e) => {
      const p = e.payload as { text: string };
      app.runOutput += p.text;
    }),
  );
  un.push(
    await listen("run://end", (e) => {
      const p = e.payload as { exitCode: number; cancelled: boolean; timedOut: boolean };
      app.runExit = p.cancelled ? "已取消" : p.timedOut ? "已超时" : `退出码 ${p.exitCode}`;
    }),
  );
  un.push(
    await listen("notice://show", (e) => {
      const p = e.payload as { message: string };
      app.notice = p.message;
    }),
  );
  // 其它窗口改了服务商/模型 → 刷新本窗口的模型列表（空状态提示等）
  un.push(
    await listen("models://changed", () => {
      void reloadAll();
    }),
  );
  // 兜底：主窗口重新获得焦点时刷新一次，覆盖其它跨窗变更
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    un.push(
      await getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (focused) void reloadAll();
      }),
    );
  } catch {
    /* ignore */
  }
  un.push(
    await listen("theme://changed", () => {
      transcript.setVars(`:root{--accent:${accentHex()}}`);
    }),
  );
  un.push(
    await listen("menu://open", (e) => {
      const p = e.payload as { label: string; tab?: string };
      void openWindow(p.label as WindowLabel, p.tab ? { tab: p.tab } : undefined);
    }),
  );
  un.push(
    await listen("menu://open-logs", async () => {
      const { openPath } = await import("@tauri-apps/plugin-opener");
      const dir = await commands.logDir();
      if (dir) void openPath(dir);
    }),
  );
  un.push(
    await listen("menu://open-skills", async () => {
      const { openPath } = await import("@tauri-apps/plugin-opener");
      const s = await commands.skillState();
      if (s.userDir) void openPath(s.userDir);
    }),
  );
  un.push(
    await listen("menu://export-log", async () => {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const target = await save({ defaultPath: "verba-diagnostics.log" });
      if (typeof target === "string") {
        try {
          await commands.logExport(target);
          app.notice = `已导出日志：${target}`;
        } catch (err) {
          app.notice = String(err);
        }
      }
    }),
  );
  un.push(
    await listen("menu://check-update", async () => {
      try {
        const { check } = await import("@tauri-apps/plugin-updater");
        const update = await check();
        app.notice = update ? `发现新版本：${update.version}` : "已是最新版本";
      } catch (err) {
        app.notice = `检查更新失败：${err}`;
      }
    }),
  );
  return un;
}
