<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { commands, convertFileSrc } from "../ipc";
  import { decodeVerbaFile } from "../transcript/markdown";
  import { t } from "../lib/i18n.svelte";
  import { save } from "@tauri-apps/plugin-dialog";

  const params = new URLSearchParams(location.search);
  let images: string[] = (() => {
    try {
      return JSON.parse(params.get("images") ?? "[]");
    } catch {
      return [];
    }
  })();
  let index = Number(params.get("index") ?? 0) || 0;
  let zoom = $state(1);
  let unlisten: (() => void) | null = null;

  function localPath(ref: string): string {
    if (ref.startsWith("verba-file://")) return decodeVerbaFile(ref);
    return ref;
  }
  function imgSrc(ref: string): string {
    if (/^(https?:|data:|blob:|asset:)/i.test(ref) || ref.startsWith("http://asset.localhost")) return ref;
    try {
      return convertFileSrc(localPath(ref));
    } catch {
      return ref;
    }
  }
  function step(delta: number) {
    const n = images.length;
    if (n === 0) return;
    index = (index + delta + n) % n;
    zoom = 1;
  }
  function setZoom(z: number) {
    zoom = Math.min(6, Math.max(0.25, z));
  }
  async function saveCurrent() {
    const ref = images[index];
    if (!ref) return;
    const src = localPath(ref);
    const ext = (src.split(".").pop() || "png").toLowerCase();
    const target = await save({ defaultPath: `image.${ext}` });
    if (typeof target === "string") {
      try {
        await commands.saveImage(src, target);
      } catch {
        /* ignore */
      }
    }
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") window.close();
    else if (e.key === "ArrowLeft") step(-1);
    else if (e.key === "ArrowRight") step(1);
    else if (e.key === "+" || e.key === "=") setZoom(zoom + 0.25);
    else if (e.key === "-") setZoom(zoom - 0.25);
    else if (e.key === "0") zoom = 1;
  }

  onMount(async () => {
    window.addEventListener("keydown", onKey);
    const { listen } = await import("@tauri-apps/api/event");
    const un = await listen("image-viewer://load", (e) => {
      const p = e.payload as { images: string[]; index: number };
      images = p.images ?? [];
      index = p.index ?? 0;
      zoom = 1;
    });
    unlisten = un;
  });
  onDestroy(() => {
    window.removeEventListener("keydown", onKey);
    unlisten?.();
  });
</script>

<div
  class="flex h-full flex-col bg-black/90 text-white"
  oncontextmenu={(e) => e.preventDefault()}
>
  <div class="flex flex-none items-center justify-center gap-1 py-2">
    {#if images.length > 1}
      <button class="rounded-md px-2 py-1 text-[13px] hover:bg-white/10" title={t("上一张")} onclick={() => step(-1)}>‹</button>
      <span class="min-w-[52px] text-center text-[12px] tabular-nums">{index + 1} / {images.length}</span>
      <button class="rounded-md px-2 py-1 text-[13px] hover:bg-white/10" title={t("下一张")} onclick={() => step(1)}>›</button>
      <span class="mx-2 h-5 w-px bg-white/20"></span>
    {/if}
    <button class="rounded-md px-2 py-1 text-[12px] hover:bg-white/10" title={t("缩小")} onclick={() => setZoom(zoom - 0.25)}>−</button>
    <span class="min-w-[42px] text-center text-[12px] tabular-nums">{Math.round(zoom * 100)}%</span>
    <button class="rounded-md px-2 py-1 text-[12px] hover:bg-white/10" title={t("放大")} onclick={() => setZoom(zoom + 0.25)}>+</button>
    <button class="rounded-md px-2 py-1 text-[12px] hover:bg-white/10" onclick={() => (zoom = 1)}>{t("重置")}</button>
    <span class="mx-2 h-5 w-px bg-white/20"></span>
    <button class="rounded-md px-2 py-1 text-[12px] hover:bg-white/10" onclick={saveCurrent}>{t("保存图片")}</button>
  </div>
  <div class="grid flex-1 place-items-center overflow-auto p-4">
    {#if images.length}
      <img
        src={imgSrc(images[index])}
        alt=""
        style="transform: scale({zoom});"
        class="max-h-[82vh] max-w-[90vw] rounded-lg transition-transform"
        oncontextmenu={(e) => e.preventDefault()}
        ondragstart={(e) => e.preventDefault()}
      />
    {:else}
      <span class="text-[13px] text-white/60">{t("无图片")}</span>
    {/if}
  </div>
</div>
