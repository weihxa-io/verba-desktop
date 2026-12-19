<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
  import { t } from "../lib/i18n.svelte";
  import { cn } from "$lib/utils";
  import Icon from "../ui/Icon.svelte";
  import Button from "../ui/Button.svelte";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";

  const params = new URLSearchParams(location.search);
  const graphID = params.get("id") ?? "";

  let records: any[] = $state([]);
  let selectedID: string | null = $state(null);
  let pendingDelete: string | null = $state(null);
  let pendingClear = $state(false);

  const selected = $derived(records.find((r: any) => r.id === selectedID) ?? null);

  async function load() {
    const all = await commands.graphHistory();
    records = (all as any[]).filter((r: any) => (r.workflowId ?? "") === graphID);
    if (!selectedID && records.length) selectedID = records[0].id ?? null;
    if (selectedID && !records.some((r: any) => r.id === selectedID)) selectedID = records[0]?.id ?? null;
  }
  onMount(load);

  async function confirmDelete() {
    const id = pendingDelete;
    pendingDelete = null;
    if (id) {
      await commands.graphHistoryDelete(id);
      await load();
    }
  }
  async function confirmClear() {
    pendingClear = false;
    for (const r of [...records]) await commands.graphHistoryDelete(r.id);
    selectedID = null;
    await load();
  }

  function statusLabel(s: string): string {
    return s === "done" ? t("完成") : s === "cancelled" ? t("已终止") : t("失败");
  }
  function fmt(iso: string): string {
    if (!iso) return "";
    const d = new Date(iso);
    return isNaN(d.getTime()) ? iso : d.toLocaleString();
  }
</script>

<div class="flex h-full min-h-0">
  <div class="flex w-[260px] flex-none flex-col border-r border-border">
    <div class="flex items-center gap-2 px-3 py-3">
      <span class="text-[14px] font-semibold">{t("运行历史")}</span>
      <span class="flex-1"></span>
      <Button size="sm" variant="destructive" disabled={records.length === 0} onclick={() => (pendingClear = true)}><Icon name="trash" size={13} /> {t("清空全部")}</Button>
    </div>
    <div class="min-h-0 flex-1 overflow-y-auto border-t border-border pb-2">
      {#if records.length === 0}
        <div class="flex h-full items-center justify-center text-[12px] text-muted-foreground">{t("暂无运行记录")}</div>
      {:else}
        {#each records as r (r.id)}
          <div role="button" tabindex="0"
            class={cn("group mx-1.5 my-0.5 flex items-center gap-2 rounded-md px-2 py-1.5 text-[12px] hover:bg-accent", r.id === selectedID && "bg-primary/12")}
            onclick={() => (selectedID = r.id)} onkeydown={(e: KeyboardEvent) => e.key === "Enter" && (selectedID = r.id)}>
            <span class={cn("size-2 flex-none rounded-full", r.status === "done" ? "bg-emerald-500" : r.status === "cancelled" ? "bg-muted-foreground" : "bg-destructive")}></span>
            <div class="flex min-w-0 flex-1 flex-col">
              <span class="truncate">{r.name}</span>
              <span class="truncate text-[11px] text-muted-foreground">{fmt(r.finishedAt ?? r.startedAt)}</span>
            </div>
            <button class="rounded p-0.5 text-muted-foreground opacity-0 hover:bg-accent hover:text-destructive group-hover:opacity-100" title={t("删除")} onclick={(e) => { e.stopPropagation(); pendingDelete = r.id; }}><Icon name="trash" size={12} /></button>
          </div>
        {/each}
      {/if}
    </div>
  </div>

  <div class="min-w-0 flex-1 overflow-y-auto bg-background px-5 py-4">
    {#if selected}
      <div class="flex items-center gap-2">
        <span class={cn("size-2.5 flex-none rounded-full", selected.status === "done" ? "bg-emerald-500" : selected.status === "cancelled" ? "bg-muted-foreground" : "bg-destructive")}></span>
        <span class="text-[14px] font-semibold">{selected.name}</span>
        <span class="text-[12px] text-muted-foreground">{statusLabel(selected.status)}</span>
        <span class="flex-1"></span>
        <span class="text-[11px] text-muted-foreground">{fmt(selected.finishedAt ?? selected.startedAt)}</span>
      </div>

      {#if selected.inputSummary}
        <div class="mt-3 flex flex-col gap-1.5"><div class="text-[11px] font-semibold uppercase text-muted-foreground">{t("输入")}</div>
          <pre class="whitespace-pre-wrap rounded-md bg-muted p-2.5 text-[12px]">{selected.inputSummary}</pre></div>
      {/if}

      <div class="mt-4 flex flex-col gap-2">
        {#each (selected.steps ?? []) as s, i (i)}
          <div class="flex items-start gap-2">
            <span class="mt-1.5 size-1.5 flex-none rounded-full bg-muted-foreground"></span>
            <div class="flex min-w-0 flex-1 flex-col gap-1">
              <span class="text-[13px]">{s.title || `${i + 1}`}</span>
              {#if s.output}<pre class="max-h-[220px] overflow-auto whitespace-pre-wrap rounded-md bg-muted p-2 text-[12px] text-muted-foreground">{String(s.output).length > 6000 ? "…\n" + String(s.output).slice(-6000) : s.output}</pre>{/if}
            </div>
          </div>
        {/each}
      </div>

      {#if selected.finalOutput}
        <div class="mt-4 flex flex-col gap-1.5"><div class="text-[11px] font-semibold uppercase text-muted-foreground">{t("最终输出")}</div>
          <pre class="max-h-[360px] overflow-auto whitespace-pre-wrap rounded-md bg-muted p-2.5 text-[12px]">{String(selected.finalOutput).slice(-20000)}</pre></div>
      {/if}

      {#if selected.artifacts?.length}
        <div class="mt-4 flex flex-col gap-1.5"><div class="text-[11px] font-semibold uppercase text-muted-foreground">{t("产物")} · {selected.artifacts.length}</div>
          {#each selected.artifacts as a (a.id)}
            <div class="flex items-center gap-2 rounded-md border border-border px-2.5 py-1.5 text-[12px]"><Icon name="doc.text" size={13} /><span class="flex-1 truncate">{a.name}</span>
              <button class="rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground" title={t("打开")} onclick={() => openPath(a.path)}><Icon name="arrow.up" size={12} /></button>
              <button class="rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground" title={t("在访达中显示")} onclick={() => revealItemInDir(a.path)}><Icon name="folder" size={12} /></button>
            </div>
          {/each}
        </div>
      {/if}
    {:else}
      <div class="flex h-full items-center justify-center text-[12px] text-muted-foreground">{t("选择一条记录查看详情")}</div>
    {/if}
  </div>
</div>

<ConfirmDialog open={pendingDelete !== null} title={t("删除这条运行记录？")} message={t("此操作无法撤销。")} confirmText={t("删除")} cancelText={t("取消")} destructive onConfirm={confirmDelete} onCancel={() => (pendingDelete = null)} />
<ConfirmDialog open={pendingClear} title={t("清空该工作流的全部运行历史？")} message={t("将删除全部运行记录，此操作无法撤销。")} confirmText={t("清空")} cancelText={t("取消")} destructive onConfirm={confirmClear} onCancel={() => (pendingClear = false)} />
