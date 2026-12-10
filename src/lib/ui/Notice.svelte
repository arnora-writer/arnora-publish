<script lang="ts">
  import type { Snippet } from "svelte";
  import { toneClasses, type Tone } from "./types";

  let {
    title,
    message = "",
    tone = "info",
    children,
  }: { title: string; message?: string; tone?: Tone; children?: Snippet } = $props();
</script>

<div
  class="rounded-md border-l-4 px-4 py-3 {toneClasses[tone]}"
  role={tone === "error" ? "alert" : "status"}
>
  <p class="text-sm font-semibold">{title}</p>
  {#if message}<p class="mt-1 text-sm text-ink">{message}</p>{/if}
  {@render children?.()}
</div>
