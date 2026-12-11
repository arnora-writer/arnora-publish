<script lang="ts">
  import { Button, Checkbox, Field, Select } from "$lib/ui";
  import { open } from "@tauri-apps/plugin-dialog";
  import type { EbookSettings, Edition, PenNameProfile, Store } from "./types";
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

  let {
    edition,
    profiles,
    bookTitle,
    printEditions = [],
    onChange,
    onProfilesChanged,
    onError,
  }: {
    edition: Edition;
    profiles: PenNameProfile[];
    bookTitle: string;
    /** The book's print editions, for an ebook's print page numbers. */
    printEditions?: Edition[];
    onChange: (patch: Partial<Edition>) => void;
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

  function text(key: "title" | "subtitle" | "series_name" | "series_number" | "isbn") {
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
    <Field label="Series" value={edition.series_name ?? ""} onChange={text("series_name")} />
    <Field
      label="Number in series"
      value={edition.series_number ?? ""}
      onChange={text("series_number")}
    />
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

<style>
  .pw-path {
    font: var(--text-small) / 1.5 var(--font-mono);
    overflow-wrap: anywhere;
    color: var(--color-text);
  }
</style>
