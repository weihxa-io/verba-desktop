<script lang="ts">
  export let text = "";
  export let color = "var(--primary)";
</script>

<span
  class="inline-flex items-center rounded-md px-1.5 py-0.5 text-[11px] font-medium whitespace-nowrap"
  style="color: {color}; background: color-mix(in srgb, {color} 14%, transparent)"
  >{text}</span
>
