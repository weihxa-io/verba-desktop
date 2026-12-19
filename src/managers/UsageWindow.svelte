<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import { t, initLang, wireLangEvents } from "../lib/i18n.svelte";
  import { cn } from "$lib/utils";

  let records: any[] = $state([]);
  let range = $state("d30");
  let dimension = $state("total");
  let chartType = $state("bar");

  onMount(async () => {
    await initLang();
    await wireLangEvents();
    records = await commands.usageList();
  });

  const palette = ["#0a84ff", "#af52de", "#ff9500", "#34c759", "#ff2d55", "#30b0c7", "#5e5ce6", "#a2845e"];

  function rangeDays(): number | null {
    return range === "d7" ? 7 : range === "d30" ? 30 : range === "d90" ? 90 : null;
  }
  function seriesName(r: any): string {
    if (dimension === "provider") return r.providerName || "—";
    if (dimension === "model") return r.modelName || "—";
    return t("总计");
  }
  const filtered = $derived.by(() => {
    const days = rangeDays();
    if (days == null) return records;
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    start.setDate(start.getDate() - (days - 1));
    return records.filter((r) => new Date(r.day).getTime() >= start.getTime());
  });
  const days = $derived.by(() => {
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    if (rangeDays() != null) start.setDate(start.getDate() - ((rangeDays() as number) - 1));
    else {
      const min = filtered.reduce((m: number, r: any) => Math.min(m, new Date(r.day).getTime()), Date.now());
      start.setTime(min);
      start.setHours(0, 0, 0, 0);
    }
    const out: { key: string; label: string; ts: number }[] = [];
    const cur = new Date(start);
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    while (cur.getTime() <= today.getTime()) {
      out.push({ key: cur.toISOString().slice(0, 10), label: `${cur.getMonth() + 1}/${cur.getDate()}`, ts: cur.getTime() });
      cur.setDate(cur.getDate() + 1);
    }
    return out;
  });
  const series = $derived.by(() => {
    const set = new Set<string>();
    for (const r of filtered) set.add(seriesName(r));
    return [...set].sort();
  });
  function totalByDaySeries(dayTs: number, name: string): number {
    const dayEnd = dayTs + 86400000;
    return filtered
      .filter((r) => {
        const ts = new Date(r.day).getTime();
        return ts >= dayTs && ts < dayEnd && seriesName(r) === name;
      })
      .reduce((s, r) => s + r.promptTokens + r.completionTokens, 0);
  }
  const maxDay = $derived(Math.max(1, ...days.map((d) => series.reduce((s, name) => s + totalByDaySeries(d.ts, name), 0))));
  const todayTotal = $derived.by(() => {
    const todayStart = new Date();
    todayStart.setHours(0, 0, 0, 0);
    return records.filter((r) => new Date(r.day).getTime() >= todayStart.getTime()).reduce((s, r) => s + r.promptTokens + r.completionTokens, 0);
  });
  const allTotal = $derived(records.reduce((s, r) => s + r.promptTokens + r.completionTokens, 0));
  const anyEstimated = $derived(filtered.some((r) => r.estimated));
  const top = $derived.by(() => {
    const sums: Record<string, number> = {};
    for (const r of filtered) sums[seriesName(r)] = (sums[seriesName(r)] ?? 0) + r.promptTokens + r.completionTokens;
    return Object.entries(sums).sort((a, b) => b[1] - a[1]).slice(0, 8);
  });
  function colorOf(name: string) {
    return palette[series.indexOf(name) % palette.length];
  }
  function fmt(n: number) {
    if (n >= 1_000_000) return (n / 1_000_000).toFixed(1) + "M";
    if (n >= 1_000) return (n / 1_000).toFixed(1) + "K";
    return String(n);
  }
  // 折线图：每个序列的归一化坐标（x: 0..100, y: 0..100，0 在底部）
  const W = 100;
  const H = 100;
  function linePoints(name: string): string {
    if (days.length <= 1) {
      const v = days.length ? totalByDaySeries(days[0].ts, name) / maxDay : 0;
      return `0,${H - v * H} ${W},${H - v * H}`;
    }
    return days
      .map((d, i) => {
        const x = (i / (days.length - 1)) * W;
        const y = H - (totalByDaySeries(d.ts, name) / maxDay) * H;
        return `${x.toFixed(2)},${y.toFixed(2)}`;
      })
      .join(" ");
  }
  const segBtn = "rounded px-2.5 py-1 text-[12px]";
</script>

<div class="h-full overflow-y-auto bg-background p-5">
  <h1 class="mb-4 text-[17px] font-semibold">{t("用量统计")}</h1>
  <div class="mb-4 flex gap-3">
    <div class="flex-1 rounded-xl border border-border bg-card p-3.5">
      <div class="text-[11px] text-muted-foreground">{t("今日")}</div>
      <div class="mt-1 text-[20px] font-semibold">{fmt(todayTotal)}</div>
    </div>
    <div class="flex-1 rounded-xl border border-border bg-card p-3.5">
      <div class="flex items-center gap-1.5 text-[11px] text-muted-foreground">
        <span>{t("总计")}</span>
        {#if anyEstimated}<span class="rounded-full bg-foreground/[0.08] px-1.5 py-0.5 text-[10px]">{t("含估算")}</span>{/if}
      </div>
      <div class="mt-1 text-[20px] font-semibold">{fmt(allTotal)}</div>
    </div>
  </div>

  <div class="mb-4 flex flex-wrap gap-3">
    <div class="inline-flex rounded-md bg-foreground/[0.06] p-0.5">
      {#each [["d7", t("近7天")], ["d30", t("近30天")], ["d90", t("近90天")], ["all", t("全部")]] as opt (opt[0])}
        <button class={cn(segBtn, range === opt[0] && "bg-background shadow-sm")} onclick={() => (range = opt[0])}>{opt[1]}</button>
      {/each}
    </div>
    <div class="inline-flex rounded-md bg-foreground/[0.06] p-0.5">
      {#each [["total", t("总计")], ["provider", t("按服务商")], ["model", t("按模型")]] as opt (opt[0])}
        <button class={cn(segBtn, dimension === opt[0] && "bg-background shadow-sm")} onclick={() => (dimension = opt[0])}>{opt[1]}</button>
      {/each}
    </div>
    <div class="inline-flex rounded-md bg-foreground/[0.06] p-0.5">
      {#each [["bar", t("柱状图")], ["line", t("折线图")]] as opt (opt[0])}
        <button class={cn(segBtn, chartType === opt[0] && "bg-background shadow-sm")} onclick={() => (chartType = opt[0])}>{opt[1]}</button>
      {/each}
    </div>
  </div>

  {#if chartType === "bar"}
    <div class="flex h-[170px] items-end gap-1 overflow-x-auto border-b border-border py-2">
      {#each days as d (d.key)}
        <div class="flex h-full min-w-[14px] flex-1 flex-col items-center" title={d.key}>
          <div class="flex w-full flex-1 flex-col-reverse items-stretch gap-px">
            {#each series as name (name)}
              {@const v = totalByDaySeries(d.ts, name)}
              {#if v > 0}
                <div class="min-h-px rounded-sm" style="height: {(v / maxDay) * 100}%; background: {colorOf(name)}"></div>
              {/if}
            {/each}
          </div>
          <div class="mt-1 text-[9px] whitespace-nowrap text-muted-foreground">{d.label}</div>
        </div>
      {/each}
      {#if days.length === 0}<div class="text-[11px] text-muted-foreground">{t("暂无用量记录")}</div>{/if}
    </div>
  {:else}
    <div class="h-[170px] border-b border-border py-2">
      {#if days.length === 0}
        <div class="text-[11px] text-muted-foreground">{t("暂无用量记录")}</div>
      {:else}
        <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" class="h-[150px] w-full overflow-visible">
          {#each series as name (name)}
            <polyline
              points={linePoints(name)}
              fill="none"
              stroke={colorOf(name)}
              stroke-width="1.2"
              vector-effect="non-scaling-stroke"
              stroke-linejoin="round"
              stroke-linecap="round"
            />
          {/each}
        </svg>
      {/if}
    </div>
  {/if}

  {#if series.length > 1}
    <div class="my-2.5 flex flex-wrap gap-3 text-[11px] text-muted-foreground">
      {#each series as name (name)}
        <span class="inline-flex items-center gap-1"><i class="inline-block size-[9px] rounded-sm" style="background:{colorOf(name)}"></i>{name}</span>
      {/each}
    </div>
  {/if}

  <table class="mt-3 w-full border-collapse text-[12px]">
    <thead><tr><th class="border-b border-border px-2 py-1.5 text-left font-medium text-muted-foreground">{t("按服务商")} / {t("按模型")}</th><th class="border-b border-border px-2 py-1.5 text-right font-medium text-muted-foreground">{t("合计")}</th></tr></thead>
    <tbody>
      {#each top as row (row[0])}
        <tr><td class="border-b border-border px-2 py-1.5">{row[0]}</td><td class="border-b border-border px-2 py-1.5 text-right">{fmt(row[1])}</td></tr>
      {/each}
      {#if top.length === 0}<tr><td colspan="2" class="px-2 py-1.5 text-center text-muted-foreground">{t("暂无用量记录")}</td></tr>{/if}
    </tbody>
  </table>
</div>
