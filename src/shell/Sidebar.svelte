<script lang="ts">
  import { commands } from "../ipc";
  import type { Conversation_Serialize } from "../ipc/bindings";
  import { app, openConversation, reloadAll, renderMessages } from "../lib/app.svelte";
  import { t } from "../lib/i18n.svelte";
  import { cn } from "$lib/utils";
  import Icon from "../ui/Icon.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";

  let search = $state("");
  let hoveredId = $state<string | null>(null);
  let pendingDelete = $state<string | null>(null);
  let deletingAll = $state(false);
  let renamingId = $state<string | null>(null);
  let renameText = $state("");

  function startOfToday(): number {
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    return d.getTime();
  }

  const groups = $derived.by(() => {
    const q = search.trim().toLowerCase();
    const list = app.conversations.filter((c) => !q || c.title.toLowerCase().includes(q));
    const today: Conversation_Serialize[] = [];
    const week: Conversation_Serialize[] = [];
    const earlier: Conversation_Serialize[] = [];
    const now = Date.now();
    const start = startOfToday();
    for (const c of list) {
      const tm = new Date(c.updatedAt).getTime();
      if (isNaN(tm)) earlier.push(c);
      else if (tm >= start) today.push(c);
      else if (now - tm < 7 * 86400000) week.push(c);
      else earlier.push(c);
    }
    const out: { title: string; items: Conversation_Serialize[] }[] = [];
    if (today.length) out.push({ title: t("今天"), items: today });
    if (week.length) out.push({ title: t("本周"), items: week });
    if (earlier.length) out.push({ title: t("更早"), items: earlier });
    return out;
  });

  async function confirmDelete() {
    const id = pendingDelete;
    pendingDelete = null;
    if (!id) return;
    await commands.convDelete(id);
    if (app.selectedId === id) {
      app.selectedId = null;
      app.messages = [];
      renderMessages();
    }
    await reloadAll();
  }

  async function confirmDeleteAll() {
    deletingAll = false;
    await commands.convDeleteAll();
    app.selectedId = null;
    app.messages = [];
    renderMessages();
    await reloadAll();
  }

  function beginRename(c: Conversation_Serialize) {
    renamingId = c.id;
    renameText = c.title;
  }
  async function commitRename() {
    const id = renamingId;
    const text = renameText.trim();
    renamingId = null;
    if (id && text) {
      await commands.convRename(id, text);
      await reloadAll();
    }
  }
</script>

<aside class="flex w-[235px] flex-none flex-col border-r border-border bg-muted">
  <div class="px-2.5 pt-2 pb-1.5">
    <div class="flex items-center gap-1.5 rounded-lg bg-foreground/[0.05] px-2 py-1.5 text-muted-foreground focus-within:ring-2 focus-within:ring-ring/30">
      <Icon name="magnifyingglass" size={13} />
      <input
        placeholder={t("搜索会话")}
        bind:value={search}
        class="flex-1 border-none bg-transparent text-[12px] text-foreground outline-none placeholder:text-muted-foreground"
      />
    </div>
  </div>

  <div class="flex-1 overflow-y-auto px-2 pb-2">
    {#if app.conversations.length === 0}
      <div class="flex flex-col items-center gap-2 pt-12 text-[12px] text-muted-foreground">
        <Icon name="bubble.left.and.bubble.right" size={26} />
        <span>{t("暂无会话")}</span>
      </div>
    {:else}
      {#each groups as group (group.title)}
        <div class="px-2 pt-2.5 pb-0.5 text-[11px] font-semibold text-muted-foreground">{group.title}</div>
        {#each group.items as c (c.id)}
          <div
            role="button"
            tabindex="0"
            class={cn(
              "group flex h-[30px] items-center gap-1.5 rounded-md px-2 hover:bg-accent",
              c.id === app.selectedId && "bg-primary/12",
            )}
            onmouseenter={() => (hoveredId = c.id)}
            onmouseleave={() => (hoveredId = null)}
            onclick={() => openConversation(c.id)}
            ondblclick={() => beginRename(c)}
            onkeydown={(e: KeyboardEvent) => e.key === "Enter" && openConversation(c.id)}
          >
            {#if renamingId === c.id}
              <input
                class="flex-1 rounded border border-primary bg-background px-1 py-0.5 text-[12px] outline-none"
                bind:value={renameText}
                autofocus
                onclick={(e: MouseEvent) => e.stopPropagation()}
                onkeydown={(e: KeyboardEvent) => {
                  if (e.key === "Enter") commitRename();
                  if (e.key === "Escape") renamingId = null;
                }}
                onblur={commitRename}
              />
            {:else}
              <span class="flex-1 truncate text-[12px]">{c.title}</span>
            {/if}
            {#if app.generating[c.id]}
              <span class="size-3 flex-none animate-spin rounded-full border-2 border-border border-t-primary"></span>
            {:else if app.unread[c.id]}
              <span class="size-2 flex-none rounded-full bg-primary"></span>
            {/if}
            <span class={cn("flex", hoveredId === c.id ? "opacity-100" : "opacity-0")}>
              <IconButton
                name="trash"
                size={13}
                title={t("删除")}
                onclick={(e: MouseEvent) => {
                  e.stopPropagation();
                  pendingDelete = c.id;
                }}
              />
            </span>
          </div>
        {/each}
      {/each}
    {/if}
  </div>

  {#if app.conversations.length > 0}
    <button
      class="flex h-[34px] flex-none items-center justify-center gap-1.5 border-t border-border px-4 text-[11px] text-muted-foreground hover:bg-accent hover:text-destructive"
      onclick={() => (deletingAll = true)}
    >
      <Icon name="trash" size={12} />
      <span>{t("删除全部会话")}</span>
    </button>
  {/if}
</aside>

<ConfirmDialog
  open={pendingDelete !== null}
  title={t("删除对话？")}
  message={t("此操作无法撤销")}
  confirmText={t("删除")}
  cancelText={t("取消")}
  destructive
  onConfirm={confirmDelete}
  onCancel={() => (pendingDelete = null)}
/>
<ConfirmDialog
  open={deletingAll}
  title={t("删除全部会话？")}
  message={t("将删除全部会话，此操作无法撤销")}
  confirmText={t("全部删除")}
  cancelText={t("取消")}
  destructive
  onConfirm={confirmDeleteAll}
  onCancel={() => (deletingAll = false)}
/>
