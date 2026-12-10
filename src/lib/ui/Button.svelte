<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Variant = "primary" | "secondary" | "ghost" | "danger";

  let {
    children,
    variant = "primary",
    busy = false,
    disabled = false,
    type = "button",
    class: extra = "",
    ...rest
  }: HTMLButtonAttributes & { children?: Snippet; variant?: Variant; busy?: boolean } = $props();

  const variants: Record<Variant, string> = {
    primary: "bg-accent text-on-accent border-accent hover:bg-accent-hover",
    secondary: "bg-surface text-ink border-rule hover:bg-sunken",
    ghost: "bg-transparent text-ink border-transparent hover:bg-sunken",
    danger: "bg-surface text-danger border-danger hover:bg-danger-soft",
  };
</script>

<button
  {...rest}
  {type}
  disabled={disabled || busy}
  aria-busy={busy || undefined}
  class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border px-4 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:border-disabled disabled:bg-disabled disabled:text-on-disabled {variants[
    variant
  ]} {extra}"
>
  {@render children?.()}
</button>
