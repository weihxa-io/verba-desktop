<script lang="ts">
  import { onMount } from "svelte";
  import { type UnlistenFn } from "../ipc";
  import { initApp, ingestFile, newConversation, app } from "../lib/app.svelte";
  import { t } from "../lib/i18n.svelte";
  import { wf, wireWorkflowEvents } from "../lib/wfStore.svelte";
  import { cn } from "$lib/utils";
  import Icon from "../ui/Icon.svelte";
  import Toolbar from "./Toolbar.svelte";
  import Sidebar from "./Sidebar.svelte";
  import ChatDetail from "./ChatDetail.svelte";
  import WorkflowSidebar from "./WorkflowSidebar.svelte";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";

  let section = $state(localStorage.getItem("section") || "chat");
  let switchConfirm = $state(false);
  let pendingSection: string | null = null;
  function applySection(s: string) {
    section = s;
    localStorage.setItem("section", s);
  }
  function setSection(s: string) {
    if (s === "chat" && section === "workflow" && wf.dirty) {
      pendingSection = s;
      switchConfirm = true;
      return;
    }
    applySection(s);
  }
  function onSwitchConfirm() {
    switchConfirm = false;
    wf.dirty = false;
    applySection(pendingSection ?? "chat");
    pendingSection = null;
  }
  function onSwitchCancel() {
    switchConfirm = false;
    pendingSection = null;
  }

  let unlisten: UnlistenFn[] = [];
  let modeKey = $state("p");
  let modeMods: string[] = $state(["cmd", "shift"]);
  let modeDisabled = $state(false);
  async function togglePlanWork() {
    const { commands } = await import("../ipc");
    const c = app.conversations.find((x) => x.id === app.selectedId) as any;
    if (!c?.workspacePath || !app.selectedId) return;
    if ((app.assistant?.[app.selectedId] ?? null)) return;
    const next = c.workspaceMode === "plan" ? "work" : "plan";
    await commands.convSetWorkspaceMode(app.selectedId, next);
    const { reloadAll } = await import("../lib/app.svelte");
    await reloadAll();
  }
  function onKeydown(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "n") {
      e.preventDefault();
      void newConversation();
      return;
    }
    if (!modeDisabled) {
      // Windows 上没有 Cmd：设置里的「cmd」修饰键按 Ctrl 解释（与全局热键 CommandOrControl 一致）
      const isWin = navigator.platform.toLowerCase().includes("win");
      const needCmd = isWin ? modeMods.includes("ctrl") : modeMods.includes("cmd");
      const needShift = modeMods.includes("shift");
      const needAlt = modeMods.includes("alt");
      const needCtrl = isWin ? modeMods.includes("cmd") : modeMods.includes("ctrl");
      if (
        e.key.toLowerCase() === modeKey.toLowerCase() &&
        e.metaKey === needCmd &&
        e.shiftKey === needShift &&
        e.altKey === needAlt &&
        e.ctrlKey === needCtrl
      ) {
        e.preventDefault();
        void togglePlanWork();
      }
    }
  }
  onMount(() => {
    window.addEventListener("keydown", onKeydown);
    void (async () => {
      unlisten = await initApp();
      void wireWorkflowEvents();
      try {
        const { commands } = await import("../ipc");
        const s = await commands.settingsGet();
        modeKey = s.workspaceModeShortcutKey || "p";
        modeMods = s.workspaceModeShortcutMods ?? ["cmd", "shift"];
        modeDisabled = s.workspaceModeShortcutDisabled;
      } catch {
        /* ignore */
      }
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const win = getCurrentWindow();
      void win.setTitle(t("知言"));
      const { listen } = await import("@tauri-apps/api/event");
      unlisten.push(await listen("lang://changed", () => { void win.setTitle(t("知言")); }));
      unlisten.push(await listen("mode://toggle", () => { void togglePlanWork(); }));
      unlisten.push(
        await win.onDragDropEvent(async (e) => {
          if (e.payload.type !== "drop") return;
          for (const path of e.payload.paths) {
            await ingestFile(path);
          }
        }),
      );
    })();
    return () => {
      window.removeEventListener("keydown", onKeydown);
      unlisten.forEach((u) => u());
    };
  });

  const railBtn = "flex size-9 items-center justify-center rounded-lg text-muted-foreground hover:bg-accent hover:text-foreground";

  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => {
    const n = app.notice;
    if (n) {
      if (noticeTimer) clearTimeout(noticeTimer);
      const ms = /已保存|Saved/.test(n) ? 12000 : 6000;
      noticeTimer = setTimeout(() => {
        if (app.notice === n) app.notice = "";
      }, ms);
    }
  });
</script>

<div class="flex h-full flex-col">
  <Toolbar section={section} />
  <div class="flex min-h-0 flex-1">
    <nav class="flex w-[52px] flex-none flex-col items-center gap-1 border-r border-border bg-muted pt-2">
      <button class={cn(railBtn, section === "chat" && "bg-primary/12 text-primary")} title={t("对话")} onclick={() => setSection("chat")}>
        <Icon name="bubble.left.and.bubble.right" size={18} />
      </button>
      <button class={cn(railBtn, section === "workflow" && "bg-primary/12 text-primary")} title={t("工作流")} onclick={() => setSection("workflow")}>
        <Icon name="point.3" size={18} />
      </button>
    </nav>
    {#if section === "chat"}
      <Sidebar />
      <ChatDetail />
    {:else}
      <WorkflowSidebar />
    {/if}
  </div>
</div>

{#if app.notice}
  <div class="fixed left-1/2 top-3 z-[280] flex max-w-[640px] -translate-x-1/2 items-center gap-2 rounded-lg border border-border bg-popover py-2 pl-3 pr-2 text-[12px] shadow-lg">
    <Icon name="exclamationmark.triangle" size={13} />
    <span class="truncate">{app.notice}</span>
    <button class="inline-flex rounded-full p-0.5 text-muted-foreground hover:bg-accent" onclick={() => (app.notice = "")}><Icon name="xmark" size={11} /></button>
  </div>
{/if}

<ConfirmDialog open={switchConfirm} title={t("有未保存的修改，放弃吗？")}
  message={t("未保存的修改将丢失。")}
  confirmText={t("放弃")} cancelText={t("取消")} destructive
  onConfirm={onSwitchConfirm} onCancel={onSwitchCancel} />
