<script lang="ts">
  export let value = "";
  export let options: { value: string; label: string }[] = [];
  export let label = "";
  export let onchange: ((v: string) => void) | undefined = undefined;
</script>

<label class="flex flex-col gap-1 text-xs">
  {#if label}<span class="text-muted-foreground">{label}</span>{/if}
  <select
    bind:value
    onchange={() => onchange?.(value)}
    class="h-8 rounded-md border border-input bg-background px-2 text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35"
  >
    {#each options as opt (opt.value)}
      <option value={opt.value}>{opt.label}</option>
    {/each}
  </select>
</label>
