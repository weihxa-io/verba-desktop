<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { t, initLang } from "../lib/i18n.svelte";
  import Button from "../ui/Button.svelte";

  let version = $state("?");

  onMount(async () => {
    await initLang();
    version = await commands.appVersion();
  });
</script>

<div class="flex h-full flex-col items-center justify-center gap-2.5 bg-background p-6 text-center">
  <img src="/transcript/logo.png" alt="" class="size-[72px] object-contain" />
  <h1 class="text-[18px] font-semibold">{t("知言")} / Verba</h1>
  <div class="text-[12px] text-muted-foreground">{t("版本")} {version}</div>
  <p class="max-w-[280px] text-[12px] leading-relaxed text-muted-foreground">{t("跨平台桌面大模型对话客户端。调用任意 OpenAI 兼容接口。")}</p>
  <div class="my-2 flex gap-2">
    <Button variant="borderless" onclick={() => openUrl("https://weihxa-io.github.io/Verba")}>{t("项目主页")}</Button>
  </div>
  <div class="flex flex-wrap justify-center gap-x-4 gap-y-1 text-[12px]">
    <button class="text-primary hover:underline" onclick={() => openUrl("https://weihxa-io.github.io/starry/")}>{t("内置搜索 starry")}</button>
    <button class="text-primary hover:underline" onclick={() => openUrl("https://github.com/weihxa-io/Verba/issues")}>{t("问题反馈")}</button>
  </div>
  <div class="text-[12px] text-muted-foreground">© 2026 weihxa-io · MIT License</div>
</div>
