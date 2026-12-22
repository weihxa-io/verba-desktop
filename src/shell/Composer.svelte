<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import { app, send, ingestFile, ingestImageData, reloadAll, isGenerating } from "../lib/app.svelte";
  import { t } from "../lib/i18n.svelte";
  import { cn, baseName } from "$lib/utils";
  import Icon from "../ui/Icon.svelte";
  import Sheet from "../ui/Sheet.svelte";
  import Field from "../ui/Field.svelte";
  import Button from "../ui/Button.svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";

  let searchEnabled = $state(true);
  let knowledgeEnabled = $state(false);
  let skills: { id: string; name: string }[] = $state([]);
  let skillsEnabled = $state(false);
  let skillOpen = $state(false);
  let wsOpen = $state(false);
  let wsCfg: any = $state({ detectedType: "", build: "", test: "", run: "", lint: "" });

  const conv = $derived(app.conversations.find((c) => c.id === app.selectedId));
  const workspaceName = $derived(
    conv?.workspacePath ? baseName(conv.workspacePath) : null,
  );
  const selectedSkill = $derived(skills.find((s) => s.id === app.forcedSkillId));
  const busy = $derived(isGenerating(app.selectedId));

  onMount(async () => {
    const tools = await commands.toolList();
    searchEnabled = tools.find((t) => t.name === "web_search")?.enabled ?? true;
    knowledgeEnabled = conv?.knowledgeEnabled ?? false;
    try {
      const ss = await commands.skillState();
      skillsEnabled = ss.enabled;
      // 仅列出已启用的技能（与旧版一致）
      skills = ss.skills
        .filter((s) => ss.on[s.id] !== false)
        .map((s) => ({ id: s.id, name: s.name }));
    } catch {
      /* ignore */
    }
  });

  $effect(() => {
    knowledgeEnabled = conv?.knowledgeEnabled ?? false;
  });

  let composerH = $state(Number(localStorage.getItem("composerH")) || 44);
  function startResize(e: PointerEvent) {
    e.preventDefault();
    const startY = e.clientY;
    const startH = composerH;
    const move = (ev: PointerEvent) => {
      composerH = Math.min(320, Math.max(44, startH + (startY - ev.clientY)));
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      localStorage.setItem("composerH", String(composerH));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  async function toggleSearch() {
    searchEnabled = !searchEnabled;
    await commands.toolSetWebSearch(searchEnabled);
  }
  async function toggleKnowledge() {
    if (!app.selectedId) return;
    knowledgeEnabled = !knowledgeEnabled;
    await commands.convSetKnowledge(app.selectedId, knowledgeEnabled);
    await reloadAll();
  }
  async function pickWorkspace() {
    if (!app.selectedId) return;
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string") {
      await commands.convSetWorkspace(app.selectedId, dir);
      await commands.workspaceRemember(dir);
      await reloadAll();
    }
  }
  async function clearWorkspace() {
    if (!app.selectedId) return;
    await commands.convSetWorkspace(app.selectedId, null);
    await commands.convSetWorkspaceMode(app.selectedId, null);
    await reloadAll();
  }
  async function openWorkspaceSettings() {
    if (!conv?.workspacePath) return;
    const c: any = await commands.workspaceCommandConfig(conv.workspacePath);
    wsCfg = {
      detectedType: c.detectedType ?? "",
      build: c.build ?? "",
      test: c.test ?? "",
      run: c.run ?? "",
      lint: c.lint ?? "",
    };
    wsOpen = true;
  }
  async function saveWorkspaceSettings() {
    if (!conv?.workspacePath) return;
    await commands.workspaceSetCommandConfig(conv.workspacePath, {
      detectedType: wsCfg.detectedType,
      build: wsCfg.build || null,
      test: wsCfg.test || null,
      run: wsCfg.run || null,
      lint: wsCfg.lint || null,
    });
    wsOpen = false;
  }

  async function pickFile() {
    const f = await openDialog({ multiple: true });
    const files = Array.isArray(f) ? f : f ? [f] : [];
    for (const path of files) {
      if (typeof path === "string") await ingestFile(path);
    }
  }

  function onPaste(e: ClipboardEvent) {
    const items = e.clipboardData?.items;
    if (!items) return;
    for (const it of items) {
      if (it.type.startsWith("image/")) {
        const file = it.getAsFile();
        if (file) {
          e.preventDefault();
          const reader = new FileReader();
          reader.onload = () => {
            if (typeof reader.result === "string") void ingestImageData(reader.result);
          };
          reader.readAsDataURL(file);
        }
        return;
      }
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      send();
    }
  }

  const ctl = "inline-flex items-center gap-1 rounded-md px-1.5 py-1 text-[13px] text-muted-foreground hover:bg-accent hover:text-foreground";
  const ctlOn = "text-primary hover:text-primary";
</script>

<div class="flex-none px-5 pt-1.5 pb-1">
  {#if app.processingAttachment}
    <div class="flex items-center gap-1.5 px-0.5 pb-1 text-[11px] text-muted-foreground">
      <Icon name="paperclip" size={13} /> {t("正在处理附件")}…
    </div>
  {/if}
  <div class="rounded-xl border border-border bg-background px-2.5 pb-1.5 pt-2 transition-colors focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/15">
    <div class="h-2 cursor-ns-resize" role="separator" aria-orientation="horizontal" onpointerdown={startResize}></div>
    <textarea
      bind:value={app.input}
      style="height: {composerH}px"
      placeholder={t("输入消息，Enter 发送，Shift+Enter 换行")}
      onkeydown={onKey}
      onpaste={onPaste}
      class="w-full resize-none border-none bg-transparent text-[13px] leading-relaxed text-foreground outline-none placeholder:text-muted-foreground"
    ></textarea>
    <div class="mt-1 flex items-center gap-3">
      <div class="flex items-center gap-1">
        {#if skillsEnabled && skills.length}
          <div class="relative">
            <button class={cn(ctl, selectedSkill && ctlOn)} title={t("技能")} onclick={() => (skillOpen = !skillOpen)}>
              <Icon name="wand.and.stars" size={15} />
              {#if selectedSkill}<span class="max-w-[130px] truncate text-[11px]">{selectedSkill.name}</span>{/if}
            </button>
            {#if skillOpen}
              <div class="fixed inset-0 z-[55]" onclick={() => (skillOpen = false)}></div>
              <div class="absolute bottom-8 left-0 z-[60] flex min-w-[180px] flex-col rounded-lg border border-border bg-popover p-1 shadow-xl">
                <button class="rounded px-2.5 py-1.5 text-left text-[12px] hover:bg-accent" onclick={() => { app.forcedSkillId = null; skillOpen = false; }}>{t("无（普通对话）")}</button>
                {#each skills as s (s.id)}
                  <button class="rounded px-2.5 py-1.5 text-left text-[12px] hover:bg-accent" onclick={() => { app.forcedSkillId = s.id; skillOpen = false; }}>{s.name}</button>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
        <button class={cn(ctl, searchEnabled && ctlOn)} title={t("联网搜索")} onclick={toggleSearch}><Icon name="globe" size={15} /></button>
        <button class={cn(ctl, knowledgeEnabled && ctlOn)} title={t("知识库自动检索")} onclick={toggleKnowledge}><Icon name="books.vertical" size={15} /></button>
      </div>
      <div class="h-5 w-px bg-border"></div>
      <div class="flex items-center gap-1">
        <button class={ctl} title={t("导入文件")} onclick={pickFile}><Icon name="paperclip" size={15} /></button>
        <button class={cn(ctl, !!workspaceName && ctlOn)} title={t("工作区")} onclick={pickWorkspace}>
          <Icon name="folder" size={15} />
          {#if workspaceName}<span class="max-w-[120px] truncate text-[11px]">{workspaceName}</span>{/if}
        </button>
        {#if workspaceName}
          <button class={ctl} title={t("工作区设置")} onclick={openWorkspaceSettings}><Icon name="wrench.and.screwdriver" size={14} /></button>
          <button class={ctl} title={t("清除工作区")} onclick={clearWorkspace}><Icon name="xmark" size={12} /></button>
        {/if}
      </div>
      <span class="flex-1"></span>
      {#if busy}
        <button
          class="inline-flex size-7 items-center justify-center rounded-full bg-destructive text-white"
          title={t("停止生成")}
          onclick={() => {
            const id = app.selectedId ? app.assistant[app.selectedId] : null;
            if (id) void commands.llmCancel(id);
          }}
        >
          <Icon name="stop" size={12} />
        </button>
      {:else}
        <button
          class={cn(
            "inline-flex size-7 items-center justify-center rounded-full bg-primary text-primary-foreground",
            !app.input.trim() && "opacity-30",
          )}
          title={t("发送")}
          onclick={send}
        >
          <Icon name="arrow.up" size={14} strokeWidth={2.2} />
        </button>
      {/if}
    </div>
  </div>
</div>

<Sheet open={wsOpen} title={t("工作区设置")} width={460} onClose={() => (wsOpen = false)}>
  <div class="text-[11px] text-muted-foreground">{t("探测到项目类型")}：{wsCfg.detectedType || "—"}</div>
  <Field label={t("构建命令")} bind:value={wsCfg.build} placeholder="npm run build" />
  <Field label={t("测试命令")} bind:value={wsCfg.test} placeholder="npm test" />
  <Field label={t("运行命令")} bind:value={wsCfg.run} placeholder="npm run dev" />
  <Field label={t("静态检查")} bind:value={wsCfg.lint} placeholder="npm run lint" />
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (wsOpen = false)}>{t("取消")}</Button>
    <Button variant="primary" onclick={saveWorkspaceSettings}>{t("保存")}</Button>
  </div>
</Sheet>
