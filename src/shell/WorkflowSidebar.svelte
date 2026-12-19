<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import { save as saveDialog, open as openDialog } from "@tauri-apps/plugin-dialog";
  import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { t } from "../lib/i18n.svelte";
  import { cn } from "$lib/utils";
  import { openWorkflowHistory } from "../lib/windows";
  import { wf, wireWorkflowEvents, runningList, stepsFor, isLiveActive } from "../lib/wfStore.svelte";
  import Icon from "../ui/Icon.svelte";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import Sheet from "../ui/Sheet.svelte";
  import WorkflowGraphEditor from "../managers/WorkflowGraphEditor.svelte";
  import WorkflowRunCanvas from "../managers/WorkflowRunCanvas.svelte";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";

  let graphs: any[] = $state([]);
  let search = $state("");
  let collapsed: Record<string, boolean> = $state({ builtin: false, mine: false, history: false });
  let runInputsOpen = $state(false);
  let runInputVals: Record<string, string> = $state({});
  let pendingRunGraph: any = $state(null);
  let notice = $state("");
  let exportFormat = $state("md");
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  let stopConfirm = $state(false);
  let stopRunId = $state<string | null>(null);
  let discardOpen = $state(false);
  let pendingAfterDiscard: (() => void) | null = null;
  let pendingConfirm = $state<{ title: string; message: string; confirmText: string; run: () => void } | null>(null);

  const builtinWf = $derived(graphs.filter((g) => g.isBuiltin && (!search || g.name.includes(search))));
  const mineWf = $derived(graphs.filter((g) => !g.isBuiltin && (!search || g.name.includes(search))));
  const selectedRun = $derived(wf.runs.find((r: any) => r.id === wf.selectedRunId) ?? null);
  const liveEntry = $derived(wf.liveRunId ? wf.active[wf.liveRunId] : null);
  const liveList = $derived(liveEntry ? stepsFor(liveEntry) : []);
  const liveRunning = $derived(!!liveEntry && (liveEntry.status === "running" || liveEntry.status === "queued"));

  function showNotice(m: string) { notice = m; if (noticeTimer) clearTimeout(noticeTimer); noticeTimer = setTimeout(() => (notice = ""), 3000); }
  async function load() {
    graphs = await commands.graphList();
    wf.runs = await commands.graphHistory();
  }
  // 有未保存改动时，经确认弹窗后再执行
  function guardDirty(run: () => void) {
    if (wf.dirty) {
      pendingAfterDiscard = run;
      discardOpen = true;
    } else {
      run();
    }
  }
  function confirmDiscard() {
    discardOpen = false;
    wf.dirty = false;
    const a = pendingAfterDiscard;
    pendingAfterDiscard = null;
    a?.();
  }
  function cancelDiscard() {
    discardOpen = false;
    pendingAfterDiscard = null;
  }
  function selectGraph(g: any, force = false) {
    if (!force && wf.dirty) { guardDirty(() => selectGraph(g, true)); return; }
    wf.selectedRunId = null;
    wf.selectedGraphId = g.id;
    wf.editing = JSON.parse(JSON.stringify(g));
    wf.editing.subgraphs = wf.editing.subgraphs ?? {};
    wf.dirty = false;
    wf.view = "graph";
  }
  onMount(async () => {
    void wireWorkflowEvents();
    await load();
    if (!wf.selectedGraphId && graphs.length) selectGraph(graphs[0]);
  });

  function newGraph() {
    if (wf.dirty) { guardDirty(newGraph); return; }
    const g = { version: 1, id: crypto.randomUUID(), name: t("新工作流"), description: "", inputs: [], modelConfigID: null, workspacePath: null, trigger: null, nodes: [{ id: crypto.randomUUID(), type: "start", title: "", position: { x: 40, y: 80 }, outputVar: "", config: defaultCfg(), iterates: false }], edges: [], subgraphs: {}, isBuiltin: false };
    wf.selectedRunId = null;
    wf.selectedGraphId = g.id;
    wf.editing = g;
    wf.dirty = true;
    wf.view = "graph";
  }
  function defaultCfg() { return { prompt: "", agentID: null, modelConfigID: null, toolName: "", toolArguments: "", template: "", message: "", itemsExpression: "", itemVar: "item", condition: "" }; }
  async function onEditorSave(g: any, invalidCount = 0) {
    wf.editing = JSON.parse(JSON.stringify(g));
    wf.editing.isBuiltin = false;
    wf.dirty = false;
    await load();
    wf.selectedGraphId = wf.editing.id;
    showNotice(invalidCount > 0 ? `${t("已保存")}（${invalidCount} ${t("个节点未完成配置")}）` : t("已保存"));
  }
  async function duplicateCurrent() {
    if (!wf.editing) return;
    const g = { ...JSON.parse(JSON.stringify(wf.editing)), id: crypto.randomUUID(), name: `${wf.editing.name}（副本）`, isBuiltin: false };
    await commands.graphUpsert(g);
    await load();
    selectGraph(g, true);
  }
  function confirmPending() {
    const a = pendingConfirm;
    pendingConfirm = null;
    a?.run();
  }
  async function deleteCurrent() {
    if (!wf.editing || wf.editing.isBuiltin) return;
    const id = wf.editing.id;
    const name = wf.editing.name;
    pendingConfirm = {
      title: t("删除工作流？"),
      message: `${t("将删除")}「${name}」。${t("此操作无法撤销。")}`,
      confirmText: t("删除"),
      run: async () => {
        await commands.graphDelete(id);
        wf.selectedGraphId = null;
        wf.editing = null;
        await load();
      },
    };
  }
  function requestRun(g: any) {
    const graph = g ?? wf.editing;
    if (!graph) return;
    if ((graph.inputs ?? []).length) {
      pendingRunGraph = graph;
      runInputVals = {};
      for (const i of graph.inputs) runInputVals[i.key] = i.defaultValue ?? "";
      runInputsOpen = true;
    } else {
      void doRun(graph, {});
    }
  }
  async function doRun(graph: any, inputs: Record<string, string>) {
    runInputsOpen = false;
    if (!graph.isBuiltin) { await commands.graphUpsert({ ...graph, isBuiltin: false }); wf.dirty = false; }
    // 先在本地确定 runId 并挂载独立只读快照，避免事件早于赋值而丢失；不影响编辑
    const runId = crypto.randomUUID();
    wf.active[runId] = { graph: JSON.parse(JSON.stringify(graph)), inputs: { ...inputs }, nodeStatus: {}, nodeOutput: {}, status: "running", name: graph.name };
    showNotice(t("已提交运行"));
    try {
      await commands.graphRun(graph.id, runId, inputs);
    } catch (e) {
      showNotice(String(e));
    }
    await load();
  }
  function stopRun(runId: string) {
    stopRunId = runId;
    stopConfirm = true;
  }
  async function doStop() {
    stopConfirm = false;
    if (stopRunId) await commands.graphCancel(stopRunId);
    stopRunId = null;
  }
  function openRun(id: string) {
    if (wf.dirty) { guardDirty(() => openRun(id)); return; }
    wf.selectedRunId = id;
    wf.selectedGraphId = null;
    wf.editing = null;
    wf.view = "run";
  }
  function openLive(runId: string) { wf.liveRunId = runId; wf.view = "live"; }
  function closeLive() {
    if (wf.liveRunId && !isLiveActive()) delete wf.active[wf.liveRunId];
    wf.liveRunId = null;
    wf.view = wf.editing ? "graph" : wf.selectedRunId ? "run" : "graph";
  }
  function openHistory() {
    const id = wf.editing?.id ?? wf.selectedGraphId;
    if (!id) return;
    void openWorkflowHistory(id);
  }
  async function importGraph() {
    const f = await openDialog({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
    if (typeof f === "string") {
      const g = await commands.graphImport(f);
      g.isBuiltin = false;
      await commands.graphUpsert(g);
      await load();
      selectGraph(g, true);
    }
  }
  async function exportGraph() {
    const g = wf.editing ?? graphs.find((x) => x.id === wf.selectedGraphId);
    if (!g) return;
    const target = await saveDialog({ defaultPath: `${g.name || "workflow"}.json` });
    if (typeof target === "string") await commands.graphExport(target, g);
  }
  function deleteRun(id: string) {
    pendingConfirm = {
      title: t("删除该运行记录？"),
      message: t("此操作无法撤销。"),
      confirmText: t("删除"),
      run: async () => {
        await commands.graphHistoryDelete(id);
        wf.runs = await commands.graphHistory();
        if (wf.selectedRunId === id) wf.selectedRunId = null;
      },
    };
  }
  function clearRuns() {
    pendingConfirm = {
      title: t("清空全部运行历史？"),
      message: t("将删除全部运行记录，此操作无法撤销。"),
      confirmText: t("全部清空"),
      run: async () => {
        await commands.graphHistoryClear();
        wf.runs = await commands.graphHistory();
        wf.selectedRunId = null;
      },
    };
  }
  async function copyText(text: string) {
    if (!text) return;
    try {
      await writeText(text);
      showNotice(t("已复制"));
    } catch {
      try {
        await navigator.clipboard.writeText(text);
        showNotice(t("已复制"));
      } catch {
        showNotice(t("复制失败"));
      }
    }
  }

  function kindLabel(k: string | null): string {
    if (!k) return "";
    return t(k === "start" ? "开始" : k === "llm" ? "模型" : k === "agent" ? "智能体" : k === "tool" ? "工具" : k === "knowledge" ? "知识库" : k === "transform" ? "转换" : k === "aggregator" ? "聚合" : k === "ifElse" ? "条件" : k === "approval" ? "人工确认" : "结束");
  }
  function statusLabel(s: string): string { return s === "done" ? t("完成") : s === "cancelled" ? t("已终止") : s === "error" ? t("失败") : s === "running" ? t("运行中") : s; }
  function exportRun() {
    const r = selectedRun;
    if (!r) return;
    saveTextAs(String(r.finalOutput ?? ""));
  }
  function saveTextAs(text: string) {
    if (!text) return;
    void saveDialog({ defaultPath: `workflow-output.${exportFormat}` }).then(async (p) => {
      if (typeof p === "string") await commands.writeDocumentFile(p, text);
    });
  }
</script>

<aside class="flex w-[248px] flex-none flex-col border-r border-border bg-muted">
  <div class="flex flex-col gap-1.5 px-2.5 pt-2 pb-1.5">
    <div class="flex items-center gap-1">
      <Button size="sm" variant="primary" onclick={newGraph}><Icon name="plus" size={13} /> {t("新建")}</Button>
      <span class="flex-1"></span>
      <IconButton name="square.and.arrow.down" size={15} title={t("导入")} onclick={importGraph} />
      <IconButton name="square.and.arrow.up" size={15} title={t("导出")} onclick={exportGraph} />
    </div>
    <div class="flex items-center gap-1.5 rounded-lg bg-foreground/[0.05] px-2 py-1.5 text-muted-foreground focus-within:ring-2 focus-within:ring-ring/30">
      <Icon name="magnifyingglass" size={13} />
      <input placeholder={t("搜索工作流")} bind:value={search} class="flex-1 border-none bg-transparent text-[12px] text-foreground outline-none placeholder:text-muted-foreground" />
    </div>
  </div>
  <div class="flex-1 overflow-y-auto pb-2">
    {#each [{ key: "builtin", label: t("内置模板"), items: builtinWf }, { key: "mine", label: t("我的工作流"), items: mineWf }] as sec (sec.key)}
      <div class="sticky top-0 z-10 flex items-center gap-1 bg-muted px-2.5 py-1 text-[11px] font-semibold text-muted-foreground">
        <button class="flex flex-1 items-center gap-1 text-left" onclick={() => (collapsed[sec.key] = !collapsed[sec.key])}>
          <span class={cn("inline-flex transition-transform", collapsed[sec.key] && "-rotate-90")}><Icon name="chevron.down" size={11} /></span>
          <span>{sec.label}</span><span class="text-muted-foreground/70">· {sec.items.length}</span>
        </button>
      </div>
      {#if !collapsed[sec.key]}
        {#each sec.items as g (g.id)}
          <div role="button" tabindex="0"
            class={cn("mx-1.5 flex h-[30px] cursor-default items-center gap-1.5 rounded-md px-2 hover:bg-accent", g.id === wf.selectedGraphId && "bg-primary/12")}
            onclick={() => selectGraph(g)} onkeydown={(e: KeyboardEvent) => e.key === "Enter" && selectGraph(g)}>
            <Icon name="point.3" size={13} />
            <span class="flex-1 truncate text-[12px]">{g.name}</span>
            <button class="rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-primary" title={t("运行")} onclick={(e) => { e.stopPropagation(); requestRun(g); }}><Icon name="play" size={12} /></button>
          </div>
        {/each}
        {#if sec.items.length === 0}<div class="px-3.5 text-[11px] text-muted-foreground">{t("无")}</div>{/if}
      {/if}
    {/each}
    <div class="sticky top-0 z-10 flex items-center gap-1 bg-muted px-2.5 py-1 text-[11px] font-semibold text-muted-foreground">
      <button class="flex flex-1 items-center gap-1 text-left" onclick={() => (collapsed.history = !collapsed.history)}>
        <span class={cn("inline-flex transition-transform", collapsed.history && "-rotate-90")}><Icon name="chevron.down" size={11} /></span>
        <span>{t("运行历史")}</span><span class="text-muted-foreground/70">· {wf.runs.length}</span>
      </button>
      {#if wf.runs.length}<button class="rounded p-0.5 hover:bg-accent hover:text-destructive" title={t("清空")} onclick={clearRuns}><Icon name="trash" size={12} /></button>{/if}
    </div>
    {#if !collapsed.history}
      {#each runningList() as x (x.id)}
        <div role="button" tabindex="0"
          class={cn("mx-1.5 flex h-[28px] cursor-default items-center gap-1.5 rounded-md bg-primary/10 px-2 text-[11px] hover:bg-primary/20", wf.view === "live" && wf.liveRunId === x.id && "ring-1 ring-primary/40")}
          onclick={() => openLive(x.id)} onkeydown={(e: KeyboardEvent) => e.key === "Enter" && openLive(x.id)}>
          <span class="size-3 flex-none animate-spin rounded-full border-2 border-border border-t-primary"></span>
          <span class="flex-1 truncate">{x.run.name || t("运行中")}</span>
          <span class="flex-none text-muted-foreground/70">{x.run.status === "queued" ? t("排队中") : t("运行中")}</span>
          <button class="rounded p-0.5 text-destructive hover:bg-destructive/15" title={t("停止")} onclick={(e) => { e.stopPropagation(); stopRun(x.id); }}><Icon name="stop" size={12} /></button>
        </div>
      {/each}
      {#each wf.runs.slice(0, 20) as r (r.id)}
        <div role="button" tabindex="0"
          class={cn("group mx-1.5 flex h-[26px] cursor-default items-center gap-1.5 rounded-md px-2 text-[11px] text-muted-foreground hover:bg-accent", r.id === wf.selectedRunId && "bg-primary/12")}
          onclick={() => openRun(r.id)} onkeydown={(e: KeyboardEvent) => e.key === "Enter" && openRun(r.id)}>
          <span class={cn("size-2 flex-none rounded-full", r.status === "done" ? "bg-emerald-500" : r.status === "cancelled" ? "bg-muted-foreground" : "bg-destructive")}></span>
          <span class="flex-1 truncate">{r.name}</span>
          <button class="rounded p-0.5 opacity-0 hover:bg-accent hover:text-destructive group-hover:opacity-100" title={t("删除")} onclick={(e) => { e.stopPropagation(); deleteRun(r.id); }}><Icon name="trash" size={11} /></button>
        </div>
      {/each}
      {#if wf.runs.length === 0}<div class="px-3.5 text-[11px] text-muted-foreground">{t("无")}</div>{/if}
    {/if}
  </div>
</aside>

<main class="relative flex min-w-0 flex-1 flex-col bg-background">
  {#if wf.view === "live" && liveEntry}
    <div class="flex items-center gap-2 border-b border-border px-3 py-1.5">
      <span class="text-[13px] font-semibold">{liveEntry.name}</span>
      <span class={cn("flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px]", liveRunning ? "bg-primary/15 text-primary" : liveEntry.status === "done" ? "bg-emerald-500/15 text-emerald-600" : liveEntry.status === "cancelled" ? "bg-muted text-muted-foreground" : "bg-destructive/15 text-destructive")}>
        {#if liveRunning}<span class="size-2.5 animate-spin rounded-full border-2 border-primary/30 border-t-primary"></span>{/if}
        {liveEntry.status === "queued" ? t("排队中") : statusLabel(liveEntry.status)}
      </span>
      <span class="flex-1"></span>
      <Button size="sm" onclick={() => copyText(liveList.map((s: any) => s.output).filter(Boolean).join("\n\n"))}>{t("复制")}</Button>
      <select class="h-7 rounded-md border border-input bg-background px-2 text-[12px]" bind:value={exportFormat}>
        {#each ["txt", "md", "pdf", "docx", "xlsx", "csv", "pptx"] as f (f)}<option value={f}>{f}</option>{/each}
      </select>
      <Button size="sm" onclick={() => saveTextAs(liveList.map((s: any) => s.output).filter(Boolean).join("\n\n"))}>{t("另存为")}</Button>
      {#if liveRunning}<Button size="sm" variant="destructive" onclick={() => stopRun(wf.liveRunId!)}>{t("停止")}</Button>{/if}
      <Button size="sm" onclick={closeLive}>{t("关闭")}</Button>
    </div>
    <div class="flex min-h-0 flex-1">
      <div class="min-w-0 flex-1 border-r border-border">
        <WorkflowRunCanvas graph={liveEntry.graph} steps={liveList} ended={!liveRunning} />
      </div>
      <div class="w-[360px] flex-none overflow-y-auto px-4 py-4">
        {#if (liveEntry.graph.inputs ?? []).length}
          <div class="mb-3 whitespace-pre-wrap text-[12px] text-muted-foreground">
            {#each liveEntry.graph.inputs as inp (inp.id)}{(inp.label || inp.key)}：{liveEntry.inputs[inp.key] ?? ""}
{"\n"}{/each}
          </div>
        {/if}
        <div class="flex flex-col gap-1.5">
          {#each liveList as s, i (s.id)}
            <div class="flex items-center gap-2 text-[13px]" style="margin-left:{(s.depth ?? 0) * 14}px">
              <Icon name={s.status === "done" ? "checkmark" : s.status === "failed" ? "exclamationmark.triangle" : s.status === "running" ? "hourglass" : "circle"} size={13} />
              {#if s.kind}<span class="rounded bg-foreground/[0.06] px-1.5 py-0.5 text-[11px] text-muted-foreground">{kindLabel(s.kind)}</span>{/if}
              <span class="flex-1">{s.title || `${i + 1}`}</span>
              <span class="text-[11px] text-muted-foreground">{statusLabel(s.status)}</span>
            </div>
            {#if s.output}<pre class="max-h-[220px] overflow-auto whitespace-pre-wrap rounded-md bg-muted p-2 text-[12px]">{String(s.output).length > 6000 ? "…\n" + String(s.output).slice(-6000) : s.output}</pre>{/if}
          {/each}
        </div>
      </div>
    </div>
  {:else if wf.editing}
    <div class="flex items-center gap-2 border-b border-border px-3 py-1.5">
      {#if wf.editing.isBuiltin}<span class="rounded-full bg-foreground/[0.06] px-1.5 py-0.5 text-[11px] text-muted-foreground">{t("内置")}</span>{/if}
      {#if wf.dirty}<span class="text-[11px] text-amber-600">●</span>{/if}
      <span class="flex-1"></span>
      {#if wf.editing.isBuiltin}
        <Button size="sm" onclick={duplicateCurrent}>{t("复制为自定义")}</Button>
      {:else}
        <Button size="sm" variant="destructive" onclick={deleteCurrent}>{t("删除")}</Button>
      {/if}
    </div>
    {#key wf.editing.id}
      <WorkflowGraphEditor graph={wf.editing} statuses={{}} canSave={!wf.editing.isBuiltin} onSave={onEditorSave} onRun={(g: any) => requestRun(g)} onDirty={() => (wf.dirty = true)} onHistory={openHistory} />
    {/key}
  {:else if selectedRun}
    <div class="flex items-center gap-2 border-b border-border px-5 py-3">
      <span class="text-[14px] font-semibold">{selectedRun.name}</span>
      <span class={cn("rounded-full px-2 py-0.5 text-[11px]", selectedRun.status === "done" ? "bg-emerald-500/15 text-emerald-600" : selectedRun.status === "cancelled" ? "bg-muted text-muted-foreground" : "bg-destructive/15 text-destructive")}>{statusLabel(selectedRun.status)}</span>
      <span class="text-[11px] text-muted-foreground">{new Date(selectedRun.startedAt).toLocaleString()}</span>
    </div>
    <div class="flex min-h-0 flex-1">
      <div class="min-w-0 flex-1 border-r border-border">
        {#if selectedRun.graph}
          <WorkflowRunCanvas graph={selectedRun.graph} steps={selectedRun.steps ?? []} />
        {:else}
          <div class="flex h-full items-center justify-center text-[12px] text-muted-foreground">{t("该记录无图快照")}</div>
        {/if}
      </div>
      <div class="w-[360px] flex-none overflow-y-auto px-4 py-4">
        {#if selectedRun.inputSummary}<div class="mb-3 whitespace-pre-wrap text-[12px] text-muted-foreground">{selectedRun.inputSummary}</div>{/if}
        <div class="flex flex-col gap-1.5">
          {#each selectedRun.steps as s, i (i)}
            <div class="flex items-center gap-2 text-[13px]" style="margin-left:{(s.depth ?? 0) * 14}px">
              <Icon name={s.status === "done" ? "checkmark" : s.status === "failed" ? "exclamationmark.triangle" : "circle"} size={13} />
              {#if s.kind}<span class="rounded bg-foreground/[0.06] px-1.5 py-0.5 text-[11px] text-muted-foreground">{kindLabel(s.kind)}</span>{/if}
              <span class="flex-1">{s.title || `${i + 1}`}</span>
              <span class="text-[11px] text-muted-foreground">{statusLabel(s.status)}</span>
            </div>
            {#if s.output}<pre class="max-h-[220px] overflow-auto whitespace-pre-wrap rounded-md bg-muted p-2 text-[12px]">{s.output.length > 6000 ? "…\n" + s.output.slice(-6000) : s.output}</pre>{/if}
          {/each}
        </div>
        {#if selectedRun.finalOutput}
          <div class="mt-4 flex flex-col gap-1.5"><div class="text-[11px] font-semibold uppercase text-muted-foreground">{t("最终输出")}</div>
            <pre class="max-h-[320px] overflow-auto whitespace-pre-wrap rounded-md bg-muted p-2.5 text-[12px]">{String(selectedRun.finalOutput).slice(-20000)}</pre></div>
        {/if}
        {#if selectedRun.artifacts?.length}
          <div class="mt-4 flex flex-col gap-1.5"><div class="text-[11px] font-semibold uppercase text-muted-foreground">{t("产物")} · {selectedRun.artifacts.length}</div>
            {#each selectedRun.artifacts as a (a.id)}
              <div class="flex items-center gap-2 rounded-md border border-border px-2.5 py-1.5 text-[12px]"><Icon name="doc.text" size={13} /><span class="flex-1 truncate">{a.name}</span>
                <button class="rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground" title={t("打开")} onclick={() => openPath(a.path)}><Icon name="arrow.up" size={12} /></button>
                <button class="rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground" title={t("在访达中显示")} onclick={() => revealItemInDir(a.path)}><Icon name="folder" size={12} /></button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </div>
    <div class="flex items-center justify-end gap-2 border-t border-border px-5 py-3">
      <Button onclick={() => copyText(String(selectedRun.finalOutput ?? ""))} disabled={!selectedRun.finalOutput}>{t("复制")}</Button>
      <select class="h-8 rounded-md border border-input bg-background px-2 text-[12px]" bind:value={exportFormat}>
        {#each ["txt", "md", "pdf", "docx", "xlsx", "csv", "pptx"] as f (f)}<option value={f}>{f}</option>{/each}
      </select>
      <Button onclick={exportRun} disabled={!selectedRun.finalOutput}>{t("另存为")}</Button>
      <Button onclick={() => (wf.selectedRunId = null)}>{t("关闭")}</Button>
    </div>
  {:else}
    <div class="flex flex-1 items-center justify-center gap-2 text-[13px] text-muted-foreground">
      <Icon name="point.3" size={22} /><span>{t("从左侧选择工作流")}</span>
    </div>
  {/if}
</main>

<Sheet open={runInputsOpen} title={t("运行工作流")} width={480} onClose={() => (runInputsOpen = false)}>
  {#if pendingRunGraph}
    {#each pendingRunGraph.inputs as inp (inp.id)}
      <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{inp.label || inp.key}{#if inp.required}<span class="text-destructive"> *</span>{/if}</span>
        {#if inp.kind === "longText"}<textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px]" rows="3" bind:value={runInputVals[inp.key]}></textarea>
        {:else}<input class="h-8 rounded-md border border-input bg-background px-2 text-[13px]" bind:value={runInputVals[inp.key]} />{/if}
      </label>
    {/each}
  {/if}
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (runInputsOpen = false)}>{t("取消")}</Button>
    <Button variant="primary" onclick={() => pendingRunGraph && doRun(pendingRunGraph, { ...runInputVals })}>{t("运行")}</Button>
  </div>
</Sheet>

{#if notice}
  <div class="fixed right-4 top-4 z-[300] flex items-center gap-2 rounded-lg border border-border bg-popover py-2 pl-3 pr-3 text-[12px] shadow-lg">
    <Icon name="point.3" size={13} /><span>{notice}</span>
  </div>
{/if}

<ConfirmDialog open={stopConfirm} title={t("终止这次运行？")}
  message={t("已产生的步骤会保留，未完成的步骤将停止。")}
  confirmText={t("终止")} cancelText={t("取消")} destructive
  onConfirm={doStop} onCancel={() => (stopConfirm = false)} />

<ConfirmDialog open={discardOpen} title={t("有未保存的修改，放弃吗？")}
  message={t("未保存的修改将丢失。")}
  confirmText={t("放弃")} cancelText={t("取消")} destructive
  onConfirm={confirmDiscard} onCancel={cancelDiscard} />

<ConfirmDialog open={pendingConfirm !== null} title={pendingConfirm?.title ?? ""}
  message={pendingConfirm?.message ?? ""} confirmText={pendingConfirm?.confirmText ?? t("删除")} cancelText={t("取消")} destructive
  onConfirm={confirmPending} onCancel={() => (pendingConfirm = null)} />
