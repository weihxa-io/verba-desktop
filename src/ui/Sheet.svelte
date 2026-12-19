<script lang="ts">
  import { Dialog } from "bits-ui";

  export let open = false;
  export let title = "";
  export let width = 440;
  export let onClose: (() => void) | undefined = undefined;
</script>

<Dialog.Root {open} onOpenChange={(v) => { if (!v) onClose?.(); }}>
  <Dialog.Portal>
    <Dialog.Overlay class="verba-overlay fixed inset-0 z-[210] bg-black/40 backdrop-blur-[2px]" />
    <Dialog.Content
      style="width: {width}px"
      class="verba-content fixed left-1/2 top-1/2 z-[211] flex max-h-[88vh] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-card p-5 text-card-foreground shadow-2xl outline-none"
    >
      {#if title}<Dialog.Title class="mb-4 text-[13px] font-semibold">{title}</Dialog.Title>{/if}
      <div class="flex flex-col gap-2.5 overflow-y-auto"><slot /></div>
      <div class="mt-4 flex justify-end gap-2 empty:hidden"><slot name="footer" /></div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
