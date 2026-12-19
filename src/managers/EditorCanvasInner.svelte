<script lang="ts">
  import { SvelteFlow, Background, Controls, MiniMap, useSvelteFlow } from "@xyflow/svelte";
  import { onMount } from "svelte";

  let { flowNodes, flowEdges, nodeTypes, edgeTypes, followId, focusReq, onconnect, onnodeclick, onpaneclick, onnodeschange, onedgeschange, onnodedragstop }: any = $props();
  const flow = useSvelteFlow();
  let ready = false;
  onMount(() => (ready = true));

  function centerOn(id: string) {
    const n = flow.getNodes([id])[0];
    if (!n) return;
    const w = (n as any).width ?? 170;
    const h = (n as any).height ?? 50;
    void flow.setCenter(n.position.x + w / 2, n.position.y + h / 2, { zoom: 1, duration: 400 });
  }

  // 运行时跟随当前节点居中
  $effect(() => {
    const id = followId;
    if (!ready || !id) return;
    if (localStorage.getItem("wf.follow") === "0") return;
    centerOn(id);
  });

  // 新增节点后居中到该节点
  $effect(() => {
    const r = focusReq;
    if (!ready || !r?.id) return;
    requestAnimationFrame(() => centerOn(r.id));
  });
</script>

<SvelteFlow nodes={flowNodes} edges={flowEdges} {nodeTypes} {edgeTypes}
  {onconnect} {onnodeclick} {onpaneclick} {onnodeschange} {onedgeschange} {onnodedragstop}
  fitView class="h-full w-full">
  <Background />
  <Controls />
  <MiniMap bgColor="var(--card)" maskColor="color-mix(in srgb, var(--foreground) 8%, transparent)" nodeColor="var(--primary)" />
</SvelteFlow>
