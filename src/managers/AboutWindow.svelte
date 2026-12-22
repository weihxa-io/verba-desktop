<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { t, initLang } from "../lib/i18n.svelte";
  import Button from "../ui/Button.svelte";

  const LS_CHECK = "update.lastCheck";
  const LS_SKIP = "update.skipVersion";
  const DAY = 24 * 60 * 60 * 1000;

  let version = $state("?");
  let updateMsg = $state("");
  let checking = $state(false);
  let available = $state<string | null>(null);

  onMount(async () => {
    await initLang();
    version = await commands.appVersion();
    // 24h 节流：到期自动检查（失败静默）
    const last = Number(localStorage.getItem(LS_CHECK) || 0);
    if (Date.now() - last > DAY) {
      void checkUpdate(false);
    }
  });

  async function checkUpdate(manual = true) {
    checking = true;
    updateMsg = "";
    available = null;
    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      const update = await check();
      localStorage.setItem(LS_CHECK, String(Date.now()));
      if (update) {
        const skipped = localStorage.getItem(LS_SKIP);
        available = update.version;
        if (!manual && skipped === update.version) {
          updateMsg = t("已是最新版本");
          available = null;
        } else {
          updateMsg = `${t("发现新版本")}：${update.version}`;
        }
      } else {
        updateMsg = t("已是最新版本");
      }
    } catch (e) {
      updateMsg = `${t("检查更新失败")}：${e}`;
    }
    checking = false;
  }
  function skipVersion() {
    if (available) localStorage.setItem(LS_SKIP, available);
    available = null;
    updateMsg = t("已跳过此版本");
  }
</script>

<div class="flex h-full flex-col items-center justify-center gap-2.5 bg-background p-6 text-center">
  <img src="/transcript/logo.png" alt="" class="size-[72px] object-contain" />
  <h1 class="text-[18px] font-semibold">{t("知言")} / Verba</h1>
  <div class="text-[12px] text-muted-foreground">{t("版本")} {version}</div>
  <p class="max-w-[280px] text-[12px] leading-relaxed text-muted-foreground">{t("跨平台桌面大模型对话客户端。调用任意 OpenAI 兼容接口。")}</p>
  <div class="my-2 flex gap-2">
    <Button onclick={() => checkUpdate(true)} disabled={checking}>{checking ? t("检查中") : t("检查更新")}</Button>
    <Button variant="borderless" onclick={() => openUrl("https://weihxa-io.github.io/Verba")}>{t("项目主页")}</Button>
  </div>
  <div class="flex flex-wrap justify-center gap-x-4 gap-y-1 text-[12px]">
    <button class="text-primary hover:underline" onclick={() => openUrl("https://weihxa-io.github.io/starry/")}>{t("内置搜索 starry")}</button>
    <button class="text-primary hover:underline" onclick={() => openUrl("https://github.com/weihxa-io/Verba/issues")}>{t("问题反馈")}</button>
  </div>
  {#if updateMsg}
    <div class="flex items-center gap-2 text-[12px] text-muted-foreground">
      <span>{updateMsg}</span>
      {#if available}<button class="text-primary hover:underline" onclick={skipVersion}>{t("跳过此版本")}</button>{/if}
    </div>
  {/if}
  <div class="text-[12px] text-muted-foreground">© 2026 weihxa-io · MIT License</div>
</div>
