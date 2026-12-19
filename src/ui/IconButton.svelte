<script lang="ts">
  import { cn } from "$lib/utils";
  import Icon from "./Icon.svelte";

  export let name: string;
  export let size = 16;
  export let title = "";
  export let active = false;
  export let danger = false;
  export let disabled = false;
  export let onclick: ((e: MouseEvent) => void) | undefined = undefined;

  $: classes = cn(
    "inline-flex items-center justify-center size-7 rounded-md text-muted-foreground transition-colors",
    "hover:bg-accent hover:text-foreground",
    active && "text-primary",
    danger && "hover:text-destructive",
    disabled && "opacity-40 pointer-events-none",
  );
</script>

<button class={classes} {title} {disabled} {onclick}>
  <Icon {name} {size} />
</button>
