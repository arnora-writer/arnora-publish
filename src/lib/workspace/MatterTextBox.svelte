<script lang="ts">
  import { untrack } from "svelte";
  import { Field } from "$lib/ui";
  import { htmlToText, textToHtml } from "./matterText";

  let { label, html, onChange }: { label: string; html: string; onChange: (html: string) => void } =
    $props();

  // The box keeps what the writer types; the stored HTML is only read once.
  let text = $state(untrack(() => htmlToText(html)));
</script>

<Field
  {label}
  multiline
  bind:value={text}
  placeholder="Write this page…"
  helper="Leave a blank line between paragraphs. *Italic* and **bold** carry over."
  onChange={(next) => onChange(textToHtml(next))}
/>
