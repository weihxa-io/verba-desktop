<script lang="ts">
  import { SvelteFlowProvider } from "@xyflow/svelte";
  import FlowNode from "../workflow/FlowNode.svelte";
  import RunCanvasInner from "./RunCanvasInner.svelte";
  import { t } from "../lib/i18n.svelte";
  import Button from "../ui/Button.svelte";
  import Icon from "../ui/Icon.svelte";

  let { graph, steps = [], ended = false }: { graph: any; steps: any[]; ended?: boolean } = $props();

  const nodeTypes = { flow: FlowNode };
  let drillParent: string | null = $state(null);

  const statusById = $derived.by(() => {
    const m: Record<string, string> = {};
    for (const s of steps ?? []) if (s.id) m[s.id] = s.status;
    return m;
  });
  // 跟随目标：状态为 running 的节点
  const followId = $derived((steps ?? []).filter((s: any) => s.status === "running" && s.id).slice(-1)[0]?.id ?? null);

  const currentNodes = $derived.by(() => (drillParent ? graph?.subgraphs?.[drillParent]?.nodes ?? [] : graph?.nodes ?? []));
  const currentEdges = $derived.by(() => (drillParent ? graph?.subgraphs?.[drillParent]?.edges ?? [] : graph?.edges ?? []));

  const flowNodes = $derived(
    currentNodes.map((n: any) => ({
      id: n.id, type: "flow", position: n.position ?? { x: 0, y: 0 },
      data: { nodeType: n.type, title: n.title, outputVar: n.outputVar, iterates: n.iterates, status: statusById[n.id] ?? "pending" },
    })),
  );
  const flowEdges = $derived(
    currentEdges.map((e: any) => ({
      id: e.id, source: e.source, target: e.target, sourceHandle: e.sourceHandle ?? undefined,
      targetHandle: e.targetHandle ?? undefined, type: "smoothstep",
      label: e.branch === "true" ? t("是") : e.branch === "false" ? t("否") : "",
    })),
  );

  function enter(id: string) { drillParent = id; }
  function back() { drillParent = null; }
</script>

<div class="relative h-full w-full">
  {#if drillParent}
    <div class="absolute left-2 top-2 z-10">
      <Button size="sm" onclick={back}><Icon name="arrow.up" size={12} /> {t("返回主流程")}</Button>
    </div>
  {/if}
  <SvelteFlowProvider>
    <RunCanvasInner {flowNodes} {flowEdges} {nodeTypes} followId={drillParent ? null : followId} {ended}
      nodeclick={(e: any) => { const n = currentNodes.find((x: any) => x.id === e.node.id); if (n?.iterates && graph?.subgraphs?.[n.id]) enter(n.id); }} />
  </SvelteFlowProvider>
</div>
