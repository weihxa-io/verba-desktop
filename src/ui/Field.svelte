<script lang="ts">
  import { cn } from "$lib/utils";

  export let label = "";
  export let value = "";
  export let type: "text" | "password" | "number" = "text";
  export let placeholder = "";
  export let note = "";
  export let invalid = false;

  $: inputCls = cn(
    "h-8 w-full rounded-md border bg-background px-2.5 text-[13px] outline-none transition-colors",
    "placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring/35",
    invalid ? "border-destructive" : "border-input focus-visible:border-ring",
  );
</script>

<label class="flex min-w-0 flex-1 flex-col gap-1 text-xs">
  {#if label}<span class="text-muted-foreground">{label}</span>{/if}
  <input class={inputCls} {type} {placeholder} bind:value />
  {#if note}<span class={cn("text-[11px] leading-snug", invalid ? "text-destructive" : "text-muted-foreground")}>{note}</span>{/if}
</label>
