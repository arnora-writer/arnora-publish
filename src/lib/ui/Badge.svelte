<script lang="ts">
  import { toneClasses, type Tone } from "./types";

  let { label, tone = "neutral" }: { label: string; tone?: Tone | "neutral" } = $props();
</script>

<span
  class="inline-flex items-center rounded-full border px-2 py-0.5 text-xs font-medium {toneClasses[
    tone
  ]}">{label}</span
>
