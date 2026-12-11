<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { Badge, Button } from "$lib/ui";
  import type { PreflightIssue, PreviewPage, PrintPreview } from "./types";
  import { publishApi } from "./api";
  import { PreviewLoader, type LoaderState } from "./previewLoader";
  import {
    fixLabel,
    pageMarkers,
    problemPages,
    spreads,
    stepProblem,
    type MarkerFilter,
  } from "./model";

  let {
    editionId,
    revision,
    onFacts,
    issues = [],
    focus = null,
    onFix,
  }: {
    editionId: string;
    /** Bumped after every saved change that can move the layout. */
    revision: number;
    onFacts: (facts: PrintPreview | null, error: string | null) => void;
    /** Preflight issues to mark on their pages. */
    issues?: PreflightIssue[];
    /** An issue to show, from the preflight list; a new object each time. */
    focus?: { issue: PreflightIssue } | null;
    /** Apply an issue's print-flag fix. */
    onFix?: (issue: PreflightIssue) => void;
  } = $props();

  let filter = $state<MarkerFilter>("all");
  let selected = $state<PreflightIssue | null>(null);
  let current = $state<number | null>(null);
  let desk = $state<HTMLElement | null>(null);

  const markers = $derived(pageMarkers(issues, filter));
  const pages = $derived(problemPages(markers));
  // After a new layout, keep the selection only while that issue still stands.
  const live = $derived(
    selected &&
      (issues.find(
        (i) =>
          i.code === selected!.code && i.page === selected!.page && i.message === selected!.message
      ) ??
        null)
  );

  /** Scroll a page into view and remember it for next / previous. */
  function show(page: number) {
    current = page;
    loader.want([page]);
    const el = desk?.querySelector(`[data-page="${page}"]`) as HTMLElement | null;
    el?.scrollIntoView?.({ block: "center", behavior: "smooth" });
  }

  function step(direction: 1 | -1) {
    const page = stepProblem(pages, current, direction);
    if (page === null) return;
    selected = markers.get(page)?.[0] ?? null;
    show(page);
  }

  $effect(() => {
    const f = focus;
    if (!f || f.issue.page === null) return;
    const page = f.issue.page;
    untrack(() => {
      selected = f.issue;
      if (filter === "off") filter = "all";
      show(page);
    });
  });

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
      class:pp-current={current === page}
      style:width={`${sheetWidth}px`}
      style:height={`${sheetHeight}px`}
      data-page={page}
      use:watch={page}
    >
      {#if image}
        <img src={image.dataUrl} alt={`Page ${page}`} width={sheetWidth} height={sheetHeight} />
      {:else}
        <span class="pp-pending" aria-hidden="true">{page}</span>
      {/if}
      {#each markers.get(page) ?? [] as issue, i (i)}
        <button
          type="button"
          class="pp-mark"
          class:pp-mark-error={issue.severity === "error"}
          class:pp-mark-selected={live === issue}
          style:top={`${(issue.at ?? 0.03) * 100}%`}
          title={issue.message}
          aria-label={`${issue.severity === "error" ? "Error" : "Warning"} on page ${page}: ${issue.message}`}
          onclick={() => {
            selected = issue;
            current = page;
          }}><span aria-hidden="true">{issue.severity === "error" ? "!" : "?"}</span></button
        >
      {/each}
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

  {#if count && issues.some((i) => i.page !== null)}
    <div class="pp-tools pp-review" data-testid="page-review">
      <div class="ws-segment-track" role="group" aria-label="Problem markers">
        {#each [["all", "All"], ["errors", "Errors"], ["off", "Off"]] as [value, label] (value)}
          <button
            type="button"
            class="ws-segment"
            class:ws-selected={filter === value}
            aria-pressed={filter === value}
            onclick={() => (filter = value as MarkerFilter)}>{label}</button
          >
        {/each}
      </div>
      <button type="button" class="ws-button" disabled={!pages.length} onclick={() => step(-1)}
        >‹ Previous problem</button
      >
      <button type="button" class="ws-button" disabled={!pages.length} onclick={() => step(1)}
        >Next problem ›</button
      >
      <span class="pp-status">
        {pages.length === 1 ? "1 page" : `${pages.length} pages`} with problems
      </span>
    </div>
    {#if live}
      <div class="pp-callout" role="status" data-testid="page-issue">
        <Badge
          label={live.severity === "error" ? "Error" : "Warning"}
          tone={live.severity === "error" ? "error" : "warning"}
        />
        <span>{live.message}</span>
        {#if live.fix && onFix}
          <Button variant="secondary" onclick={() => onFix(live!)}>{fixLabel(live.fix)}</Button>
        {/if}
        <button
          type="button"
          class="ws-button ws-icon-button"
          aria-label="Close"
          onclick={() => (selected = null)}><span aria-hidden="true">×</span></button
        >
      </div>
    {/if}
  {/if}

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
      bind:this={desk}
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
  .pp-current {
    outline: 2px solid var(--color-accent);
    outline-offset: 4px;
  }
  .pp-review {
    padding-top: 0;
  }
  .pp-callout {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2xs) var(--space-s);
    margin: 0 var(--space-m) var(--space-s);
    padding: var(--space-2xs) var(--space-s);
    border-radius: var(--radius-m);
    background: var(--color-warning-soft);
    font: var(--text-small) / 1.5 var(--font-ui);
  }
  .pp-callout span {
    flex: 1 1 16em;
  }
  /* A marker: a line across the page at the spot, and a tab in the margin. */
  .pp-mark {
    position: absolute;
    left: 0;
    right: 0;
    height: 0;
    padding: 0;
    border: 0;
    border-top: 2px solid var(--color-warning);
    background: none;
    cursor: pointer;
    opacity: 0.8;
  }
  .pp-mark span {
    position: absolute;
    right: 4px;
    top: -11px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--color-warning);
    color: var(--color-on-accent);
    font: 600 var(--text-small) / 1 var(--font-ui);
  }
  .pp-mark-error {
    border-top-color: var(--color-danger);
  }
  .pp-mark-error span {
    background: var(--color-danger);
  }
  .pp-mark-selected,
  .pp-mark:hover {
    opacity: 1;
    border-top-width: 3px;
  }
  .pp-pending {
    font: var(--text-small) / 1 var(--font-ui);
    color: var(--color-prose-placeholder);
  }
</style>
