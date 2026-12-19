<script lang="ts">
  import { app, newConversation } from "../lib/app.svelte";
  import { openWindow } from "../lib/windows";
  import { t } from "../lib/i18n.svelte";
  import IconButton from "../ui/IconButton.svelte";

  let { section = "chat" }: { section?: string } = $props();
  const title = $derived(app.conversations.find((c) => c.id === app.selectedId)?.title ?? "");
</script>

<header
  data-tauri-drag-region
  class="flex h-[52px] flex-none items-center justify-between border-b border-border bg-muted pr-3 pl-[84px] select-none"
>
  <div class="flex min-w-0 flex-1 items-center gap-1.5">
    <span class="flex-none text-[13px] font-semibold">{t("知言")}</span>
    {#if section === "chat" && title}
      <span class="flex-none text-muted-foreground">·</span>
      <span class="truncate text-[13px] font-semibold text-muted-foreground">{title}</span>
    {/if}
  </div>
  <div class="flex items-center gap-1" data-no-drag>
    <IconButton name="square.and.pencil" title={t("新对话")} onclick={() => newConversation()} />
    <div class="mx-0.5 h-5 w-px bg-border"></div>
    <IconButton name="chart.bar.xaxis" title={t("用量统计")} onclick={() => openWindow("usage")} />
    <IconButton name="wrench.and.screwdriver" title={t("工具与管理")} onclick={() => openWindow("manager", { tab: "tools" })} />
    <IconButton name="gear" title={t("设置")} onclick={() => openWindow("settings")} />
  </div>
</header>
