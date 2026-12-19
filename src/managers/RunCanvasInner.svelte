<script lang="ts">
  import { SvelteFlow, Background, useSvelteFlow } from "@xyflow/svelte";

  let { flowNodes, flowEdges, nodeTypes, followId, nodeclick, ended }: any = $props();
  const flow = useSvelteFlow();

  // 跟随当前节点居中（设置开启时）；运行结束后不跟随
  $effect(() => {
    const id = followId;
    if (!id || ended) return;
    if (localStorage.getItem("wf.follow") === "0") return;
    const n = flow.getNodes([id])[0];
    if (!n) return;
    const w = (n as any).width ?? 170;
    const h = (n as any).height ?? 50;
    void flow.setCenter(n.position.x + w / 2, n.position.y + h / 2, { zoom: 1, duration: 400 });
  });

  // 结束后全揽定格
  $effect(() => {
    if (ended) void flow.fitView({ duration: 400 });
  });
</script>

<SvelteFlow nodes={flowNodes} edges={flowEdges} {nodeTypes} fitView
  nodesDraggable={false} nodesConnectable={false} elementsSelectable={false}
  onnodeclick={nodeclick}
  class="h-full w-full">
  <Background />
</SvelteFlow>
