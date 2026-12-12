<script lang="ts">
  import { Button, Checkbox, Field, Select } from "$lib/ui";
  import { open } from "@tauri-apps/plugin-dialog";
  import type { BookSeries, EbookSettings, Edition, PenNameProfile, Series, Store } from "./types";
  import type { FoundPicture } from "$lib/api/types";
  import { publishApi } from "./api";
  import {
    STORES,
    ebookSettings,
    fileNameOf,
    isPrint,
    optionalText,
    parseSubjects,
    storeInfo,
  } from "./model";
  import PenNameDialog from "./PenNameDialog.svelte";
  import SeriesDialog from "./SeriesDialog.svelte";

  let {
    edition,
    profiles,
    bookTitle,
    coverPicture = null,
    printEditions = [],
    series = [],
    bookSeries = { series_id: null, series_number: null },
    onChange,
    onProfilesChanged,
    onSeriesChanged = () => {},
    onError,
  }: {
    edition: Edition;
    profiles: PenNameProfile[];
    bookTitle: string;
    /** The cover picture the manuscript opens with, used when no cover is chosen. */
    coverPicture?: FoundPicture | null;
    /** The book's print editions, for an ebook's print page numbers. */
    printEditions?: Edition[];
    /** Every series in the book file, and the book's place in one. */
    series?: Series[];
    bookSeries?: BookSeries;
    onChange: (patch: Partial<Edition>) => void;
    onSeriesChanged?: (series: Series[], bookSeries: BookSeries) => void;
    onProfilesChanged: (profiles: PenNameProfile[], selectId?: string | null) => void;
    onError: (message: string) => void;
  } = $props();

  let dialogOpen = $state(false);
  let editing = $state<PenNameProfile | null>(null);

  const profileOptions = $derived([
    { value: "", label: "No pen-name profile" },
    ...profiles.map((p) => ({
      value: p.id,
      label: p.imprint ? `${p.pen_name} (${p.imprint})` : p.pen_name,
    })),
  ]);
  const current = $derived(profiles.find((p) => p.id === edition.pen_name_profile_id) ?? null);

  let seriesDialog = $state(false);
  let editingSeries = $state<Series | null>(null);
  let number = $state<string | null>(null);
  let saves = 0;
  const seriesOptions = $derived([
    { value: "", label: "Not in a series" },
    ...series.map((s) => ({ value: s.id, label: s.name })),
  ]);
  const currentSeries = $derived(series.find((s) => s.id === bookSeries.series_id) ?? null);
  const shownNumber = $derived(number ?? bookSeries.series_number ?? "");

  /** Put the book in a series. Only the latest of overlapping saves is kept. */
  async function joinSeries(value: BookSeries) {
    const mine = ++saves;
    try {
      const all = await publishApi.setBookSeries(value);
      if (mine === saves) {
        number = null;
        onSeriesChanged(all, value);
      }
    } catch (error) {
      onError(`Couldn't change the book's series: ${error}`);
    }
  }

  function setNumber(value: string) {
    number = value;
    void joinSeries({ series_id: bookSeries.series_id, series_number: optionalText(value) });
  }

  function openSeries(s: Series | null) {
    editingSeries = s;
    seriesDialog = true;
  }

  function text(key: "title" | "subtitle" | "isbn") {
    return (value: string) => onChange({ [key]: optionalText(value) });
  }

  const ebook = $derived(ebookSettings(edition));
  const pageSourceOptions = $derived([
    { value: "", label: "None" },
    ...printEditions.map((e) => ({ value: e.id, label: e.name })),
  ]);

  function setEbook(patch: Partial<EbookSettings>) {
    onChange({ settings: { ...edition.settings, ebook: { ...ebook, ...patch } } });
  }

  function setLanguage(value: string) {
    onChange({ settings: { ...edition.settings, language: value.trim() || null } });
  }

  async function chooseCover() {
    try {
      const picked = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Cover image", extensions: ["jpg", "jpeg", "png"] }],
      });
      if (typeof picked === "string") setEbook({ cover_image_path: picked });
    } catch (error) {
      onError(`Couldn't choose the cover: ${error}`);
    }
  }

  function openDialog(profile: PenNameProfile | null) {
    editing = profile;
    dialogOpen = true;
  }
</script>

<div class="pw-group">
  <Select
    label="Pen-name profile"
    value={edition.pen_name_profile_id ?? ""}
    options={profileOptions}
    helper="Fills the author line, copyright page, Also by list and author bio."
    onChange={(value) => onChange({ pen_name_profile_id: value || null })}
  />
  <div class="pw-row">
    {#if current}
      <Button variant="secondary" onclick={() => openDialog(current)}>Edit profile</Button>
    {/if}
    <Button variant="ghost" onclick={() => openDialog(null)}>New profile</Button>
  </div>
</div>

<div class="pw-group">
  <h4 class="pw-label">Title and series</h4>
  <Field
    label="Title"
    value={edition.title ?? ""}
    placeholder={bookTitle}
    helper="Leave empty to use the book's title."
    onChange={text("title")}
  />
  <Field label="Subtitle" value={edition.subtitle ?? ""} onChange={text("subtitle")} />
  <div class="pw-pair">
    <Select
      label="Series"
      value={bookSeries.series_id ?? ""}
      options={seriesOptions}
      onChange={(id) =>
        void joinSeries({ series_id: id || null, series_number: optionalText(shownNumber) })}
    />
    <Field
      label="Number in series"
      value={shownNumber}
      disabled={!bookSeries.series_id}
      onChange={setNumber}
    />
  </div>
  <p class="ws-help">
    Shared by every edition of this book. The series fills the title page line, the Also in this
    series page and the ebook's series details.
  </p>
  <div class="pw-row">
    {#if currentSeries}
      <Button variant="secondary" onclick={() => openSeries(currentSeries)}>Edit series</Button>
    {/if}
    <Button variant="ghost" onclick={() => openSeries(null)}>New series</Button>
  </div>
</div>

<div class="pw-group">
  <Field
    label="ISBN"
    value={edition.isbn ?? ""}
    helper={isPrint(edition.kind)
      ? "Each edition needs its own ISBN. It goes on the copyright page."
      : "Optional for ebooks: KDP and Draft2Digital don't need one. It goes on the copyright page and identifies the EPUB."}
    onChange={text("isbn")}
  />
  <Field
    label="Language"
    value={edition.settings.language ?? ""}
    placeholder="en"
    helper="A language code such as en, en-GB or sv. It sets hyphenation and tells e-readers which dictionary to use."
    onChange={setLanguage}
  />
</div>

{#if !isPrint(edition.kind)}
  <div class="pw-group">
    <Select
      label="Tuned for"
      value={ebook.store ?? "generic"}
      options={STORES.map((s) => ({ value: s.value, label: s.label }))}
      helper={storeInfo(ebook.store).help}
      onChange={(value) => setEbook({ store: value as Store })}
    />
    <Select
      label="Print page numbers from"
      value={ebook.page_numbers_from ?? ""}
      options={pageSourceOptions}
      helper={printEditions.length
        ? "Readers can match pages with this print edition (Apple Books shows them). Added when you export."
        : "Add a print edition to put its page numbers in the EPUB."}
      onChange={(value) => setEbook({ page_numbers_from: value || null })}
    />
    <Checkbox
      label="Also save a Kobo sideload copy (.kepub.epub)"
      checked={ebook.kobo_copy ?? false}
      helper="For copying straight onto a Kobo reader. Upload the ordinary .epub to the Kobo store."
      onChange={(checked) => setEbook({ kobo_copy: checked })}
    />
  </div>

  <div class="pw-group">
    <h4 class="pw-label">Cover</h4>
    <p class="ws-help">
      {#if ebook.cover_image_path}<code class="pw-path">{fileNameOf(ebook.cover_image_path)}</code
        >{:else if coverPicture}<span data-testid="ebook-manuscript-cover"
          >The cover picture from the manuscript ({coverPicture.name}, {coverPicture.width_px} × {coverPicture.height_px}
          px). Choose another to use a different one.</span
        >{:else}No cover yet. A JPEG about 1600 × 2560 px suits every store.{/if}
    </p>
    <div class="pw-row">
      <Button variant="secondary" onclick={chooseCover}
        >{ebook.cover_image_path ? "Choose another…" : "Choose cover…"}</Button
      >
      {#if ebook.cover_image_path}
        <Button variant="ghost" onclick={() => setEbook({ cover_image_path: null })}>Remove</Button>
      {/if}
    </div>
  </div>

  <div class="pw-group">
    <h4 class="pw-label">Store listing</h4>
    <Field
      label="Description"
      multiline
      value={ebook.description ?? ""}
      helper="Plain text. Goes in the EPUB's metadata; stores still ask for it on upload."
      onChange={(v) => setEbook({ description: optionalText(v) })}
    />
    <Field
      label="Subjects"
      multiline
      value={ebook.subjects.join("\n")}
      helper="One per line, e.g. a BISAC heading such as FICTION / Fantasy / Cozy."
      onChange={(v) => setEbook({ subjects: parseSubjects(v) })}
    />
    <Field
      label="Rights"
      value={ebook.rights ?? ""}
      placeholder="Copyright © year pen name. All rights reserved."
      onChange={(v) => setEbook({ rights: optionalText(v) })}
    />
    <Field
      label="Accessibility summary"
      multiline
      value={ebook.accessibility_summary ?? ""}
      helper="Leave empty for a summary written from the book's features (headings, contents, image descriptions)."
      onChange={(v) => setEbook({ accessibility_summary: optionalText(v) })}
    />
  </div>
{/if}

{#if dialogOpen}
  <PenNameDialog
    profile={editing}
    onClose={() => (dialogOpen = false)}
    onSaved={(saved, all) => {
      dialogOpen = false;
      onProfilesChanged(all, saved.id);
    }}
    onDeleted={(all) => {
      dialogOpen = false;
      onProfilesChanged(all, null);
    }}
    {onError}
  />
{/if}

{#if seriesDialog}
  <SeriesDialog
    series={editingSeries}
    {profiles}
    penNameId={edition.pen_name_profile_id}
    onClose={() => (seriesDialog = false)}
    onSaved={(saved, all) => {
      seriesDialog = false;
      if (editingSeries) {
        onSeriesChanged(all, bookSeries);
      } else {
        void joinSeries({ series_id: saved.id, series_number: optionalText(shownNumber) });
      }
    }}
    onDeleted={(all) => {
      seriesDialog = false;
      onSeriesChanged(all, { series_id: null, series_number: null });
    }}
    {onError}
  />
{/if}

<style>
  .pw-path {
    font: var(--text-small) / 1.5 var(--font-mono);
    overflow-wrap: anywhere;
    color: var(--color-text);
  }
</style>
