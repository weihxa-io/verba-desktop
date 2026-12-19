<script lang="ts">
  import { onDestroy } from "svelte";
  import { commands, convertFileSrc } from "../ipc";
  import { app, transcript, newConversation, sendText, resolveTruncation } from "../lib/app.svelte";
  import { openWindow } from "../lib/windows";
  import { t } from "../lib/i18n.svelte";
  import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
  import { renderDiff, isDiff } from "../transcript/html";
  import Button from "../ui/Button.svelte";
  import Icon from "../ui/Icon.svelte";
  import Sheet from "../ui/Sheet.svelte";
  import ModelSwitcher from "./ModelSwitcher.svelte";
  import AgentPicker from "./AgentPicker.svelte";
  import Composer from "./Composer.svelte";

  let iframeEl: HTMLIFrameElement | undefined = $state();
  let viewer: { images: string[]; index: number } | null = $state(null);
  let zoom = $state(1);
  function viewerStep(delta: number) {
    if (!viewer) return;
    const n = viewer.images.length;
    viewer = { ...viewer, index: (viewer.index + delta + n) % n };
    zoom = 1;
  }
  function setZoom(z: number) {
    zoom = Math.min(6, Math.max(0.25, z));
  }
  $effect(() => {
    if (!viewer) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") viewer = null;
      else if (e.key === "ArrowLeft") viewerStep(-1);
      else if (e.key === "ArrowRight") viewerStep(1);
      else if (e.key === "+" || e.key === "=") setZoom(zoom + 0.25);
      else if (e.key === "-") setZoom(zoom - 0.25);
      else if (e.key === "0") zoom = 1;
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  let editing: { id: string; content: string } | null = $state(null);
  let editText = $state("");
  let trace: { id: string; events: any[] } | null = $state(null);

  const hasModels = $derived(app.models.length > 0);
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
      viewer = { images: e.images as string[], index: (e.index as number) ?? 0 };
      zoom = 1;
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

  function imgSrc(ref: string) {
    if (/^https?:\/\//i.test(ref)) return ref;
    try {
      return convertFileSrc(ref);
    } catch {
      return ref;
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

{#if viewer}
  <div class="fixed inset-0 z-[300] flex flex-col bg-black/85" role="presentation" onclick={() => (viewer = null)}>
    <div class="flex items-center justify-center gap-1 py-2 text-white/90" onclick={(e) => e.stopPropagation()}>
      {#if viewer.images.length > 1}
        <button class="rounded-md px-2 py-1 text-[13px] hover:bg-white/10" title={t("上一张")} onclick={() => viewerStep(-1)}>‹</button>
        <span class="min-w-[42px] text-center text-[12px] tabular-nums">{viewer.index + 1} / {viewer.images.length}</span>
        <button class="rounded-md px-2 py-1 text-[13px] hover:bg-white/10" title={t("下一张")} onclick={() => viewerStep(1)}>›</button>
        <span class="mx-2 h-5 w-px bg-white/20"></span>
      {/if}
      <button class="rounded-md px-2 py-1 text-[13px] hover:bg-white/10" title={t("缩小")} onclick={() => setZoom(zoom - 0.25)}>−</button>
      <span class="min-w-[42px] text-center text-[12px] tabular-nums">{Math.round(zoom * 100)}%</span>
      <button class="rounded-md px-2 py-1 text-[13px] hover:bg-white/10" title={t("放大")} onclick={() => setZoom(zoom + 0.25)}>+</button>
      <button class="rounded-md px-2 py-1 text-[12px] hover:bg-white/10" title={t("重置")} onclick={() => (zoom = 1)}>{t("重置")}</button>
    </div>
    <div class="grid flex-1 place-items-center overflow-auto p-4" onclick={() => (viewer = null)}>
      <img
        src={imgSrc(viewer.images[viewer.index])}
        alt=""
        style="transform: scale({zoom});"
        class="max-h-[80vh] max-w-[88vw] rounded-lg transition-transform"
        onclick={(e) => e.stopPropagation()}
      />
    </div>
  </div>
{/if}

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
    {#each trace.events as ev (ev.id)}
      <div class="flex items-baseline gap-2 border-b border-border py-1 text-[12px]">
        <span class="text-muted-foreground tabular-nums">{new Date(ev.at).toLocaleTimeString()}</span>
        <span class="min-w-[90px] text-primary">{ev.kind}</span>
        <span>{ev.title}</span>
        {#if ev.detail}<span class="truncate text-muted-foreground">{ev.detail}</span>{/if}
      </div>
    {/each}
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
