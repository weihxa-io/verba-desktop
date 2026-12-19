<script lang="ts">
  import { commands } from "../ipc";
  import { app, reloadAll } from "../lib/app.svelte";
  import { t } from "../lib/i18n.svelte";
  import { cn } from "$lib/utils";
  import Icon from "../ui/Icon.svelte";

  let open = $state(false);

  const conv = $derived(app.conversations.find((c) => c.id === app.selectedId));
  const current = $derived(app.models.find((m) => m.id === conv?.modelConfigID));
  const providerName = $derived(app.providers.find((p) => p.id === current?.providerID)?.name ?? "");
  const available = $derived(app.models.filter((m) => m.kind === "chat"));
  const label = $derived(
    current ? `${current.displayName}${providerName ? " · " + providerName : ""}` : "⚠️ " + t("模型已失效"),
  );

  async function pick(id: string) {
    open = false;
    if (!app.selectedId) return;
    await commands.convSetModel(app.selectedId, id);
    await reloadAll();
  }
</script>

<div class="relative">
  <button
    class={cn(
      "flex h-6 items-center gap-1 rounded-md px-2 text-[11px] text-muted-foreground hover:bg-accent",
      !current && "text-destructive",
    )}
    onclick={() => (open = !open)}
  >
    <span>{label}</span>
    <Icon name="chevron.down" size={11} />
  </button>
  {#if open}
    <div class="fixed inset-0 z-[55]" onclick={() => (open = false)}></div>
    <div class="absolute bottom-[30px] left-0 z-[60] flex max-h-[320px] min-w-[210px] flex-col overflow-y-auto rounded-lg border border-border bg-popover p-1 shadow-xl">
      {#each available as m (m.id)}
        <button
          class={cn(
            "whitespace-nowrap rounded px-2.5 py-1.5 text-left text-[12px] hover:bg-accent",
            m.id === conv?.modelConfigID && "bg-primary/12",
          )}
          onclick={() => pick(m.id)}
        >
          {m.displayName} · {app.providers.find((p) => p.id === m.providerID)?.name ?? ""}
        </button>
      {/each}
      {#if available.length === 0}
        <div class="px-2.5 py-1.5 text-[12px] text-muted-foreground">{t("无可用对话模型")}</div>
      {/if}
    </div>
  {/if}
</div>
