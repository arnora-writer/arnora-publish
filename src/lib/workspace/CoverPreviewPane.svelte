<script lang="ts">
  import { publishApi } from "./api";
  import type { CoverPreview } from "./types";

  let {
    editionId,
    revision,
    onPreview,
  }: {
    editionId: string;
    /** Bumped after every saved change that can change the cover. */
    revision: number;
    onPreview: (preview: CoverPreview | null, error: string | null) => void;
  } = $props();

  let preview = $state<CoverPreview | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);

  $effect(() => {
    const id = editionId;
    void revision;
    let current = true;
    loading = true;
    publishApi
      .previewCover(id, 1600)
      .then((next) => {
        if (!current) return;
        preview = next;
        error = null;
        onPreview(next, null);
      })
      .catch((e) => {
        if (!current) return;
        error = String(e);
        onPreview(null, error);
      })
      .finally(() => {
        if (current) loading = false;
      });
    return () => {
      current = false;
    };
  });
</script>

<div class="cp">
  <p class="cp-note" role="status">
    {#if loading}Updating…{:else}Back, spine and front. Pink lines are the trim, dashed blue the
      safe area, and the pale box the barcode area. Guides don't print.{/if}
  </p>
  {#if error}
    <div class="ws-empty ws-stack cp-empty" role="alert">
      <h4>The cover preview couldn't load</h4>
      <p>{error}</p>
    </div>
  {:else if preview}
    <div class="cp-desk">
      <img
        src={preview.dataUrl}
        width={preview.widthPx}
        height={preview.heightPx}
        alt="Full cover preview with trim, safe area and barcode guides"
        data-testid="cover-preview"
      />
    </div>
  {/if}
</div>

<style>
  .cp {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .cp-note {
    flex: none;
    margin: 0;
    padding: 0 var(--space-m) var(--space-s);
    font: var(--text-small) / 1.5 var(--font-ui);
    color: var(--color-text-muted);
  }
  .cp-empty {
    flex: 1;
    padding: var(--space-l) var(--space-m);
  }
  .cp-desk {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: var(--space-m);
    border-top: var(--border-hair);
    overflow: auto;
  }
  .cp-desk img {
    max-width: 100%;
    height: auto;
    box-shadow: var(--shadow-prose);
  }
</style>
