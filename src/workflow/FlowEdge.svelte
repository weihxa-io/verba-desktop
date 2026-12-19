<script lang="ts">
  import { BaseEdge, EdgeLabel, getSmoothStepPath, useSvelteFlow } from "@xyflow/svelte";

  let { id, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition, markerEnd, label, selected }: any = $props();
  const flow = useSvelteFlow();

  const geo = $derived(getSmoothStepPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition }));
</script>

<BaseEdge path={geo[0]} {markerEnd} style={selected ? "stroke:var(--primary);stroke-width:2" : "stroke:var(--xy-edge-stroke, #9aa3b2);stroke-width:1.5"} />
<EdgeLabel x={geo[1]} y={geo[2]}>
  <div class="nodrag nopan flex items-center gap-1 rounded-full border border-border bg-card px-1.5 py-0.5 text-[10px] shadow-sm">
    {#if label}<span class="text-muted-foreground">{label}</span>{/if}
    <button class="flex size-4 items-center justify-center rounded-full text-muted-foreground hover:bg-destructive/15 hover:text-destructive" title="删除连线"
      onclick={(e) => { e.stopPropagation(); void flow.deleteElements({ edges: [{ id }] }); }}>×</button>
  </div>
</EdgeLabel>
