<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import { app, reloadAll } from "../lib/app.svelte";
  import { openWindow } from "../lib/windows";
  import { t } from "../lib/i18n.svelte";
  import { cn } from "$lib/utils";
  import Icon from "../ui/Icon.svelte";

  let agents: { id: string; name: string; symbol: string; modelConfigID?: string | null }[] = $state([]);
  let open = $state(false);

  const conv = $derived(app.conversations.find((c) => c.id === app.selectedId));
  const current = $derived(agents.find((a) => a.id === conv?.agentID));

  onMount(async () => {
    agents = await commands.agentList();
  });

  async function pick(id: string | null) {
    open = false;
    if (!app.selectedId) return;
    await commands.convSetAgent(app.selectedId, id);
    // 选中智能体时，若其绑定了模型则切换会话模型（对齐旧版）
    const agent = id ? agents.find((a) => a.id === id) : null;
    if (agent?.modelConfigID) await commands.convSetModel(app.selectedId, agent.modelConfigID);
    await reloadAll();
  }
</script>

<div class="relative">
  <button
    class="flex h-6 items-center gap-1 rounded-md px-2 text-[11px] text-muted-foreground hover:bg-accent"
    onclick={() => (open = !open)}
  >
    <Icon name={current?.symbol ?? "person.2"} size={12} />
    <span>{current?.name ?? t("普通对话")}</span>
  </button>
  {#if open}
    <div class="fixed inset-0 z-[55]" onclick={() => (open = false)}></div>
    <div class="absolute right-0 bottom-[30px] z-[60] flex min-w-[190px] flex-col rounded-lg border border-border bg-popover p-1 shadow-xl">
      <button class={cn("rounded px-2.5 py-1.5 text-left text-[12px] hover:bg-accent", !conv?.agentID && "bg-primary/12")} onclick={() => pick(null)}>{t("无（普通对话）")}</button>
      {#each agents as a (a.id)}
        <button class={cn("whitespace-nowrap rounded px-2.5 py-1.5 text-left text-[12px] hover:bg-accent", a.id === conv?.agentID && "bg-primary/12")} onclick={() => pick(a.id)}>{a.name}</button>
      {/each}
      <button class="rounded px-2.5 py-1.5 text-left text-[12px] text-primary hover:bg-accent" onclick={() => openWindow("manager", { tab: "agents" })}>{t("管理智能体…")}</button>
    </div>
  {/if}
</div>
