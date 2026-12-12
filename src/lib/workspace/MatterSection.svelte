<script lang="ts">
  import { onDestroy } from "svelte";
  import { Button, Checkbox, Field, Select, SegmentedControl } from "$lib/ui";
  import MatterTextBox from "./MatterTextBox.svelte";
  import type { Edition, MatterItem, MatterKind, Placement } from "./types";
  import { publishApi } from "./api";
  import {
    MATTER_KINDS,
    debounce,
    inEdition,
    matterIn,
    matterInfo,
    matterLabel,
    missingStandard,
    moveId,
    optionalText,
    standardOrder,
    toggleEdition,
  } from "./model";

  let {
    bookId,
    edition,
    editions,
    matter,
    onMatterChanged,
    onError,
  }: {
    bookId: string;
    edition: Edition;
    editions: Edition[];
    matter: MatterItem[];
    onMatterChanged: (items: MatterItem[], saved?: boolean) => void;
    onError: (message: string) => void;
  } = $props();

  let selectedId = $state<string | null>(null);
  let busy = $state(false);
  let dragging = $state<string | null>(null);
  const selected = $derived(matter.find((m) => m.id === selectedId) ?? null);
  const allIds = $derived(editions.map((e) => e.id));

  const groups = $derived([
    { placement: "front" as Placement, label: "Front matter", items: matterIn(matter, "front") },
    { placement: "back" as Placement, label: "Back matter", items: matterIn(matter, "back") },
  ]);

  async function reload() {
    onMatterChanged(await publishApi.listMatterItems(bookId), true);
  }

  async function add(kind: MatterKind) {
    busy = true;
    try {
      const item = await publishApi.createMatterItem(bookId, kind);
      await reload();
      selectedId = item.id;
    } catch (error) {
      onError(`Couldn't add the page: ${error}`);
    } finally {
      busy = false;
    }
  }

  const missing = $derived(missingStandard(matter));

  /** Add the standard pages the book lacks, then put every page in reading order. */
  async function addStandard() {
    busy = true;
    try {
      const had = matter.length > 0;
      for (const { kind, placement } of missingStandard(matter)) {
        await publishApi.createMatterItem(bookId, kind, placement);
      }
      if (had) {
        const items = await publishApi.listMatterItems(bookId);
        for (const placement of ["front", "back"] as Placement[]) {
          await publishApi.reorderMatterItems(bookId, placement, standardOrder(items, placement));
        }
      }
      await reload();
    } catch (error) {
      onError(`Couldn't add the standard pages: ${error}`);
    } finally {
      busy = false;
    }
  }

  async function move(placement: Placement, id: string, toIndex: number) {
    const ids = matterIn(matter, placement).map((m) => m.id);
    const next = moveId(ids, id, toIndex);
    if (next.join() === ids.join()) return;
    // Show the new order at once; the reload confirms it.
    onMatterChanged(
      matter.map((m) => (m.placement === placement ? { ...m, position: next.indexOf(m.id) } : m))
    );
    try {
      await publishApi.reorderMatterItems(bookId, placement, next);
      await reload();
    } catch (error) {
      onError(`Couldn't reorder the pages: ${error}`);
    }
  }

  // Edits apply locally at once and save after a pause, so typing stays smooth.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- a save queue, not UI state
  const pending = new Map<string, MatterItem>();
  const flushSaves = debounce(async () => {
    const items = [...pending.values()];
    pending.clear();
    try {
      for (const item of items) await publishApi.updateMatterItem(item);
      await reload();
    } catch (error) {
      onError(`Couldn't save the page: ${error}`);
    }
  }, 600);
  onDestroy(() => flushSaves.flush());

  function edit(item: MatterItem, patch: Partial<MatterItem>, immediate = false) {
    const next = { ...item, ...patch };
    pending.set(item.id, next);
    onMatterChanged(matter.map((m) => (m.id === item.id ? next : m)));
    flushSaves();
    if (immediate) flushSaves.flush();
  }

  async function remove(item: MatterItem) {
    pending.delete(item.id);
    try {
      await publishApi.deleteMatterItem(item.id);
      if (selectedId === item.id) selectedId = null;
      await reload();
    } catch (error) {
      onError(`Couldn't delete the page: ${error}`);
    }
  }

  function drop(placement: Placement, index: number) {
    const id = dragging;
    dragging = null;
    if (!id) return;
    const item = matter.find((m) => m.id === id);
    if (!item) return;
    if (item.placement !== placement) {
      edit(item, { placement }, true);
      return;
    }
    void move(placement, id, index);
  }

  const addOptions = [
    { value: "", label: "Add a page…" },
    ...MATTER_KINDS.map((k) => ({ value: k.kind, label: k.label })),
  ];
</script>

<div class="pw-group">
  <div class="pw-row">
    <Select
      label="Add page"
      value=""
      options={addOptions}
      disabled={busy}
      onChange={(kind) => kind && void add(kind as MatterKind)}
    />
  </div>
  {#if !matter.length}
    <p class="ws-help">No front or back matter yet.</p>
    <div>
      <Button variant="secondary" {busy} onclick={addStandard}>Add the standard pages</Button>
    </div>
    <p class="ws-help">
      Half title, Also by, title page, copyright, dedication and contents up front; acknowledgments,
      about the author and newsletter at the back.
    </p>
  {:else if missing.length}
    <div>
      <Button variant="secondary" {busy} onclick={addStandard}
        >Add the missing standard pages</Button
      >
    </div>
    <p class="ws-help">
      Adds {missing.map((m) => matterInfo(m.kind).label.toLowerCase()).join(", ")} and puts the pages
      in the usual order.
    </p>
  {/if}
</div>

{#each groups as group (group.placement)}
  {#if group.items.length}
    <div class="pw-group">
      <h4 class="pw-label">{group.label}</h4>
      <ol
        class="mt-list"
        aria-label={group.label}
        ondragover={(e) => e.preventDefault()}
        ondrop={(e) => {
          e.preventDefault();
          drop(group.placement, group.items.length);
        }}
      >
        {#each group.items as item, index (item.id)}
          <li
            class="mt-row"
            class:mt-selected={item.id === selectedId}
            class:mt-dragging={dragging === item.id}
            class:mt-hidden={!inEdition(item, edition.id)}
            draggable="true"
            ondragstart={(e) => {
              dragging = item.id;
              e.dataTransfer?.setData("text/plain", item.id);
            }}
            ondragend={() => (dragging = null)}
            ondragover={(e) => e.preventDefault()}
            ondrop={(e) => {
              e.preventDefault();
              e.stopPropagation();
              drop(group.placement, index);
            }}
          >
            <button
              type="button"
              class="mt-name"
              aria-pressed={item.id === selectedId}
              onclick={() => (selectedId = selectedId === item.id ? null : item.id)}
            >
              <span>{matterLabel(item)}</span>
              {#if !inEdition(item, edition.id)}<small>Not in {edition.name}</small>{/if}
            </button>
            <button
              type="button"
              class="ws-button ws-button--ghost ws-icon-button"
              aria-label={`Move ${matterLabel(item)} up`}
              disabled={index === 0}
              onclick={() => move(group.placement, item.id, index - 1)}
              ><span aria-hidden="true">↑</span></button
            >
            <button
              type="button"
              class="ws-button ws-button--ghost ws-icon-button"
              aria-label={`Move ${matterLabel(item)} down`}
              disabled={index === group.items.length - 1}
              onclick={() => move(group.placement, item.id, index + 1)}
              ><span aria-hidden="true">↓</span></button
            >
          </li>
        {/each}
      </ol>
    </div>
  {/if}
{/each}

{#if selected}
  {@const info = matterInfo(selected.kind)}
  <div class="pw-group" aria-label={`Edit ${matterLabel(selected)}`} role="group">
    <h4 class="pw-label">{matterLabel(selected)}</h4>
    <Field
      label="Heading"
      value={selected.title ?? ""}
      placeholder={info.label}
      helper="Leave empty for the usual heading, if the page has one."
      onChange={(v) => edit(selected, { title: optionalText(v) })}
    />
    <SegmentedControl
      label="Placement"
      value={selected.placement}
      options={[
        { value: "front", label: "Front" },
        { value: "back", label: "Back" },
      ]}
      onChange={(v) => edit(selected, { placement: v as Placement }, true)}
    />
    <fieldset class="mt-editions">
      <legend class="pw-label">Appears in</legend>
      {#each editions as e (e.id)}
        <Checkbox
          label={e.name}
          checked={inEdition(selected, e.id)}
          onChange={() => edit(selected, toggleEdition(selected, e.id, allIds), true)}
        />
      {/each}
    </fieldset>
    {#if info.generated}
      <p class="ws-help">
        This page is laid out for you from the book's title, author and chapters.
      </p>
    {:else}
      {#if info.fallback}<p class="ws-help">{info.fallback}</p>{/if}
      {#key selected.id}
        <div class="mt-editor">
          <MatterTextBox
            label={`${matterLabel(selected)} text`}
            html={selected.content_html}
            onChange={(html) => edit(selected, { content_html: html })}
          />
        </div>
      {/key}
    {/if}
    <div>
      <Button variant="danger" onclick={() => remove(selected)}>Delete page</Button>
    </div>
  </div>
{/if}

<style>
  .mt-list {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
    border-block: var(--border-hair);
  }
  .mt-row {
    display: flex;
    align-items: center;
    gap: var(--space-3xs);
    min-height: var(--control-target);
    padding-left: var(--space-3xs);
    background: var(--color-bg);
  }
  .mt-row + .mt-row {
    border-top: var(--border-hair);
  }
  .mt-selected {
    background: var(--color-surface-sunken);
  }
  .mt-dragging {
    outline: 2px dashed var(--color-accent-text);
    outline-offset: -2px;
  }
  .mt-row :global(.mt-grip) {
    flex: none;
    color: var(--color-text-muted);
    cursor: grab;
  }
  .mt-name {
    flex: 1;
    display: grid;
    min-width: 0;
    min-height: var(--control-target);
    padding: var(--space-2xs);
    border: 0;
    background: transparent;
    color: var(--color-text);
    text-align: left;
    cursor: pointer;
    font: var(--text-ui) / 1.4 var(--font-ui);
  }
  .mt-name small {
    font: var(--text-small) / 1.4 var(--font-ui);
    color: var(--color-text-muted);
  }
  .mt-hidden .mt-name > span {
    color: var(--color-text-muted);
  }
  .mt-name:focus-visible {
    outline: 2px solid var(--color-accent-text);
    outline-offset: -2px;
  }
  .mt-editions {
    display: grid;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .mt-editor {
    min-height: 220px;
    border: var(--border-hair);
    border-radius: var(--radius-m);
    overflow: hidden;
  }
</style>
