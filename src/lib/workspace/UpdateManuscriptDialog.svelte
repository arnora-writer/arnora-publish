<script lang="ts">
  import { open as openFile } from "@tauri-apps/plugin-dialog";
  import { Badge, Button, Dialog, Notice } from "$lib/ui";
  import { MANUSCRIPT_FILTERS, baseName, bookApi, updateSummary } from "$lib/api/book";
  import { matterInfo } from "./model";
  import type { BookInfo, ChapterChange, ManuscriptUpdate } from "$lib/api/types";

  let {
    open = $bindable(false),
    info,
    onUpdated,
    fromPath = null,
  }: {
    open?: boolean;
    info: BookInfo;
    onUpdated: (book: BookInfo) => void;
    /** A manuscript to read instead of the stored source (a dropped file). */
    fromPath?: string | null;
  } = $props();

  let update = $state<ManuscriptUpdate | null>(null);
  let sourcePath = $state<string | null>(null);
  let loading = $state(false);
  let applying = $state(false);
  let error = $state("");
  let done = $state("");

  $effect(() => {
    if (open) void check(fromPath);
  });

  async function check(path: string | null) {
    sourcePath = path;
    update = null;
    error = "";
    done = "";
    loading = true;
    try {
      update = await bookApi.previewUpdate(path);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function locate() {
    try {
      const picked = await openFile({
        title: "Where is the manuscript now?",
        multiple: false,
        directory: false,
        filters: MANUSCRIPT_FILTERS,
      });
      if (typeof picked === "string") await check(picked);
    } catch (e) {
      error = `Couldn't open the file picker: ${e}`;
    }
  }

  async function apply() {
    applying = true;
    try {
      const result = await bookApi.applyUpdate(sourcePath);
      onUpdated(result.book);
      done = updateSummary(result.update);
      update = null;
    } catch (e) {
      error = `Couldn't update the book: ${e}`;
    } finally {
      applying = false;
    }
  }

  const empty = $derived(
    update
      ? update.added + update.removed + update.changed + update.renamed === 0 &&
          !update.reordered &&
          !update.matter_added?.length
      : true
  );

  function badge(
    change: ChapterChange
  ): { label: string; tone: "success" | "warning" | "error" | "neutral" } | null {
    if (change.kind === "added") return { label: "New", tone: "success" };
    if (change.kind === "removed") return { label: "Removed", tone: "error" };
    if (change.kind === "changed") return { label: "Text changed", tone: "warning" };
    if (change.renamed_from) return { label: "Renamed", tone: "neutral" };
    return null;
  }

  function detail(change: ChapterChange): string {
    const bits: string[] = [];
    if (change.renamed_from) bits.push(`was “${change.renamed_from}”`);
    const n = (k: number, what: string) => `${k} scene${k === 1 ? "" : "s"} ${what}`;
    if (change.kind !== "removed") {
      if (change.scenes_changed) bits.push(n(change.scenes_changed, "changed"));
      if (change.scenes_added && change.kind !== "added")
        bits.push(n(change.scenes_added, "added"));
      if (change.scenes_removed) bits.push(n(change.scenes_removed, "removed"));
    }
    return bits.join(", ");
  }
</script>

<Dialog
  bind:open
  wide
  title="Update manuscript"
  subtitle={info.source
    ? `Re-read ${baseName(info.source.path)} and bring the book up to date.`
    : ""}
>
  <div class="flex flex-col gap-4" data-testid="update-manuscript">
    {#if error}
      <Notice tone="error" title="Something went wrong" message={error}>
        {#if error.includes("Couldn't find the manuscript")}
          <Button variant="secondary" class="mt-2" onclick={locate}>Find the manuscript…</Button>
        {/if}
      </Notice>
    {/if}
    {#if done}
      <Notice tone="success" title="Book updated" message={done} />
    {/if}
    {#if loading}
      <p class="text-sm text-ink-muted">Reading the manuscript…</p>
    {/if}
    {#if update}
      <p class="text-sm text-ink" data-testid="update-summary">{updateSummary(update)}</p>
      {#if !update.source_changed && empty}
        <p class="text-sm text-ink-muted">The manuscript hasn't changed since the last import.</p>
      {/if}
      <p class="text-sm text-ink-muted">
        Layout settings, editions, front and back matter and book details all stay as they are. A
        renamed or moved chapter keeps its settings.
      </p>
      {#if update.matter_added?.length}
        <p class="text-sm text-ink" data-testid="update-matter">
          The book has no front or back matter yet, so these pages from the manuscript are added:
          {update.matter_added.map((m) => m.title ?? matterInfo(m.kind).label).join(", ")}.
        </p>
      {/if}
      {#if update.flags_dropped > 0}
        <Notice
          tone="warning"
          title="Some chapter settings will go"
          message={`${update.flags_dropped} per-chapter or per-scene setting${update.flags_dropped === 1 ? "" : "s"} belong to chapters or scenes that are no longer in the manuscript.`}
        />
      {/if}
      {#if !empty}
        <ol class="max-h-72 overflow-y-auto border-y border-rule text-sm" aria-label="Changes">
          {#each update.chapters as change, i (i)}
            {@const b = badge(change)}
            <li
              class="flex items-center justify-between gap-3 py-1.5 {change.is_part
                ? 'font-semibold'
                : 'pl-5'} {change.kind === 'removed' ? 'text-ink-muted line-through' : ''}"
            >
              <span>
                {change.title}
                {#if detail(change)}<span class="ml-1 text-ink-muted no-underline"
                    >({detail(change)})</span
                  >{/if}
              </span>
              {#if b}<Badge label={b.label} tone={b.tone} />{/if}
            </li>
          {/each}
        </ol>
      {/if}
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="ghost" disabled={applying} onclick={() => (open = false)}
      >{done ? "Close" : "Cancel"}</Button
    >
    {#if !done}
      <Button busy={applying} disabled={!update || loading || empty} onclick={apply}
        >Update the book</Button
      >
    {/if}
  {/snippet}
</Dialog>
