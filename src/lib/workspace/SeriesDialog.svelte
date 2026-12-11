<script lang="ts">
  import { untrack } from "svelte";
  import { Button, Checkbox, Dialog, Field, Select } from "$lib/ui";
  import type { PenNameProfile, Series } from "./types";
  import { publishApi } from "./api";
  import {
    SERIES_LINE_DEFAULT,
    htmlToParagraphs,
    newSeries,
    optionalText,
    paragraphsToHtml,
    seriesBooksToText,
    textToSeriesBooks,
  } from "./model";

  let {
    series,
    profiles,
    penNameId,
    onClose,
    onSaved,
    onDeleted,
    onError,
  }: {
    /** `null` makes a new series. */
    series: Series | null;
    profiles: PenNameProfile[];
    /** The edition's pen name, the default for a new series. */
    penNameId: string | null;
    onClose: () => void;
    onSaved: (saved: Series, all: Series[]) => void;
    onDeleted: (all: Series[]) => void;
    onError: (message: string) => void;
  } = $props();

  const start = untrack(() => series);
  let open = $state(true);
  let name = $state(start?.name ?? "");
  let penName = $state(
    start ? (start.pen_name_profile_id ?? "") : (untrack(() => penNameId) ?? "")
  );
  let showLine = $state(start?.title_line !== "");
  let line = $state(start?.title_line ?? "");
  let books = $state(seriesBooksToText(start?.books ?? []));
  let newsletter = $state(htmlToParagraphs(start?.newsletter_html ?? null));
  let busy = $state(false);
  let nameError = $state("");

  const penOptions = $derived([
    { value: "", label: "No pen name" },
    ...profiles.map((p) => ({ value: p.id, label: p.pen_name })),
  ]);

  async function save() {
    if (!name.trim()) {
      nameError = "Enter the series name to continue.";
      return;
    }
    busy = true;
    const base = start ?? newSeries(name.trim(), null);
    const saved: Series = {
      ...base,
      name: name.trim(),
      pen_name_profile_id: penName || null,
      title_line: showLine ? optionalText(line) : "",
      newsletter_html: paragraphsToHtml(newsletter),
      books: textToSeriesBooks(books, base.books),
    };
    try {
      const all = await publishApi.saveSeries(saved);
      onSaved(all.find((s) => s.id === saved.id) ?? saved, all);
    } catch (error) {
      onError(`Couldn't save the series: ${error}`);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!start) return;
    busy = true;
    try {
      onDeleted(await publishApi.deleteSeries(start.id));
    } catch (error) {
      onError(`Couldn't delete the series: ${error}`);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  wide
  title={start ? "Edit series" : "New series"}
  subtitle="A series is shared by every book on this computer. Each book in it adds itself to the list when it's opened."
  {onClose}
>
  <div class="sr-form">
    <Field
      label="Series name"
      required
      value={name}
      error={nameError}
      onChange={(v) => {
        name = v;
        nameError = "";
      }}
    />
    <Select
      label="Pen name"
      value={penName}
      options={penOptions}
      helper="The series' books appear on this pen name's Also by page, in reading order."
      onChange={(v) => (penName = v)}
    />
    <Checkbox
      label="Series line on the title page"
      checked={showLine}
      onChange={(v) => (showLine = v)}
    />
    {#if showLine}
      <Field
        label="Title page line"
        value={line}
        placeholder={SERIES_LINE_DEFAULT}
        helper={"Use {series} and {number}. Leave empty for the line shown."}
        onChange={(v) => (line = v)}
      />
    {/if}
    <Field
      label="Books in the series"
      multiline
      value={books}
      helper="One book per line: Title | Number | Store link. Books made in this app add themselves; type in any others, such as earlier books."
      onChange={(v) => (books = v)}
    />
    <Field
      label="Newsletter text"
      multiline
      value={newsletter}
      helper="For the Newsletter page of every book in the series that has no text of its own. Separate paragraphs with a blank line."
      onChange={(v) => (newsletter = v)}
    />
  </div>
  {#snippet footer()}
    {#if start}
      <Button variant="danger" disabled={busy} onclick={remove}>Delete series</Button>
    {/if}
    <span class="sr-spacer"></span>
    <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
    <Button {busy} onclick={save}>Save series</Button>
  {/snippet}
</Dialog>

<style>
  .sr-form {
    display: grid;
    gap: var(--space-s);
  }
  .sr-spacer {
    flex: 1;
  }
</style>
