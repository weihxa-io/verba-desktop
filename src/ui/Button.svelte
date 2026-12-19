<script lang="ts">
  import { tv } from "tailwind-variants";

  type Variant = "default" | "primary" | "destructive" | "borderless" | "ghost";
  type Size = "sm" | "md" | "lg" | "icon";

  export let variant: Variant = "default";
  export let size: Size = "md";
  export let disabled = false;
  export let onclick: ((e: MouseEvent) => void) | undefined = undefined;

  const button = tv({
    base: "inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-md text-[13px] font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring/40 disabled:pointer-events-none disabled:opacity-50 select-none",
    variants: {
      variant: {
        default: "bg-secondary text-secondary-foreground hover:bg-secondary/70",
        primary: "bg-primary text-primary-foreground hover:bg-primary/90 shadow-sm",
        destructive: "bg-destructive/10 text-destructive hover:bg-destructive/20",
        borderless: "text-primary hover:bg-accent",
        ghost: "hover:bg-accent text-foreground",
      },
      size: {
        sm: "h-7 px-2.5",
        md: "h-8 px-3",
        lg: "h-9 px-4",
        icon: "size-8 p-0",
      },
    },
    defaultVariants: { variant: "default", size: "md" },
  });

  $: classes = button({ variant, size });
</script>

<button class={classes} {disabled} {onclick}>
  <slot />
</button>
