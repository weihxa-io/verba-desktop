<script lang="ts">
  import { AlertDialog } from "bits-ui";
  import Button from "./Button.svelte";

  export let open = false;
  export let title = "";
  export let message = "";
  export let confirmText = "确定";
  export let cancelText = "取消";
  export let destructive = false;
  export let onConfirm: (() => void) | undefined = undefined;
  export let onCancel: (() => void) | undefined = undefined;
</script>

<AlertDialog.Root {open} onOpenChange={(v) => { if (!v) onCancel?.(); }}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="verba-overlay fixed inset-0 z-[200] bg-black/40 backdrop-blur-[2px]" />
    <AlertDialog.Content
      class="verba-content fixed left-1/2 top-1/2 z-[201] w-80 max-w-[86vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-card p-5 text-center shadow-2xl outline-none"
    >
      <AlertDialog.Title class="mb-1.5 text-[13px] font-semibold">{title}</AlertDialog.Title>
      {#if message}
        <AlertDialog.Description class="text-xs leading-relaxed text-muted-foreground">{message}</AlertDialog.Description>
      {/if}
      <div class="mt-4 flex justify-center gap-2">
        <Button onclick={() => onCancel?.()}>{cancelText}</Button>
        <Button variant={destructive ? "destructive" : "primary"} onclick={() => onConfirm?.()}>{confirmText}</Button>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
