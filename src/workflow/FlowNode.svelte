<script lang="ts">
  import { Handle, Position } from "@xyflow/svelte";
  import Icon from "../ui/Icon.svelte";
  import { nodeIcon, nodeColor, nodeLabel, type NodeType } from "./nodes";
  import { cn } from "$lib/utils";

  let { data, selected }: any = $props();
  const type = $derived((data?.nodeType ?? "llm") as NodeType);
  const isStart = $derived(type === "start");
  const isEnd = $derived(type === "end");
  const isIf = $derived(type === "ifElse");
  const status = $derived(data?.status ?? "pending");
  const title = $derived(data?.title || data?.label || nodeLabel(type));
  const border = $derived(
    status === "running" ? "border-primary ring-2 ring-primary/30"
    : status === "done" ? "border-emerald-500/60"
    : status === "failed" ? "border-destructive"
    : status === "skipped" ? "border-border opacity-50"
    : "border-border",
  );
</script>

<div
  class={cn("relative min-w-[150px] max-w-[200px] rounded-lg border-2 bg-card px-2.5 py-2 text-[12px] text-card-foreground shadow-sm transition-shadow", border, selected && "shadow-md")}
>
  {#if !isStart}
    <Handle type="target" position={Position.Top} />
  {/if}
  <div class="flex items-center gap-1.5">
    <span class="flex size-5 flex-none items-center justify-center rounded" style="background:color-mix(in srgb, {nodeColor(type)} 18%, transparent); color:{nodeColor(type)}">
      <Icon name={nodeIcon(type)} size={12} />
    </span>
    <span class="min-w-0 flex-1 truncate font-medium">{title}</span>
    {#if data?.iterates}<span class="rounded bg-foreground/[0.08] px-1 text-[10px] text-muted-foreground" title="子流程">⊞</span>{/if}
    {#if data?.badge}<span class="size-2 rounded-full" style="background:{data.badge}" title={data.badgeTitle}></span>{/if}
  </div>
  {#if data?.outputVar}<div class="mt-0.5 truncate text-[10px] text-muted-foreground">{"{{" + data.outputVar + "}}"}</div>{/if}

  {#if !isEnd}
    {#if isIf}
      <Handle type="source" position={Position.Bottom} id="true" style="left:30%;" />
      <Handle type="source" position={Position.Bottom} id="false" style="left:70%;" />
      <span class="absolute bottom-[-14px] left-[30%] -translate-x-1/2 text-[9px] text-muted-foreground">是</span>
      <span class="absolute bottom-[-14px] left-[70%] -translate-x-1/2 text-[9px] text-muted-foreground">否</span>
    {:else}
      <Handle type="source" position={Position.Bottom} />
    {/if}
  {/if}
</div>
