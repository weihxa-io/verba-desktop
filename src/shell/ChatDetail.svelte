<script lang="ts">
  import { onDestroy } from "svelte";
  import { commands } from "../ipc";
  import { app, transcript, newConversation, sendText, resolveTruncation, reloadAll, isGenerating } from "../lib/app.svelte";
  import { openWindow } from "../lib/windows";
  import { openImageViewer } from "../lib/windows";
  import { t } from "../lib/i18n.svelte";
  import { cn, baseName } from "$lib/utils";
  import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
  import { renderDiff, isDiff } from "../transcript/html";
  import { decodeVerbaFile } from "../transcript/markdown";
  import Button from "../ui/Button.svelte";
  import Icon from "../ui/Icon.svelte";
  import Sheet from "../ui/Sheet.svelte";
  import ModelSwitcher from "./ModelSwitcher.svelte";
  import AgentPicker from "./AgentPicker.svelte";
  import Composer from "./Composer.svelte";

  let iframeEl: HTMLIFrameElement | undefined = $state();
  let editing: { id: string; content: string } | null = $state(null);
  let editText = $state("");
  let trace: { id: string; events: any[] } | null = $state(null);

  const hasModels = $derived(app.models.length > 0);
  const wsConv = $derived(app.conversations.find((c) => c.id === app.selectedId) as any);
  const wsName = $derived(wsConv?.workspacePath ? baseName(wsConv.workspacePath) : null);
  const wsMode = $derived(wsConv?.workspaceMode === "plan" ? "plan" : "work");
  const busy = $derived(isGenerating(app.selectedId));
  async function setWsMode(m: "plan" | "work") {
    if (!app.selectedId || busy) return;
    await commands.convSetWorkspaceMode(app.selectedId, m);
    await reloadAll();
  }
  const samples = [
    "用一句话解释什么是量子纠缠",
    "帮我写一封请假邮件",
    "SwiftUI 中 @State 和 @Binding 有什么区别？",
    "给我三个周末放松的建议",
  ];

  transcript.onEvent = (e) => {
    if (e.type === "openURL" && typeof e.url === "string") void openUrl(e.url);
    else if (e.type === "reveal" && typeof e.path === "string") void revealItemInDir(e.path);
    else if (e.type === "openImage" && Array.isArray(e.images)) {
      void openImageViewer(e.images as string[], (e.index as number) ?? 0);
    } else if (e.type === "saveImage" && typeof e.src === "string") {
      void saveImageRef(e.src as string);
    } else if (e.type === "retry" && typeof e.id === "string") {
      retry(e.id as string);
    } else if (e.type === "edit" && typeof e.id === "string") {
      const m = app.messages.find((x) => x.id === e.id);
      if (m) {
        editing = { id: m.id, content: m.content };
        editText = m.content;
      }
    } else if (e.type === "trace" && typeof e.id === "string") {
      void showTrace(e.id as string);
    }
  };

  function retry(id: string) {
    const m = app.messages.find((x) => x.id === id && x.role === "user");
    if (m) sendText(m.content, { from: id, kind: "reask" });
  }
  async function showTrace(messageId: string) {
    const m = app.messages.find((x) => x.id === messageId);
    const runId = m?.traceRunID;
    if (!runId) return;
    const run = await commands.traceGet(runId);
    if (run) trace = { id: runId, events: (run as any).events ?? [] };
  }
  async function saveEdit() {
    const text = editText.trim();
    const target = editing;
    editing = null;
    if (target && text) sendText(text, { from: target.id, kind: "edit" });
  }

  $effect(() => {
    if (iframeEl) {
      transcript.attach(iframeEl);
      return () => transcript.detach();
    }
  });

  $effect(() => {
    const gen = app.selectedId ? app.generating[app.selectedId] : false;
    const sid = app.selectedId ? app.streamingId[app.selectedId] : undefined;
    if (!gen && sid) transcript.streamStatus(sid, "");
  });

  function stopRun() {
    const id = app.selectedId ? app.assistant[app.selectedId] : null;
    if (id) void commands.llmCancel(id);
  }
  async function organize() {
    if (!app.selectedId) return;
    try {
      const title = await commands.ragOrganize(app.selectedId);
      app.notice = `${t("整理进知识库")}：${title}`;
    } catch (e) {
      app.notice = String(e);
    }
  }

  async function respond(decision: "deny" | "allow", remember?: string) {
    const req = app.confirmReq;
    app.confirmReq = null;
    if (req) await commands.toolConfirmRespond(req.callId, decision, remember ?? null);
  }

  function localPath(ref: string): string {
    if (ref.startsWith("verba-file://")) return decodeVerbaFile(ref);
    return ref;
  }
  async function saveImageRef(ref: string) {
    const src = localPath(ref);
    const { save } = await import("@tauri-apps/plugin-dialog");
    const ext = (src.split(".").pop() || "png").toLowerCase();
    const target = await save({ defaultPath: `image.${ext}` });
    if (typeof target === "string") {
      try {
        await commands.saveImage(src, target);
        app.notice = t("已保存图片");
      } catch (e) {
        app.notice = String(e);
      }
    }
  }

  onDestroy(() => transcript.detach());
</script>

<main class="flex min-w-0 flex-1 flex-col bg-background">
  {#if !hasModels}
    <div class="flex flex-1 flex-col items-center justify-center gap-3 text-muted-foreground">
      <Icon name="square.stack.badge.plus" size={44} />
      <div class="text-[15px] font-medium text-foreground">{t("还没有配置任何模型")}</div>
      <div class="text-[13px]">{t("前往设置添加服务商与模型后即可开始对话")}</div>
      <Button variant="primary" onclick={() => openWindow("settings")}>{t("打开设置")}</Button>
    </div>
  {:else if !app.selectedId}
    <div class="flex flex-1 flex-col items-center justify-center gap-3 text-muted-foreground">
      <img src="/transcript/logo.png" alt="" class="size-[72px] object-contain" />
      <div class="text-[13px]">{t("选择或新建一个对话开始聊天")}</div>
      <Button onclick={() => newConversation()}>
        <Icon name="square.and.pencil" size={14} /> {t("新建对话")}
      </Button>
    </div>
  {:else}
    <div class="flex min-h-0 flex-1 flex-col">
      {#if app.messages.length === 0}
        <div class="flex flex-1 flex-col items-center justify-center gap-5 p-5">
          <img src="/transcript/logo.png" alt="" class="size-[72px] object-contain" />
          <div class="text-[15px] font-medium">{t("问我任何问题")}</div>
          <div class="flex w-full max-w-[440px] flex-col gap-2">
            {#each samples as q (q)}
              <button
                class="rounded-lg border border-border px-3.5 py-2.5 text-left text-[13px] hover:bg-accent"
                onclick={() => (app.input = t(q))}>{t(q)}</button
              >
            {/each}
          </div>
        </div>
      {:else}
        <iframe bind:this={iframeEl} class="flex-1 w-full border-none bg-transparent" src="/transcript/index.html" title="transcript"
        ></iframe>
      {/if}
    </div>

    {#if app.runOutput}
      <div class="flex-none border-t border-border px-3 pb-1.5 pt-1 text-[12px]">
        <div class="flex items-center gap-2 py-0.5 text-[11px] text-muted-foreground">
          <span>{t("运行面板")}</span>
          {#if app.runExit}<span class="text-muted-foreground">{app.runExit}</span>{/if}
          <span class="flex-1"></span>
          <button class="rounded px-2 py-0.5 text-[11px] text-destructive hover:bg-destructive/10" onclick={stopRun}>{t("停止生成")}</button>
          <button class="rounded px-2 py-0.5 text-[11px] text-muted-foreground hover:bg-accent" onclick={() => { app.runOutput = ""; app.runExit = null; }}>{t("清空")}</button>
        </div>
        <pre class="max-h-[140px] overflow-auto whitespace-pre-wrap rounded-md bg-muted p-2">{app.runOutput}</pre>
      </div>
    {/if}

    <div class="flex flex-none items-center gap-2 px-5 pb-0.5">
      <ModelSwitcher />
      <span class="flex-1"></span>
      {#if app.toolStatus}<span class="text-[11px] text-muted-foreground">⏳ {app.toolStatus}</span>{/if}
      {#if wsName}
        <div class="inline-flex rounded-md bg-foreground/[0.06] p-0.5">
          <button disabled={busy} class={cn("rounded px-2 py-0.5 text-[11px]", wsMode === "plan" && "bg-primary text-primary-foreground", busy && "opacity-50")} onclick={() => setWsMode("plan")}>{t("计划")}</button>
          <button disabled={busy} class={cn("rounded px-2 py-0.5 text-[11px]", wsMode === "work" && "bg-primary text-primary-foreground", busy && "opacity-50")} onclick={() => setWsMode("work")}>{t("工作")}</button>
        </div>
      {/if}
      {#if app.ragEnabled && app.messages.length > 0}
        <button class="inline-flex size-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" title={t("整理进知识库")} onclick={organize}>
          <Icon name="books.vertical" size={13} />
        </button>
      {/if}
      <AgentPicker />
    </div>

    <Composer />
    <div class="flex-none py-1 pb-2 text-center text-[11px] text-muted-foreground">{t("内容由 AI 生成，仅供参考")}</div>
  {/if}
</main>

<Sheet open={editing !== null} title={t("编辑")} width={520} onClose={() => (editing = null)}>
  <textarea
    class="w-full resize-y rounded-lg border border-input bg-background p-2.5 text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35"
    bind:value={editText}
    rows="6"
  ></textarea>
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (editing = null)}>{t("取消")}</Button>
    <Button variant="primary" onclick={saveEdit}>{t("确定")}</Button>
  </div>
</Sheet>

<Sheet open={trace !== null} title={t("运行面板")} width={560} onClose={() => (trace = null)}>
  {#if trace}
    {#if trace.events.length}
      <div class="mb-2 flex items-center gap-3 text-[11px] text-muted-foreground">
        <span>{trace.events.length} {t("个事件")}</span>
        <span>{t("共")} {trace.events.reduce((s: number, e: any) => s + (e.durationMs ?? 0), 0)} ms</span>
        <span>{trace.events.reduce((s: number, e: any) => s + (e.tokens ?? 0), 0)} tokens</span>
      </div>
      {#each trace.events as ev (ev.id)}
        <div class="flex items-baseline gap-2 border-b border-border py-1 text-[12px]">
          <span class="text-muted-foreground tabular-nums">{new Date(ev.at).toLocaleTimeString()}</span>
          <span class="min-w-[90px] text-primary">{ev.kind}</span>
          <span class="flex-1">{ev.title}</span>
          {#if ev.durationMs}<span class="text-[11px] text-muted-foreground tabular-nums">{ev.durationMs} ms</span>{/if}
          {#if ev.tokens}<span class="text-[11px] text-muted-foreground tabular-nums">{ev.tokens} tok</span>{/if}
        </div>
        {#if ev.detail}<div class="truncate py-0.5 pl-4 text-[11px] text-muted-foreground">{ev.detail}</div>{/if}
      {/each}
    {:else}
      <div class="py-3 text-center text-[12px] text-muted-foreground">{t("未找到该运行记录")}</div>
    {/if}
  {/if}
</Sheet>

{#if app.pendingTruncation}
  <div class="fixed inset-0 z-[220] grid place-items-center bg-black/30" role="presentation" onclick={() => (app.pendingTruncation = null)}>
    <div class="w-[360px] max-w-[88vw] rounded-xl border border-border bg-card p-5 text-center shadow-2xl" onclick={(e) => e.stopPropagation()}>
      <h3 class="mb-2 text-[13px] font-semibold">{t("选择保留方式")}</h3>
      <p class="text-xs leading-relaxed text-muted-foreground">
        《{app.pendingTruncation.fileName}》共 {app.pendingTruncation.content.length} 字，超出上限 20000 字。
      </p>
      <div class="mt-4 flex flex-wrap items-center justify-center gap-x-6 gap-y-2">
        <Button variant="borderless" onclick={() => (app.pendingTruncation = null)}>{t("取消")}</Button>
        <div class="flex flex-wrap justify-center gap-2">
          <Button onclick={() => resolveTruncation("head")}>{t("取开头")}</Button>
          <Button onclick={() => resolveTruncation("tail")}>{t("取末尾")}</Button>
          <Button onclick={() => resolveTruncation("both")}>{t("开头+末尾")}</Button>
        </div>
      </div>
    </div>
  </div>
{/if}

{#if app.confirmReq}
  <div class="fixed inset-0 z-[220] grid place-items-center bg-black/30" role="presentation" onclick={() => respond("deny")}>
    <div class="w-[680px] max-w-[92vw] rounded-xl border border-border bg-card p-5 text-center shadow-2xl" onclick={(e) => e.stopPropagation()}>
      <h3 class="mb-1.5 text-[13px] font-semibold">{app.confirmReq.title}</h3>
      <p class="text-xs text-muted-foreground">{app.confirmReq.message}</p>
      {#if app.confirmReq.detail}
        {#if isDiff(app.confirmReq.detail)}
          <pre class="mt-3 max-h-[60vh] overflow-auto rounded-lg bg-muted p-2.5 text-left text-[12px] leading-[1.5] whitespace-pre [tab-size:4]" style="font-family:ui-monospace,SFMono-Regular,Menlo,monospace">{@html renderDiff(app.confirmReq.detail)}</pre>
        {:else}
          <pre class="mt-3 max-h-[60vh] overflow-auto rounded-lg bg-muted p-2.5 text-left text-[12px] whitespace-pre-wrap" style="font-family:ui-monospace,SFMono-Regular,Menlo,monospace">{app.confirmReq.detail}</pre>
        {/if}
      {/if}
      <div class="mt-4 flex flex-wrap items-center justify-center gap-x-6 gap-y-2">
        <Button variant="borderless" onclick={() => respond("deny")}>{t("拒绝")}</Button>
        <div class="flex flex-wrap justify-center gap-2">
          <Button onclick={() => respond("allow")}>{t("仅本次")}</Button>
          <Button onclick={() => respond("allow", "session")}>{t("本会话允许")}</Button>
          <Button variant="primary" onclick={() => respond("allow", "always")}>{t("始终允许")}</Button>
        </div>
      </div>
    </div>
  </div>
{/if}
