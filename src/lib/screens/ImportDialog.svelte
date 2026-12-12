<script lang="ts">
  import { Button, Checkbox, Dialog, Notice, Select, StatGroup } from "$lib/ui";
  import type { AppState } from "$lib/app.svelte";
  import {
    SECTION_ROLE_OPTIONS,
    baseName,
    bookApi,
    droppedNotes,
    manuscriptKind,
    sectionRoleName,
  } from "$lib/api/book";
  import type {
    CoverPicture,
    HeadingRole,
    ImportOptions,
    ImportPreview,
    SectionRole,
  } from "$lib/api/types";

  let { app }: { app: AppState } = $props();

  const ROLE_OPTIONS: { value: HeadingRole; label: string }[] = [
    { value: "book_title", label: "Book title" },
    { value: "part", label: "Part" },
    { value: "chapter", label: "Chapter" },
    { value: "scene", label: "Scene title" },
    { value: "text", label: "Keep as a subheading in the text" },
  ];

  const BLANK_OPTIONS = [
    { value: "0", label: "No, empty lines are just spacing" },
    { value: "1", label: "Yes, one empty line or more" },
    { value: "2", label: "Yes, two empty lines or more" },
  ];

  const COVER_OPTIONS: { value: CoverPicture; label: string }[] = [
    { value: "title_page", label: "The title page" },
    { value: "cover", label: "The book's cover" },
    { value: "page", label: "A picture page inside the book" },
    { value: "skip", label: "Leave it out" },
  ];

  const TITLES = {
    docx: "New book from a Word document",
    markdown: "New book from Markdown",
    scrivener: "New book from a Scrivener project",
    epub: "New book from an EPUB",
  };

  let open = $state(false);
  let path = $state<string | null>(null);
  let preview = $state<ImportPreview | null>(null);
  let options = $state<ImportOptions | null>(null);
  let loading = $state(false);
  let creating = $state(false);
  let error = $state("");
  let request = 0;

  const kind = $derived(path ? manuscriptKind(path) : "docx");
  const notes = $derived(preview ? droppedNotes(preview) : []);
  const blankHelper = $derived.by(() => {
    if (!preview) return "";
    const { single_blank_runs: one, multi_blank_runs: many } = preview;
    const s = (n: number) => (n === 1 ? "" : "s");
    if (kind === "markdown") {
      if (one + many === 0)
        return "Paragraphs are separated by one empty line, as usual in Markdown.";
      return `Besides the usual empty line between paragraphs, found ${one} extra empty line${s(one)} and ${many} run${s(many)} of two or more.`;
    }
    if (one + many === 0) return "The file has no empty lines between paragraphs.";
    return `Found ${one} single empty line${s(one)} and ${many} run${s(many)} of two or more between paragraphs.`;
  });

  $effect(() => {
    const next = app.importPath;
    if (next === path) return;
    path = next;
    preview = null;
    options = null;
    error = "";
    open = next !== null;
    if (next) void load(next, null);
  });

  async function load(file: string, next: ImportOptions | null) {
    const mine = ++request;
    loading = true;
    try {
      const result = await bookApi.previewImport(file, next);
      if (mine !== request) return;
      preview = result;
      options = result.options;
      error = "";
    } catch (e) {
      if (mine !== request) return;
      error = String(e);
    } finally {
      if (mine === request) loading = false;
    }
  }

  function change(update: Partial<ImportOptions>) {
    if (!path || !options) return;
    const next = { ...options, ...update };
    options = next;
    void load(path, next);
  }

  /** The matter pages found, by name, for the summary line. */
  const matterNames = $derived(
    preview
      ? preview.sections
          .filter((s) => !s.is_part && s.role !== "chapter" && s.role !== "skip")
          .map((s) => sectionRoleName(s.role))
      : []
  );

  function setSectionRole(key: string, role: string) {
    if (!options) return;
    change({ section_roles: { ...options.section_roles, [key]: role as SectionRole } });
  }

  function setRole(level: number, role: string) {
    if (!options) return;
    change({ heading_roles: { ...options.heading_roles, [level]: role as HeadingRole } });
  }

  async function create() {
    if (!preview) return;
    creating = true;
    try {
      // Scrivener follows its binder, so it takes no options.
      await app.createBook(kind === "scrivener" ? null : options, preview.book_title);
    } catch (e) {
      error = `Couldn't make the book: ${e}`;
    } finally {
      creating = false;
    }
  }

  function levelHelper(count: number, examples: string[]) {
    const shown = examples.map((e) => `“${e}”`).join(", ");
    return `${count} found${shown ? `, such as ${shown}` : ""}.`;
  }

  const COVER_HELP: Record<CoverPicture, string> = {
    title_page:
      "It takes the place of the text title page, in print and in the ebook, as many ebooks show a black and white title page after the colour cover.",
    cover:
      "Every edition uses it as its cover until you choose another: the ebook's cover and the print cover's front. Printers take the cover as its own file, so it isn't printed as a page.",
    page: "It gets a page of its own at the very front of the book.",
    skip: "It isn't kept.",
  };

  function coverHelper(
    picture: { name: string; width_px: number; height_px: number },
    choice: CoverPicture
  ) {
    return `${picture.name}, ${picture.width_px} × ${picture.height_px} px. ${COVER_HELP[choice]}`;
  }

  const s = (n: number) => (n === 1 ? "" : "s");
</script>

<Dialog
  bind:open
  wide
  title={TITLES[kind]}
  subtitle={path ? `${baseName(path)}. Check how it maps to your book.` : ""}
  onClose={() => app.cancelImport()}
>
  <div class="flex flex-col gap-4" data-testid="import-preview">
    {#if error}
      <Notice tone="error" title="Something went wrong" message={error} />
    {/if}
    {#if !preview && loading}
      <p class="text-sm text-ink-muted">Reading the manuscript…</p>
    {/if}
    {#if preview && options}
      <StatGroup
        items={[
          { label: "Parts", value: preview.part_count },
          { label: "Chapters", value: preview.chapter_count },
          { label: "Scenes", value: preview.scene_count },
          { label: "Words", value: preview.word_count },
        ]}
      />
      <p class="text-sm text-ink-muted" data-testid="import-summary">
        This manuscript has {preview.chapter_count} chapter{s(preview.chapter_count)} and {preview.scene_count}
        scene{s(preview.scene_count)}. The book will be called “{preview.book_title}”.
      </p>
      {#if matterNames.length > 0}
        <p class="text-sm text-ink-muted" data-testid="import-matter">
          Found {matterNames.length} front and back page{s(matterNames.length)} ({matterNames.join(
            ", "
          )}). They become the book's matter pages, not chapters. Check each section below and
          change any guess that's wrong.
        </p>
      {/if}

      {#if kind === "scrivener"}
        <p class="text-sm text-ink-muted">
          Only the Draft folder is read. Folders that hold folders become parts, other folders
          become chapters, and documents become scenes.
        </p>
      {:else}
        <div class="grid gap-4 sm:grid-cols-2">
          {#each preview.levels as level (level.level)}
            <Select
              label={level.label}
              value={options.heading_roles[level.level] ?? level.role}
              options={ROLE_OPTIONS}
              helper={levelHelper(level.count, level.examples)}
              disabled={creating}
              onChange={(v) => setRole(level.level, v)}
            />
          {/each}
          <Select
            label="Do empty lines mark scene breaks?"
            value={String(options.blank_line_break)}
            options={BLANK_OPTIONS}
            helper={blankHelper}
            disabled={creating}
            onChange={(v) => change({ blank_line_break: Number(v) })}
          />
        </div>
        <p class="text-sm text-ink-muted">
          {kind === "epub"
            ? "Section breaks, ornaments and lines such as *** always start a new scene."
            : "Lines such as ***, # and ⁂ always start a new scene."}
        </p>
        {#if preview.cover_picture}
          <Select
            label="The picture on the first page"
            value={options.cover_picture ?? "title_page"}
            options={COVER_OPTIONS}
            helper={coverHelper(preview.cover_picture, options.cover_picture ?? "title_page")}
            disabled={creating}
            onChange={(v) => change({ cover_picture: v as CoverPicture })}
          />
        {/if}
        {#if preview.front_matter_paragraphs > 0}
          <Checkbox
            label="Keep the text before the first chapter"
            checked={options.keep_front_matter}
            disabled={creating}
            helper={`${preview.front_matter_paragraphs} paragraph${s(preview.front_matter_paragraphs)} (${preview.front_matter_words} words), such as a title page or dedication. Arnora Publish builds front matter for each edition, so this is usually left off.`}
            onChange={(v) => change({ keep_front_matter: v })}
          />
        {/if}
      {/if}

      {#if notes.length > 0}
        <ul class="list-disc pl-5 text-sm text-ink-muted" aria-label="What the import leaves out">
          {#each notes as note (note)}<li>{note}</li>{/each}
        </ul>
      {/if}

      <ol
        class="max-h-80 overflow-y-auto border-y border-rule text-sm"
        aria-label="Sections to import"
      >
        {#each preview.sections as section, i (i)}
          <li
            class="flex items-center justify-between gap-3 py-1 {section.is_part
              ? 'font-semibold'
              : 'pl-5'}"
          >
            <span class="min-w-0">
              <span class={section.role === "skip" ? "text-ink-muted line-through" : ""}
                >{section.title}</span
              >
              {#if !section.is_part}
                <span class="whitespace-nowrap text-ink-muted">
                  · {section.role === "chapter"
                    ? `${section.scene_count} scene${s(section.scene_count)}, `
                    : ""}{section.word_count.toLocaleString()} words</span
                >
              {/if}
            </span>
            {#if !section.is_part && kind !== "scrivener"}
              <div class="w-56 shrink-0">
                <Select
                  label={`What “${section.title}” becomes`}
                  hideLabel
                  value={section.role}
                  options={SECTION_ROLE_OPTIONS}
                  disabled={creating}
                  onChange={(v) => setSectionRole(section.key, v)}
                />
              </div>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="ghost" disabled={creating} onclick={() => app.cancelImport()}>Cancel</Button>
    <Button
      busy={creating}
      disabled={!preview || loading || preview.chapter_count === 0}
      onclick={create}
    >
      Make the book…
    </Button>
  {/snippet}
</Dialog>
