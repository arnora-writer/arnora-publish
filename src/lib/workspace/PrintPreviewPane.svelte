<script lang="ts">
  import { onDestroy } from "svelte";
  import type { PreviewPage, PrintPreview } from "./types";
  import { publishApi } from "./api";
  import { PreviewLoader, type LoaderState } from "./previewLoader";
  import { spreads } from "./model";

  let {
    editionId,
    revision,
    onFacts,
  }: {
    editionId: string;
    /** Bumped after every saved change that can move the layout. */
    revision: number;
    onFacts: (facts: PrintPreview | null, error: string | null) => void;
  } = $props();

  let view = $state<"single" | "spreads">("spreads");
  /** `0` fits the pages to the pane. */
  let zoom = $state(0);
  let deskWidth = $state(0);
  let shown = $state<LoaderState>({ facts: null, pages: new Map(), loading: true, error: null });

  const loader = new PreviewLoader({
    fetch: publishApi.previewPrintEdition,
    onState: (next) => {
      shown = next;
      onFacts(next.facts, next.error);
    },
  });

  let lastEdition = "";
  $effect(() => {
    const id = editionId;
    void revision;
    const switched = id !== lastEdition;
    lastEdition = id;
    loader.refresh(id, switched);
  });
  onDestroy(() => loader.dispose());

  const count = $derived(shown.facts?.pageCount ?? 0);
  const rows = $derived(
    view === "spreads"
      ? spreads(count)
      : Array.from({ length: count }, (_, i): [number | null, number | null] => [i + 1, null])
  );
  /** Sheet size on screen, from the trim at 96 CSS px per inch. */
  const trimW = $derived(shown.facts?.trimWidthIn ?? 6);
  const trimH = $derived(shown.facts?.trimHeightIn ?? 9);
  const fit = $derived(
    deskWidth > 0
      ? Math.min(1, (deskWidth - 48) / ((view === "spreads" ? 2 : 1) * trimW * 96))
      : 0.5
  );
  const scale = $derived(zoom || fit);
  const sheetWidth = $derived(Math.round(trimW * 96 * scale));
  const sheetHeight = $derived(Math.round(trimH * 96 * scale));

  /** Report pages entering and leaving the scroll view to the loader. */
  function watch(node: HTMLElement, page: number) {
    if (typeof window.IntersectionObserver === "undefined") {
      loader.want([page]);
      return {};
    }
    let current = page;
    const observer = new window.IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) loader.want([current]);
          else loader.unwant([current]);
        }
      },
      { rootMargin: "600px 0px" }
    );
    observer.observe(node);
    return {
      update(next: number) {
        current = next;
      },
      destroy() {
        observer.disconnect();
      },
    };
  }
</script>

{#snippet sheet(page: number | null, image: PreviewPage | undefined)}
  {#if page === null}
    <div
      class="pp-sheet pp-blank"
      style:width={`${sheetWidth}px`}
      style:height={`${sheetHeight}px`}
    ></div>
  {:else}
    <figure
      class="pp-sheet"
      style:width={`${sheetWidth}px`}
      style:height={`${sheetHeight}px`}
      use:watch={page}
    >
      {#if image}
        <img src={image.dataUrl} alt={`Page ${page}`} width={sheetWidth} height={sheetHeight} />
      {:else}
        <span class="pp-pending" aria-hidden="true">{page}</span>
      {/if}
      <figcaption class="ws-sr">Page {page}</figcaption>
    </figure>
  {/if}
{/snippet}

<div class="pp">
  <div class="pp-tools">
    <div class="ws-segment-track" role="group" aria-label="Page view">
      <button
        type="button"
        class="ws-segment"
        class:ws-selected={view === "spreads"}
        aria-pressed={view === "spreads"}
        onclick={() => (view = "spreads")}>Spreads</button
      >
      <button
        type="button"
        class="ws-segment"
        class:ws-selected={view === "single"}
        aria-pressed={view === "single"}
        onclick={() => (view = "single")}>Single</button
      >
    </div>
    <div class="ws-segment-track" role="group" aria-label="Zoom">
      {#each [0, 0.75, 1] as z (z)}
        <button
          type="button"
          class="ws-segment"
          class:ws-selected={zoom === z}
          aria-pressed={zoom === z}
          onclick={() => (zoom = z)}>{z ? `${z * 100}%` : "Fit"}</button
        >
      {/each}
    </div>
    <span class="pp-status" role="status">
      {#if shown.loading}
        Laying out…
      {:else if count}
        {count} pages
      {/if}
    </span>
    <button
      type="button"
      class="ws-button ws-button--ghost ws-icon-button"
      aria-label="Lay out again"
      disabled={shown.loading}
      onclick={() => loader.refresh(editionId, true)}><span aria-hidden="true">↻</span></button
    >
  </div>

  {#if shown.error && !count}
    <div class="ws-empty ws-stack pp-empty" role="alert">
      <h4>The preview couldn't be laid out</h4>
      <p>{shown.error}</p>
    </div>
  {:else if !count}
    <div class="ws-empty ws-stack pp-empty" role="status">
      <h4>Laying out your book</h4>
      <p>A long book takes a few seconds the first time.</p>
    </div>
  {:else}
    <div
      class="pp-desk"
      class:pp-stale={shown.loading}
      aria-label="Print preview pages"
      bind:clientWidth={deskWidth}
    >
      {#each rows as [left, right], index (index)}
        <div class="pp-row" class:pp-spread={view === "spreads"}>
          {@render sheet(left, left ? shown.pages.get(left) : undefined)}
          {#if view === "spreads"}
            {@render sheet(right, right ? shown.pages.get(right) : undefined)}
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .pp-tools .ws-segment {
    white-space: nowrap;
  }
  .pp {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .pp-tools {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2xs) var(--space-s);
    padding: 0 var(--space-m) var(--space-s);
  }
  .pp-status {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2xs);
    font: var(--text-small) / 1.5 var(--font-ui);
    color: var(--color-text-muted);
  }
  .pp-tools :global(.pp-spin),
  .pp-empty :global(.pp-spin) {
    animation: pp-spin 1s linear infinite;
  }
  @keyframes pp-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pp-tools :global(.pp-spin),
    .pp-empty :global(.pp-spin) {
      animation: none;
    }
  }
  .pp-empty {
    flex: 1;
    padding: var(--space-l) var(--space-m);
  }
  .pp-desk {
    flex: 1 1 auto;
    min-height: 0;
    overflow: auto;
    display: grid;
    justify-content: safe center;
    align-content: start;
    gap: var(--space-l);
    padding: var(--space-m) var(--space-m) var(--space-xl);
    border-top: var(--border-hair);
  }
  .pp-stale {
    cursor: progress;
  }
  .pp-row {
    display: flex;
    justify-content: safe center;
  }
  /* Facing pages meet at the gutter with no gap. */
  .pp-spread {
    gap: 0;
  }
  .pp-sheet {
    position: relative;
    flex: none;
    margin: 0;
    display: grid;
    place-items: center;
    background: var(--color-prose-bg);
    box-shadow: var(--shadow-prose);
  }
  .pp-blank {
    visibility: hidden;
  }
  .pp-sheet img {
    display: block;
    width: 100%;
    height: 100%;
  }
  .pp-pending {
    font: var(--text-small) / 1 var(--font-ui);
    color: var(--color-prose-placeholder);
  }
</style>
