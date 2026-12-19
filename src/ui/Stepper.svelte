<script lang="ts">
  import { cn } from "$lib/utils";

  export let value = 0;
  export let min = 1;
  export let max = 100;
  export let onchange: ((v: number) => void) | undefined = undefined;

  const btn = "size-6 rounded-md border border-input bg-background text-foreground transition-colors hover:bg-accent disabled:opacity-40 disabled:pointer-events-none";
  function clamp(v: number) {
    return Math.min(max, Math.max(min, v));
  }
</script>

<span class="inline-flex items-center gap-1.5">
  <button class={btn} disabled={value <= min} onclick={() => onchange?.(clamp(value - 1))}>−</button>
  <span class="min-w-[16px] text-center text-[13px] tabular-nums">{value}</span>
  <button class={cn(btn)} disabled={value >= max} onclick={() => onchange?.(clamp(value + 1))}>+</button>
</span>
