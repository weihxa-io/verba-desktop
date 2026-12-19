<script lang="ts">
  import { Switch } from "bits-ui";

  export let checked = false;
  export let disabled = false;
  export let onchange: ((v: boolean) => void) | undefined = undefined;
</script>

<Switch.Root
  {checked}
  {disabled}
  onCheckedChange={(v) => onchange?.(v)}
  class="relative inline-flex h-[18px] w-[32px] shrink-0 items-center rounded-full transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring/40
    data-[state=checked]:bg-primary data-[state=unchecked]:bg-input disabled:opacity-40"
>
  <Switch.Thumb
    class="block size-[14px] rounded-full bg-white shadow-sm transition-transform
      data-[state=unchecked]:translate-x-[2px] data-[state=checked]:translate-x-[16px]"
  />
</Switch.Root>
