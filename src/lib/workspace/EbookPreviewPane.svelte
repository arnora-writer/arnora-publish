<script lang="ts">
  import { publishApi } from "./api";
  import type { PreflightIssue } from "./types";
  import { EBOOK_DEVICES, deviceWidth } from "./model";

  let {
    editionId,
    revision,
    onPreflight,
  }: {
    editionId: string;
    /** Bumped after every saved change that can change the ebook. */
    revision: number;
    onPreflight: (issues: PreflightIssue[], error: string | null) => void;
  } = $props();

  let device = $state("ereader");
  let html = $state("");
  let loading = $state(true);
  let error = $state<string | null>(null);

  $effect(() => {
    const id = editionId;
    void revision;
    let current = true;
    loading = true;
    publishApi
      .previewEpubEdition(id)
      .then((preview) => {
        if (!current) return;
        html = preview.html;
        error = null;
        onPreflight(preview.preflight, null);
      })
      .catch((e) => {
        if (!current) return;
        error = String(e);
        onPreflight([], error);
      })
      .finally(() => {
        if (current) loading = false;
      });
    return () => {
      current = false;
    };
  });
</script>

<div class="ep">
  <div class="ep-tools">
    <div class="ws-segment-track" role="group" aria-label="Device width">
      {#each EBOOK_DEVICES as d (d.value)}
        <button
          type="button"
          class="ws-segment"
          class:ws-selected={device === d.value}
          aria-pressed={device === d.value}
          onclick={() => (device = d.value)}>{d.label}</button
        >
      {/each}
    </div>
    <span class="ep-note" role="status">
      {#if loading}Updating…{:else}The EPUB's own pages and styles. Readers may swap in their own
        font.{/if}
    </span>
  </div>
  {#if error}
    <div class="ws-empty ws-stack ep-empty" role="alert">
      <h4>The preview couldn't load the book</h4>
      <p>{error}</p>
    </div>
  {:else}
    <div class="ep-desk">
      <iframe
        title="Ebook preview"
        sandbox=""
        srcdoc={html}
        style:width={`${deviceWidth(device)}px`}
      ></iframe>
    </div>
  {/if}
</div>

<style>
  .ep-tools .ws-segment {
    white-space: nowrap;
  }
  .ep {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .ep-tools {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2xs) var(--space-s);
    padding: 0 var(--space-m) var(--space-s);
  }
  .ep-note {
    display: inline-flex;
    align-items: center;
    gap: var(--space-3xs);
    font: var(--text-small) / 1.5 var(--font-ui);
    color: var(--color-text-muted);
  }
  .ep-empty {
    flex: 1;
    padding: var(--space-l) var(--space-m);
  }
  .ep-desk {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    justify-content: center;
    padding: var(--space-m);
    border-top: var(--border-hair);
    overflow: auto;
  }
  .ep-desk iframe {
    color-scheme: light;
    max-width: 100%;
    height: 100%;
    min-height: 480px;
    border: 0;
    border-radius: var(--radius-l);
    background: var(--color-prose-bg);
    box-shadow: var(--shadow-prose);
  }
</style>
