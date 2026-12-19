<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { SvelteFlowProvider } from "@xyflow/svelte";
  import { commands } from "../ipc";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { t } from "../lib/i18n.svelte";
  import { cn } from "$lib/utils";
  import { openWorkflowHelp } from "../lib/windows";
  import Icon from "../ui/Icon.svelte";
  import Button from "../ui/Button.svelte";
  import Sheet from "../ui/Sheet.svelte";
  import FlowNode from "../workflow/FlowNode.svelte";
  import FlowEdge from "../workflow/FlowEdge.svelte";
  import EditorCanvasInner from "./EditorCanvasInner.svelte";
  import { NODE_TYPES, nodeLabel, nodeColor, type NodeType } from "../workflow/nodes";

  let { graph, statuses = {}, onSave, onRun, onDirty, onHistory, canSave = true }: any = $props();

  const nodeTypes = { flow: FlowNode };
  const edgeTypes = { del: FlowEdge };
  const inputCls = "h-8 w-full rounded-md border border-input bg-background px-2 text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35";
  const taCls = "resize-y rounded-md border border-input bg-background p-2 text-[12px] text-foreground outline-none";

  let flowNodes: any[] = $state.raw([]);
  let flowEdges: any[] = $state.raw([]);
  let containers: Record<string, { nodes: any[]; edges: any[] }> = $state({});
  let currentKey = $state("");
  let nodeMeta: Record<string, any> = $state({});
  let selectedId: string | null = $state(null);
  let agents: any[] = $state([]);
  let chatModels: any[] = $state([]);
  let tools: any[] = $state([]);
  let toolSchemas: any[] = $state([]);
  let skills: any[] = $state([]);
  let lastField: any = null;
  let bump = $state(0);
  let lastClickId = "";
  let lastClickT = 0;
  function onNodeClick(e: any) {
    const id = e.node?.id;
    if (!id) return;
    const now = Date.now();
    const isDouble = id === lastClickId && now - lastClickT < 350;
    selectedId = id;
    if (isDouble && nodeMeta[id]?.iterates && containers[id]) switchTo(id);
    lastClickId = id;
    lastClickT = now;
  }
  let settingsOpen = $state(false);
  let rawJSON = $state(true);
  let focusReq: { id: string; n: number } | null = $state(null);
  let ready = false;

  function fnEdge(e: any) {
    return { id: e.id, source: e.source, target: e.target, sourceHandle: e.sourceHandle ?? undefined, targetHandle: e.targetHandle ?? undefined, branch: e.branch, type: "del", label: e.branch === "true" ? t("是") : e.branch === "false" ? t("否") : "" };
  }
  function fnNode(n: any) {
    nodeMeta[n.id] = { title: n.title, outputVar: n.outputVar, config: { ...n.config }, iterates: n.iterates, toolIDs: n.toolIDs, skillIDs: n.skillIDs, nodeType: n.type };
    return { id: n.id, type: "flow", position: n.position ?? { x: 0, y: 0 }, data: nodeData(n.id) };
  }
  function init() {
    nodeMeta = {};
    const c: Record<string, { nodes: any[]; edges: any[] }> = {};
    c[""] = { nodes: (graph.nodes ?? []).map(fnNode), edges: (graph.edges ?? []).map(fnEdge) };
    for (const [k, sub] of Object.entries(graph.subgraphs ?? {})) c[k] = { nodes: (sub as any).nodes.map(fnNode), edges: (sub as any).edges.map(fnEdge) };
    for (const n of graph.nodes ?? []) if (n.iterates && !c[n.id]) c[n.id] = { nodes: [], edges: [] };
    containers = c;
    currentKey = "";
    flowNodes = c[""].nodes;
    flowEdges = c[""].edges;
    syncData();
    ready = true;
  }
  function switchTo(key: string) {
    containers[currentKey] = { nodes: flowNodes, edges: flowEdges };
    if (!containers[key]) containers[key] = { nodes: [], edges: [] };
    currentKey = key;
    flowNodes = containers[key].nodes;
    flowEdges = containers[key].edges;
    selectedId = null;
    syncData();
  }
  function syncData() {
    flowNodes = flowNodes.map((fn) => ({ ...fn, data: nodeData(fn.id) }));
  }
  function nodeData(id: string) {
    const m = nodeMeta[id] ?? {};
    const st = statuses[id] ?? "pending";
    const v = validate(id);
    return { nodeType: m.nodeType, title: m.title, outputVar: m.outputVar, iterates: m.iterates, status: st, badge: v ? v.color : null, badgeTitle: v ? v.text : "" };
  }
  $effect(() => { void statuses; void bump; untrack(() => syncData()); });
  $effect(() => { void bump; if (ready) onDirty?.(); });

  onMount(async () => {
    agents = await commands.agentList();
    chatModels = (await commands.modelList()).filter((m: any) => m.kind === "chat");
    tools = await commands.toolList();
    toolSchemas = await commands.toolSchemas();
    skills = (await commands.skillState()).skills;
    init();
  });

  function validate(id: string): { level: "error" | "warn"; color: string; text: string } | null {
    const m = nodeMeta[id];
    if (!m) return null;
    const ERR = "#ef4444";
    const WARN = "#f97316";
    const modelOK = !!(m.config.modelConfigID || graph.modelConfigID || chatModels.length);
    switch (m.nodeType) {
      case "llm":
        if (!(m.config.prompt || "").trim() && !m.iterates) return { level: "warn", color: WARN, text: t("提示词为空") };
        if (!modelOK) return { level: "error", color: ERR, text: t("未配置模型") };
        break;
      case "agent":
        if (!(m.config.prompt || "").trim() && !m.iterates && !m.config.agentID) return { level: "warn", color: WARN, text: t("提示词为空且未绑定智能体") };
        if (!modelOK) return { level: "error", color: ERR, text: t("未配置模型") };
        break;
      case "tool":
        if (!m.config.toolName) return { level: "error", color: ERR, text: t("未选择工具") };
        if (!jsonValid(m.config.toolArguments)) return { level: "error", color: ERR, text: t("参数不是合法 JSON") };
        break;
      case "transform":
        if (!(m.config.template || "").trim() && !(m.config.prompt || "").trim()) return { level: "warn", color: WARN, text: t("模板为空") };
        break;
      case "aggregator":
        if (!flowEdges.some((e: any) => e.target === id)) return { level: "warn", color: WARN, text: t("没有上游连接") };
        break;
      case "ifElse": {
        if (!(m.config.condition || "").trim()) return { level: "error", color: ERR, text: t("条件为空") };
        const outs = flowEdges.filter((e: any) => e.source === id);
        if (!outs.some((e: any) => e.branch === "true") || !outs.some((e: any) => e.branch === "false")) return { level: "warn", color: WARN, text: t("建议连好「是 / 否」两个出口") };
        break;
      }
      default:
        break;
    }
    return null;
  }
  function jsonValid(s: string): boolean {
    const v = (s || "").trim();
    if (!v) return true;
    try { JSON.parse(v); return true; } catch { return false; }
  }
  const selected = $derived(selectedId ? nodeMeta[selectedId] : null);
  const selectedBadge = $derived(selectedId ? validate(selectedId) : null);
  const selectedToolSchema = $derived.by(() => {
    const name = selected?.config?.toolName;
    if (!name) return null;
    const ts = toolSchemas.find((x: any) => x.name === name);
    if (!ts) return null;
    try { return JSON.parse(ts.parameters); } catch { return null; }
  });
  function toolParams(): { name: string; type: string; required: boolean; desc: string }[] {
    const props = selectedToolSchema?.properties ?? {};
    const req: string[] = selectedToolSchema?.required ?? [];
    return Object.entries(props).map(([k, v]: any) => ({ name: k, type: v?.type ?? "", required: req.includes(k), desc: v?.description ?? "" }));
  }
  const toolArgDict = $derived.by(() => {
    try {
      const o = JSON.parse(selected?.config?.toolArguments || "{}");
      return o && typeof o === "object" && !Array.isArray(o) ? (o as Record<string, any>) : {};
    } catch {
      return {} as Record<string, any>;
    }
  });
  function argStr(name: string): string {
    const v = toolArgDict[name];
    return v == null ? "" : typeof v === "string" ? v : String(v);
  }
  function setArg(name: string, val: any) {
    if (!selected) return;
    const d = { ...toolArgDict, [name]: val };
    selected.config.toolArguments = JSON.stringify(d, null, 2);
    bump++;
  }
  function genSkeleton() {
    if (!selected) return;
    const props = selectedToolSchema?.properties ?? {};
    const obj: any = {};
    for (const [k, v] of Object.entries(props)) {
      const ty = (v as any)?.type;
      obj[k] = ty === "number" || ty === "integer" ? 0 : ty === "boolean" ? false : ty === "array" ? [] : ty === "object" ? {} : "";
    }
    selected.config.toolArguments = JSON.stringify(obj, null, 2);
    bump++;
  }
  const iteratesNodes = $derived((graph.nodes ?? []).filter((n: any) => n.iterates));
  const followId = $derived((flowNodes.map((n) => n.id).filter((id) => statuses[id] === "running")).slice(-1)[0] ?? null);

  function addNode(type: NodeType, pos?: { x: number; y: number }) {
    const id = crypto.randomUUID();
    const maxY = flowNodes.reduce((m, n) => Math.max(m, n.position.y), 0);
    nodeMeta[id] = { title: "", outputVar: "", config: defaultConfig(), iterates: false, toolIDs: null, skillIDs: null, nodeType: type };
    nodeMeta = { ...nodeMeta };
    flowNodes = [...flowNodes, { id, type: "flow", position: pos ?? { x: 60, y: maxY + 130 }, data: nodeData(id) }];
    selectedId = id;
    focusReq = { id, n: (focusReq?.n ?? 0) + 1 };
    bump++;
  }
  function defaultConfig() {
    return { prompt: "", agentID: null, modelConfigID: null, toolName: "", toolArguments: "", template: "", message: "", itemsExpression: "", itemVar: "item", condition: "" };
  }
  function deleteSelected() {
    if (!selectedId) return;
    flowNodes = flowNodes.filter((n) => n.id !== selectedId);
    flowEdges = flowEdges.filter((e) => e.source !== selectedId && e.target !== selectedId);
    delete nodeMeta[selectedId];
    nodeMeta = { ...nodeMeta };
    selectedId = null;
    bump++;
  }
  function onConnect(c: any) {
    const branch = c.sourceHandle === "true" ? "true" : c.sourceHandle === "false" ? "false" : undefined;
    flowEdges = [...flowEdges, { id: `e_${crypto.randomUUID()}`, source: c.source, target: c.target, sourceHandle: c.sourceHandle ?? undefined, targetHandle: c.targetHandle ?? undefined, branch, type: "del", label: branch === "true" ? t("是") : branch === "false" ? t("否") : "" }];
    bump++;
  }
  function changesetToArray(c: any): any[] {
    if (!c) return [];
    if (typeof c.toArray === "function") return c.toArray();
    return Array.isArray(c) ? c : [c];
  }
  function onNodesChange(c: any) {
    let changed = false;
    for (const ch of changesetToArray(c)) {
      if (ch?.type === "position" && ch.position) {
        flowNodes = flowNodes.map((n) => (n.id === ch.id ? { ...n, position: ch.position } : n));
        changed = true;
      }
    }
    if (changed) bump++;
  }
  function onEdgesChange(c: any) {
    const removed = changesetToArray(c).filter((ch) => ch?.type === "remove").map((ch) => ch.id);
    if (removed.length) {
      flowEdges = flowEdges.filter((e) => !removed.includes(e.id));
      bump++;
    }
  }
  function autoLayout() {
    const indeg: Record<string, number> = {};
    const adj: Record<string, string[]> = {};
    for (const n of flowNodes) { indeg[n.id] = 0; adj[n.id] = []; }
    for (const e of flowEdges) { if (indeg[e.target] != null) indeg[e.target]++; adj[e.source]?.push(e.target); }
    const layer: Record<string, number> = {};
    let q = Object.keys(indeg).filter((k) => indeg[k] === 0);
    for (const k of q) layer[k] = 0;
    while (q.length) {
      const cur = q.shift()!;
      for (const nx of adj[cur] ?? []) {
        layer[nx] = Math.max(layer[nx] ?? 0, (layer[cur] ?? 0) + 1);
        if (--indeg[nx] === 0) q.push(nx);
      }
    }
    const byLayer: Record<number, number> = {};
    flowNodes = flowNodes.map((n) => {
      const l = layer[n.id] ?? 0;
      const idx = byLayer[l] ?? 0; byLayer[l] = idx + 1;
      return { ...n, position: { x: idx * 220 + 40, y: l * 130 + 40 } };
    });
    bump++;
  }
  function toGraphNode(n: any) {
    const m = nodeMeta[n.id];
    return { id: n.id, type: m.nodeType, title: m.title, position: n.position, outputVar: m.outputVar, config: m.config, toolIDs: m.toolIDs, skillIDs: m.skillIDs, iterates: m.iterates };
  }
  function toGraphEdge(e: any) {
    return { id: e.id, source: e.source, target: e.target, sourceHandle: e.sourceHandle ?? null, targetHandle: e.targetHandle ?? null, branch: e.branch ?? null };
  }
  function buildGraph() {
    containers[currentKey] = { nodes: flowNodes, edges: flowEdges };
    const top = containers[""] ?? { nodes: [], edges: [] };
    const subgraphs: any = {};
    for (const [k, c] of Object.entries(containers)) if (k !== "") subgraphs[k] = { nodes: c.nodes.map(toGraphNode), edges: c.edges.map(toGraphEdge) };
    return { ...graph, nodes: top.nodes.map(toGraphNode), edges: top.edges.map(toGraphEdge), subgraphs };
  }
  function invalidNodeCount(): number {
    let n = 0;
    for (const id of Object.keys(nodeMeta)) {
      const v = validate(id);
      if (v && v.level === "error") n++;
    }
    return n;
  }
  async function save() { const g = buildGraph(); await commands.graphUpsert(g); onSave?.(g, invalidNodeCount()); }
  function run() { onRun?.(buildGraph()); }
  function buildCondition(op: string) {
    if (!selected) return;
    const v = variables[0] ? `{{${variables[0]}}}` : "";
    const cur = (selected.config.condition || "").trim();
    selected.config.condition = cur ? `${cur} ${op.trim()} ` : `${v}${op}`;
    bump++;
  }
  function appendCond(s: string) {
    if (!selected) return;
    selected.config.condition = (selected.config.condition || "") + s;
    bump++;
  }
  function enterSubflow() {
    if (!selected || !selectedId) return;
    if (!selected.iterates) { selected.iterates = true; bump++; }
    if (!containers[selectedId]) containers[selectedId] = { nodes: [], edges: [] };
    switchTo(selectedId);
  }
  function moveNodeInto(nodeId: string, parentId: string) {
    if (!containers[parentId]) containers[parentId] = { nodes: [], edges: [] };
    const node = flowNodes.find((n) => n.id === nodeId);
    if (!node) return;
    flowNodes = flowNodes.filter((n) => n.id !== nodeId);
    containers[parentId].nodes = [...containers[parentId].nodes, { ...node, position: { x: 60, y: containers[parentId].nodes.length * 130 + 40 } }];
    bump++;
  }
  // 拖拽到迭代节点上 → 移入其子流程
  function onNodeDragStop(e: any) {
    if (currentKey !== "") return;
    const node = e?.node;
    if (!node) return;
    const target = flowNodes.find((n) => n.id !== node.id && nodeMeta[n.id]?.iterates && Math.abs(n.position.x - node.position.x) < 170 && Math.abs(n.position.y - node.position.y) < 52);
    if (target) moveNodeInto(node.id, target.id);
  }
  function moveOut() {
    if (!selectedId || currentKey === "") return;
    const node = flowNodes.find((n) => n.id === selectedId)!;
    flowNodes = flowNodes.filter((n) => n.id !== selectedId);
    containers[""].nodes = [...containers[""].nodes, { ...node, position: { x: 60, y: (containers[""].nodes.length) * 130 + 40 } }];
    bump++;
  }
  function insertVar(name: string) {
    const token = `{{${name}}}`;
    const el = lastField;
    if (el && el.selectionStart != null) {
      const start = el.selectionStart, end = el.selectionEnd;
      el.value = el.value.slice(0, start) + token + el.value.slice(end);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.selectionStart = el.selectionEnd = start + token.length;
      el.focus();
    }
  }
  const variables = $derived([
    ...(graph.inputs ?? []).map((i: any) => (i.key ? i.key : i.label)),
    ...Object.values(nodeMeta).map((m: any) => m.outputVar).filter(Boolean),
    "item", "index",
  ]);
  function addInput() {
    graph.inputs = [...(graph.inputs ?? []), { id: crypto.randomUUID(), key: "", label: "", kind: "text", required: true, defaultValue: "", options: [], description: "" }];
    bump++;
  }
  function delInput(i: number) { graph.inputs = graph.inputs.filter((_: any, idx: number) => idx !== i); bump++; }
  function ensureTrigger() {
    graph.trigger = graph.trigger ?? { mode: "off", intervalMinutes: 60, dailyHour: 9, dailyMinute: 0, watchPath: "", inputKey: "", inputValues: {}, stableWaitSeconds: 1 };
    if (!graph.trigger.inputValues) graph.trigger.inputValues = {};
  }
  function toggleIterates() {
    if (!selected || !selectedId) return;
    selected.iterates = !selected.iterates;
    if (selected.iterates && !containers[selectedId]) containers[selectedId] = { nodes: [], edges: [] };
    bump++;
  }
</script>

<div class="flex h-full min-h-0 flex-col">
  <div class="flex items-center gap-2 border-b border-border px-3 py-2">
    {#if currentKey !== ""}
      <button class="flex items-center gap-1 rounded-md px-2 py-1 text-[12px] text-primary hover:bg-accent" onclick={() => switchTo("")}><Icon name="arrow.up" size={12} /> {t("返回主流程")}</button>
      <span class="text-[12px] text-muted-foreground">{t("子流程")}：{nodeMeta[currentKey]?.title || ""}</span>
    {:else}
      <input class={cn(inputCls, "w-40 font-medium")} bind:value={graph.name} placeholder={t("名称")} oninput={() => bump++} />
    {/if}
    <input class={cn(inputCls, "min-w-0 flex-1")} bind:value={graph.description} placeholder={t("描述")} />
    <Button size="sm" onclick={autoLayout}><Icon name="chart.bar" size={13} /></Button>
    {#if canSave}<Button size="sm" onclick={() => (ensureTrigger(), (settingsOpen = true))}><Icon name="gear" size={13} /> {t("设置")}</Button>{/if}
    <Button size="sm" onclick={() => onHistory?.()}>{t("运行历史")}</Button>
    <Button size="sm" onclick={() => void openWorkflowHelp()}>{t("帮助")}</Button>
    <Button size="sm" variant="primary" onclick={run}><Icon name="play" size={12} /> {t("运行")}</Button>
    {#if canSave}<Button size="sm" onclick={save}>{t("保存")}</Button>{/if}
  </div>

  <div class="flex min-h-0 flex-1">
    <div class="flex w-[132px] flex-none flex-col gap-1 overflow-y-auto border-r border-border bg-muted p-2">
      {#each NODE_TYPES as tp (tp)}
        <button class="flex items-center gap-1.5 rounded-md border border-border bg-card px-2 py-1.5 text-left text-[12px] hover:bg-accent" onclick={() => addNode(tp)}>
          <span class="size-2.5 flex-none rounded-sm" style="background:{nodeColor(tp)}"></span>
          <span class="truncate">{nodeLabel(tp)}</span>
        </button>
      {/each}
    </div>

    <div class="relative min-w-0 flex-1">
      <SvelteFlowProvider>
        <EditorCanvasInner {flowNodes} {flowEdges} {nodeTypes} {edgeTypes} {followId} {focusReq}
          onconnect={onConnect} onnodeschange={onNodesChange} onedgeschange={onEdgesChange}
          onnodeclick={onNodeClick} onpaneclick={() => (selectedId = null)} onnodedragstop={onNodeDragStop} />
      </SvelteFlowProvider>
    </div>

    <div class="flex w-[300px] flex-none flex-col gap-2.5 overflow-y-auto border-l border-border bg-background p-3">
      {#if selected && selectedId}
        <div class="flex items-center gap-2">
          <span class="rounded px-1.5 py-0.5 text-[11px]" style="background:color-mix(in srgb, {nodeColor(selected.nodeType)} 16%, transparent); color:{nodeColor(selected.nodeType)}">{nodeLabel(selected.nodeType)}</span>
          <span class="flex-1"></span>
          <Button size="sm" variant="destructive" onclick={deleteSelected}>{t("删除")}</Button>
        </div>
        {#if selectedBadge}
          <div class="flex items-center gap-1.5 rounded-md px-2 py-1.5 text-[12px]" style="background:color-mix(in srgb, {selectedBadge.color} 12%, transparent); color:{selectedBadge.color}">
            <Icon name="exclamationmark.triangle" size={13} /> {selectedBadge.text}
          </div>
        {/if}
        <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("标题")}</span><input class={inputCls} bind:value={selected.title} oninput={() => bump++} /></label>
        <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("输出变量")}</span><input class={inputCls} bind:value={selected.outputVar} placeholder="draft" oninput={() => bump++} /></label>

        {#if selected.nodeType === "start"}
          <div class="flex items-center justify-between pt-1">
            <span class="text-xs text-muted-foreground">{t("输入参数")}</span>
            <Button size="sm" onclick={addInput}><Icon name="plus" size={12} /> {t("添加")}</Button>
          </div>
          {#each (graph.inputs ?? []) as inp, i (inp.id)}
            <div class="grid grid-cols-2 gap-2 rounded-md border border-border p-2">
              <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("键")}</span><input class={inputCls} bind:value={inp.key} oninput={() => bump++} /></label>
              <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("标签")}</span><input class={inputCls} bind:value={inp.label} oninput={() => bump++} /></label>
              <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("类型")}</span>
                <select class={inputCls} bind:value={inp.kind} onchange={() => bump++}>
                  <option value="text">{t("文本")}</option><option value="longText">{t("长文本")}</option>
                  <option value="filePath">{t("文件路径")}</option><option value="dirPath">{t("目录路径")}</option><option value="select">{t("单选")}</option>
                </select>
              </label>
              <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("默认值")}</span><input class={inputCls} bind:value={inp.defaultValue} oninput={() => bump++} /></label>
              <label class="flex items-center gap-2 text-[12px]"><input type="checkbox" bind:checked={inp.required} onchange={() => bump++} /> {t("必填")}</label>
              <div class="flex justify-end"><Button size="sm" variant="borderless" onclick={() => delInput(i)}>{t("移除")}</Button></div>
            </div>
          {/each}
        {/if}

        {#if selected.nodeType === "llm" || selected.nodeType === "agent"}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("绑定模型")}</span>
            <select class={inputCls} bind:value={selected.config.modelConfigID} onchange={() => bump++}>
              <option value={null}>{t("跟随工作流模型")}</option>
              {#each chatModels as m (m.id)}<option value={m.id}>{m.displayName}</option>{/each}
            </select>
          </label>
        {/if}
        {#if selected.nodeType === "agent"}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("智能体")}</span>
            <select class={inputCls} bind:value={selected.config.agentID} onchange={() => bump++}>
              <option value={null}>{t("默认")}</option>
              {#each agents as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
            </select>
          </label>
          <div class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between text-[12px]"><span>{t("限定工具")}</span><input type="checkbox" checked={!!selected.toolIDs} onchange={(e) => { selected.toolIDs = (e.currentTarget as HTMLInputElement).checked ? [] : null; bump++; }} /></div>
            {#if selected.toolIDs}
              <div class="grid max-h-[150px] grid-cols-2 gap-x-3 overflow-y-auto">
                {#each tools as x (x.name)}
                  <label class="flex items-center gap-1.5 text-[11px]"><input type="checkbox" checked={selected.toolIDs.includes(x.name)} onchange={() => { selected.toolIDs = selected.toolIDs.includes(x.name) ? selected.toolIDs.filter((v: string) => v !== x.name) : [...selected.toolIDs, x.name]; bump++; }} />{x.displayName}</label>
                {/each}
              </div>
            {/if}
            <div class="flex items-center justify-between text-[12px]"><span>{t("限定技能")}</span><input type="checkbox" checked={!!selected.skillIDs} onchange={(e) => { selected.skillIDs = (e.currentTarget as HTMLInputElement).checked ? [] : null; bump++; }} /></div>
            {#if selected.skillIDs}
              {#if skills.length === 0}
                <div class="text-[11px] text-muted-foreground">{t("暂无技能")}</div>
              {:else}
                <div class="grid max-h-[150px] grid-cols-2 gap-x-3 overflow-y-auto">
                  {#each skills as sk (sk.id)}
                    <label class="flex items-center gap-1.5 text-[11px]"><input type="checkbox" checked={selected.skillIDs.includes(sk.id)} onchange={() => { selected.skillIDs = selected.skillIDs.includes(sk.id) ? selected.skillIDs.filter((v: string) => v !== sk.id) : [...selected.skillIDs, sk.id]; bump++; }} />{sk.name}</label>
                  {/each}
                </div>
              {/if}
            {/if}
          </div>
        {/if}
        {#if selected.nodeType === "llm" || selected.nodeType === "agent" || selected.nodeType === "knowledge"}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("提示词")}</span>
            <textarea class={taCls} bind:value={selected.config.prompt} onfocus={(e) => (lastField = e.currentTarget)} oninput={() => bump++} rows="4"></textarea>
          </label>
        {/if}
        {#if selected.nodeType === "transform"}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("模板")}</span>
            <textarea class={taCls} bind:value={selected.config.template} onfocus={(e) => (lastField = e.currentTarget)} oninput={() => bump++} rows="3"></textarea>
          </label>
        {/if}
        {#if selected.nodeType === "tool"}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("工具")}</span>
            <select class={inputCls} bind:value={selected.config.toolName} onchange={() => bump++}>
              <option value="">{t("选择工具")}</option>
              {#each tools as x (x.name)}<option value={x.name}>{x.displayName}</option>{/each}
            </select>
          </label>
          {#if toolParams().length}
            <div class="flex flex-col gap-1">
              <span class="text-[11px] text-muted-foreground">{t("参数字段")}</span>
              {#each toolParams() as p (p.name)}
                <div class="flex items-start gap-1.5 text-[11px]">
                  <span class="w-24 flex-none truncate font-medium">{p.name}</span>
                  <span class="w-12 flex-none text-muted-foreground">{p.type}</span>
                  {#if p.required}<span class="text-destructive">*</span>{/if}
                  <span class="min-w-0 flex-1 truncate text-muted-foreground" title={p.desc}>{p.desc}</span>
                </div>
              {/each}
            </div>
          {/if}
          <div class="flex items-center gap-2">
            <label class="flex items-center gap-1.5 text-[12px]"><input type="checkbox" bind:checked={rawJSON} /> {t("直接编辑 JSON")}</label>
            <span class="flex-1"></span>
            <Button size="sm" onclick={genSkeleton}>{t("重置为示例 JSON")}</Button>
          </div>
          {#if rawJSON}
            <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("参数（JSON）")}</span>
              <textarea class={taCls} bind:value={selected.config.toolArguments} onfocus={(e) => (lastField = e.currentTarget)} oninput={() => bump++} rows="4"></textarea>
            </label>
          {:else if toolParams().length}
            {#each toolParams() as p (p.name)}
              <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{p.name}{#if p.required}<span class="text-destructive"> *</span>{/if}<span class="ml-1.5 font-normal text-muted-foreground/70">{p.type}</span></span>
                {#if p.type === "boolean"}
                  <input type="checkbox" checked={!!toolArgDict[p.name]} onchange={(e) => setArg(p.name, (e.currentTarget as HTMLInputElement).checked)} />
                {:else}
                  <div class="flex items-center gap-1">
                    <input class={inputCls} value={argStr(p.name)} onfocus={(e) => (lastField = e.currentTarget)} oninput={(e) => setArg(p.name, (e.currentTarget as HTMLInputElement).value)} />
                    <button class="flex-none rounded border border-border px-1.5 py-1 text-[11px] hover:bg-accent" title={t("插入变量")} onclick={() => setArg(p.name, argStr(p.name) + `{{input.${p.name}}}`)}>+</button>
                  </div>
                {/if}
              </label>
            {/each}
          {:else}
            <div class="text-[11px] text-muted-foreground">{t("该工具无参数字段，请切到「直接编辑 JSON」。")}</div>
          {/if}
        {/if}
        {#if selected.nodeType === "approval"}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("确认提示")}</span><input class={inputCls} bind:value={selected.config.message} oninput={() => bump++} /></label>
        {/if}
        {#if selected.nodeType === "ifElse"}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("条件表达式（支持 contains / == / != / 真值；可 and / or 或“且/或”组合）")}</span>
            <textarea class={taCls} bind:value={selected.config.condition} onfocus={(e) => (lastField = e.currentTarget)} oninput={() => bump++} rows="2"></textarea></label>
          <div class="flex flex-wrap gap-1">
            <button class="rounded border border-border px-1.5 py-0.5 text-[11px] hover:bg-accent" onclick={() => buildCondition(" contains ")}>{t("变量 contains 值")}</button>
            <button class="rounded border border-border px-1.5 py-0.5 text-[11px] hover:bg-accent" onclick={() => buildCondition(" == ")}>{t("= 相等")}</button>
            <button class="rounded border border-border px-1.5 py-0.5 text-[11px] hover:bg-accent" onclick={() => buildCondition(" != ")}>{t("≠ 不等")}</button>
          </div>
          <div class="flex gap-1">
            <button class="rounded border border-border px-1.5 py-0.5 text-[11px] hover:bg-accent" onclick={() => appendCond(" and ")}>＋{t("且")}</button>
            <button class="rounded border border-border px-1.5 py-0.5 text-[11px] hover:bg-accent" onclick={() => appendCond(" or ")}>＋{t("或")}</button>
          </div>
          <div class="text-[11px] text-muted-foreground">{t("从节点底部「是 / 否」两个出口分别连线。")}</div>
        {/if}

        <div class="flex items-center justify-between text-[12px]"><span>{t("逐项执行（迭代）")}</span><input type="checkbox" checked={selected.iterates} onchange={toggleIterates} /></div>
        {#if selected.iterates}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("列表表达式")}</span><input class={inputCls} bind:value={selected.config.itemsExpression} placeholder={"{{input.items}}"} onfocus={(e) => (lastField = e.currentTarget)} oninput={() => bump++} /></label>
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("项变量名")}</span><input class={inputCls} bind:value={selected.config.itemVar} oninput={() => bump++} /></label>
          <Button size="sm" onclick={enterSubflow}><Icon name="point.3" size={12} /> {t("编辑子流程")}</Button>
        {/if}

        {#if currentKey !== ""}
          <Button size="sm" onclick={moveOut}>{t("移出子流程")}</Button>
        {:else if iteratesNodes.length}
          <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("移入子流程")}</span>
            <select class={inputCls} onchange={(e) => selectedId && moveNodeInto(selectedId, (e.currentTarget as HTMLSelectElement).value)}>
              <option value="">{t("选择迭代节点")}</option>
              {#each iteratesNodes as n (n.id)}<option value={n.id}>{n.title || t("子流程")}</option>{/each}
            </select>
          </label>
        {/if}

        <div class="flex flex-col gap-1">
          <span class="text-[11px] text-muted-foreground">{t("可用变量")}</span>
          <div class="flex flex-wrap gap-1">
            {#each variables as v (v)}<button class="rounded border border-border px-1.5 py-0.5 text-[11px] hover:bg-accent" onclick={() => insertVar(v)}>{"{{" + v + "}}"}</button>{/each}
          </div>
        </div>
      {:else}
        <div class="flex h-full items-center justify-center px-4 text-center text-[12px] text-muted-foreground">{t("选择节点以编辑，或从左侧添加节点")}</div>
      {/if}
    </div>
  </div>
</div>

<Sheet open={settingsOpen} title={t("工作流设置")} width={560} onClose={() => (settingsOpen = false)}>
  <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("默认模型")}</span>
    <select class={inputCls} bind:value={graph.modelConfigID} onchange={() => bump++}>
      <option value={null}>{t("跟随会话模型")}</option>
      {#each chatModels as m (m.id)}<option value={m.id}>{m.displayName}</option>{/each}
    </select>
  </label>
  <div class="flex items-end gap-2">
    <label class="flex flex-1 flex-col gap-1 text-xs text-muted-foreground"><span>{t("工作区路径（可选）")}</span>
      <input class={inputCls} bind:value={graph.workspacePath} oninput={() => bump++} /></label>
    <Button size="sm" onclick={async () => { const d = await openDialog({ directory: true, multiple: false }); if (typeof d === "string") { graph.workspacePath = d; bump++; } }}>{t("选择")}</Button>
  </div>

  <div class="flex items-center justify-between pt-1">
    <span class="text-xs text-muted-foreground">{t("输入参数")}</span>
    <Button size="sm" onclick={addInput}><Icon name="plus" size={12} /> {t("添加")}</Button>
  </div>
  {#each (graph.inputs ?? []) as inp, i (inp.id)}
    <div class="grid grid-cols-2 gap-2 rounded-md border border-border p-2">
      <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("键")}</span><input class={inputCls} bind:value={inp.key} oninput={() => bump++} /></label>
      <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("标签")}</span><input class={inputCls} bind:value={inp.label} oninput={() => bump++} /></label>
      <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("类型")}</span>
        <select class={inputCls} bind:value={inp.kind} onchange={() => bump++}>
          <option value="text">{t("文本")}</option><option value="longText">{t("长文本")}</option>
          <option value="filePath">{t("文件路径")}</option><option value="dirPath">{t("目录路径")}</option><option value="select">{t("单选")}</option>
        </select>
      </label>
      <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("默认值")}</span><input class={inputCls} bind:value={inp.defaultValue} oninput={() => bump++} /></label>
      <label class="flex items-center gap-2 text-[12px]"><input type="checkbox" bind:checked={inp.required} onchange={() => bump++} /> {t("必填")}</label>
      <div class="flex justify-end"><Button size="sm" variant="borderless" onclick={() => delInput(i)}>{t("移除")}</Button></div>
    </div>
  {/each}

  <div class="flex flex-col gap-1 pt-1">
    <span class="text-xs text-muted-foreground">{t("触发器")}</span>
    <select class={inputCls} value={graph.trigger?.mode ?? "off"} onchange={(e) => { ensureTrigger(); graph.trigger.mode = (e.currentTarget as HTMLSelectElement).value; bump++; }}>
      <option value="off">{t("关闭")}</option><option value="interval">{t("每隔 N 分钟")}</option>
      <option value="daily">{t("每天定时")}</option><option value="watch">{t("目录变化时")}</option>
    </select>
  </div>
  {#if graph.trigger?.mode === "interval"}
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("间隔（分钟）")}</span><input class={inputCls} type="number" bind:value={graph.trigger.intervalMinutes} oninput={() => bump++} /></label>
  {:else if graph.trigger?.mode === "daily"}
    <div class="flex gap-2">
      <label class="flex flex-1 flex-col gap-1 text-xs text-muted-foreground"><span>{t("时")}</span><input class={inputCls} type="number" bind:value={graph.trigger.dailyHour} oninput={() => bump++} /></label>
      <label class="flex flex-1 flex-col gap-1 text-xs text-muted-foreground"><span>{t("分")}</span><input class={inputCls} type="number" bind:value={graph.trigger.dailyMinute} oninput={() => bump++} /></label>
    </div>
  {:else if graph.trigger?.mode === "watch"}
    <div class="flex items-end gap-2">
      <label class="flex flex-1 flex-col gap-1 text-xs text-muted-foreground"><span>{t("监控目录")}</span><input class={inputCls} bind:value={graph.trigger.watchPath} oninput={() => bump++} /></label>
      <Button size="sm" onclick={async () => { const d = await openDialog({ directory: true, multiple: false }); if (typeof d === "string") { ensureTrigger(); graph.trigger.watchPath = d; bump++; } }}>{t("选择")}</Button>
    </div>
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("写入路径的输入")}</span>
      <select class={inputCls} value={graph.trigger.inputKey ?? ""} onchange={(e) => { ensureTrigger(); graph.trigger.inputKey = (e.currentTarget as HTMLSelectElement).value; bump++; }}>
        <option value="">{t("不写入")}</option>
        {#each (graph.inputs ?? []).filter((i: any) => i.kind === "filePath" || i.kind === "dirPath") as inp (inp.id)}
          <option value={inp.key}>{inp.label || inp.key}</option>
        {/each}
      </select>
    </label>
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("稳定等待（秒）")}</span><input class={inputCls} type="number" bind:value={graph.trigger.stableWaitSeconds} oninput={() => bump++} /></label>
  {/if}
  {#if graph.trigger && graph.trigger.mode !== "off" && (graph.inputs ?? []).length}
    <div class="flex flex-col gap-1">
      <span class="text-[11px] text-muted-foreground">{t("触发时输入（预填）")}</span>
      {#each graph.inputs as inp (inp.id)}
        <label class="flex items-center gap-2 text-[12px]">
          <span class="w-28 flex-none truncate">{inp.label || inp.key}</span>
          <input class={inputCls} value={graph.trigger.inputValues?.[inp.key] ?? ""} oninput={(e) => { ensureTrigger(); graph.trigger.inputValues[inp.key] = (e.currentTarget as HTMLInputElement).value; bump++; }} />
        </label>
      {/each}
      {#if graph.trigger.mode === "watch"}<div class="text-[11px] text-muted-foreground">{t("目录变化时会用实际变动的文件路径覆盖「文件路径/目录路径」类型输入。")}</div>{/if}
    </div>
  {/if}

  <div slot="footer" class="flex items-center gap-2"><Button variant="primary" onclick={() => (settingsOpen = false)}>{t("完成")}</Button></div>
</Sheet>
