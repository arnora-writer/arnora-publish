<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { Button, Field, Notice } from "$lib/ui";
  import { open as openDialog, save } from "@tauri-apps/plugin-dialog";
  import { dirName } from "$lib/api/book";
  import type { AppState } from "$lib/app.svelte";
  import type { BookInfo } from "$lib/api/types";
  import UpdateManuscriptDialog from "./UpdateManuscriptDialog.svelte";
  import ExportAllDialog from "./ExportAllDialog.svelte";
  import NarrationDialog from "./NarrationDialog.svelte";
  import "./workspace.css";
  import type {
    CoverPreview,
    CoverReport,
    CoverSpecReport,
    Edition,
    EditionKind,
    EpubReport,
    ExportAllReport,
    MatterItem,
    PenNameProfile,
    Series,
    BookSeries,
    PreflightIssue,
    Preset,
    PrintFlags,
    PrintKind,
    PrintPreview,
    PrintReport,
  } from "./types";
  import { publishApi } from "./api";
  import {
    EDITION_KINDS,
    applyFix,
    coverSummary,
    debounce,
    ebookIssues,
    errorCount,
    isPrint,
    kindInfo,
    uniqueEditionName,
  } from "./model";
  import BookSetupSection from "./BookSetupSection.svelte";
  import MatterSection from "./MatterSection.svelte";
  import DesignSection from "./DesignSection.svelte";
  import PageSection from "./PageSection.svelte";
  import CoverSection from "./CoverSection.svelte";
  import CoverPreviewPane from "./CoverPreviewPane.svelte";
  import PrintPreviewPane from "./PrintPreviewPane.svelte";
  import EbookPreviewPane from "./EbookPreviewPane.svelte";
  import { setFullScreen } from "$lib/fullScreen";
  import PreflightPanel from "./PreflightPanel.svelte";

  let { app, info }: { app: AppState; info: BookInfo } = $props();

  const bookId = $derived(info.book.id);
  const bookTitle = $derived(info.book.title);
  let updating = $state(false);
  let updateFrom = $state<string | null>(null);

  // Book actions asked for from the menu or a drop.
  $effect(() => {
    const request = app.workspaceRequest;
    if (!request) return;
    untrack(() => {
      app.workspaceRequest = null;
      if (request.kind === "exportAll") void exportAll();
      else if (request.kind === "narration") openNarration();
      else if (request.kind === "settings") openSettings();
      else if (request.kind === "close") close();
      else {
        updateFrom = request.path;
        updating = true;
      }
    });
  });

  type SectionId = "setup" | "matter" | "design" | "page" | "cover";
  const SECTIONS: { id: SectionId; label: string; description: string; printOnly?: boolean }[] = [
    { id: "setup", label: "Book setup", description: "Pen name, title, series, ISBN" },
    { id: "matter", label: "Matter", description: "Front and back pages, in order" },
    { id: "design", label: "Design", description: "Preset, fonts, chapter openers" },
    { id: "page", label: "Page", description: "Trim, paper, margins, text flow", printOnly: true },
    { id: "cover", label: "Cover", description: "Wraparound print cover", printOnly: true },
  ];

  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let editions = $state<Edition[]>([]);
  let presets = $state<Preset[]>([]);
  let profiles = $state<PenNameProfile[]>([]);
  let series = $state<Series[]>([]);
  let bookSeries = $state<BookSeries>({ series_id: null, series_number: null });
  let matter = $state<MatterItem[]>([]);
  let selectedId = $state<string | null>(null);
  let section = $state<SectionId>("setup");
  let message = $state<{ tone: "error" | "success"; text: string } | null>(null);
  let revision = $state(0);
  let saving = $state(false);
  let facts = $state<PrintPreview | null>(null);
  let previewError = $state<string | null>(null);
  let exporting = $state(false);
  let report = $state<PrintReport | null>(null);
  let epubReport = $state<EpubReport | null>(null);
  let ebookPreflight = $state<PreflightIssue[]>([]);
  let coverReport = $state<CoverSpecReport | null>(null);
  let coverPreview = $state<CoverPreview | null>(null);
  let coverError = $state<string | null>(null);
  let coverSaved = $state<CoverReport | null>(null);
  let pageFocus = $state<{ issue: PreflightIssue } | null>(null);
  let undoFlags = $state<PrintFlags | null>(null);
  let allReport = $state<ExportAllReport | null>(null);
  let showAll = $state(false);
  let showNarration = $state(false);
  let confirmDelete = $state(false);
  let adding = $state(false);

  const edition = $derived(editions.find((e) => e.id === selectedId) ?? editions[0] ?? null);
  const print = $derived(edition ? isPrint(edition.kind) : false);
  const sections = $derived(SECTIONS.filter((s) => print || !s.printOnly));
  const activeSection = $derived(sections.find((s) => s.id === section) ?? sections[0]);
  // The Cover section previews and exports the cover instead of the interior.
  const coverMode = $derived(print && activeSection.id === "cover");

  function fail(text: string) {
    message = { tone: "error", text };
  }

  async function load() {
    loading = true;
    loadError = null;
    try {
      const [e, p, pr, m, sr, bs] = await Promise.all([
        publishApi.listEditions(bookId),
        publishApi.listPresets(),
        publishApi.listPenNameProfiles(),
        publishApi.listMatterItems(bookId),
        publishApi.listSeries(),
        publishApi.getBookSeries(),
      ]);
      series = sr;
      bookSeries = bs;
      editions = e;
      presets = p;
      profiles = pr;
      matter = m;
      selectedId = e[0]?.id ?? null;
    } catch (error) {
      loadError = String(error);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
  });

  /** After Update manuscript: refresh the book and redraw the preview. */
  function manuscriptUpdated(next: BookInfo) {
    app.book = next;
    revision++;
  }

  // ---- Edition edits: apply at once, save after a pause ----

  let edits = 0;
  const saveEdition = debounce(async (id: string) => {
    const draft = editions.find((e) => e.id === id);
    if (!draft) return;
    const started = edits;
    saving = true;
    try {
      const stored = await publishApi.updateEdition($state.snapshot(draft) as Edition);
      // Keep what the writer typed while the save was in flight.
      if (edits === started) editions = editions.map((e) => (e.id === id ? stored : e));
      revision++;
    } catch (error) {
      fail(`Couldn't save ${draft.name}: ${error}`);
    } finally {
      saving = false;
    }
  }, 500);
  onDestroy(() => saveEdition.flush());

  function change(patch: Partial<Edition>) {
    if (!edition) return;
    const id = edition.id;
    edits++;
    report = null;
    epubReport = null;
    coverReport = null;
    coverSaved = null;
    editions = editions.map((e) => (e.id === id ? { ...e, ...patch } : e));
    saveEdition(id);
  }

  function select(id: string) {
    if (id === edition?.id) return;
    saveEdition.flush();
    selectedId = id;
    confirmDelete = false;
    report = null;
    epubReport = null;
    coverReport = null;
    coverSaved = null;
    pageFocus = null;
    undoFlags = null;
    coverPreview = null;
    coverError = null;
    ebookPreflight = [];
    facts = null;
    previewError = null;
  }

  async function addEdition(kind: EditionKind) {
    adding = false;
    saveEdition.flush();
    try {
      const created = await publishApi.createEdition(
        bookId,
        uniqueEditionName(kind, editions),
        kind
      );
      editions = [...editions, created];
      select(created.id);
    } catch (error) {
      fail(`Couldn't add the edition: ${error}`);
    }
  }

  async function deleteEdition() {
    if (!edition) return;
    const gone = edition;
    saveEdition.cancel();
    try {
      await publishApi.deleteEdition(gone.id);
      editions = editions.filter((e) => e.id !== gone.id);
      selectedId = editions[0]?.id ?? null;
      confirmDelete = false;
      // Matter shown only in that edition keeps its other editions.
      matter = await publishApi.listMatterItems(bookId);
    } catch (error) {
      fail(`Couldn't delete ${gone.name}: ${error}`);
    }
  }

  function profilesChanged(next: PenNameProfile[], selectId?: string | null) {
    profiles = next;
    if (selectId !== undefined && edition && selectId !== edition.pen_name_profile_id) {
      change({ pen_name_profile_id: selectId });
    } else {
      revision++;
    }
  }

  function seriesChanged(next: Series[], value: BookSeries) {
    series = next;
    bookSeries = value;
    revision++;
  }

  function matterChanged(items: MatterItem[], saved = false) {
    matter = items;
    if (saved) revision++;
  }

  // ---- Export ----

  function fileName(e: Edition, extension: "pdf" | "epub", suffix = ""): string {
    const title = (e.title?.trim() || bookTitle).replace(/[\\/:*?"<>|]+/g, "").trim();
    return `${title || "Book"} - ${e.name}${suffix}.${extension}`;
  }

  async function exportPdf() {
    if (!edition) return;
    saveEdition.flush();
    message = null;
    try {
      const path = await save({
        defaultPath: fileName(edition, "pdf"),
        filters: [{ name: "PDF", extensions: ["pdf"] }],
      });
      if (!path) return;
      exporting = true;
      report = await publishApi.exportPrintPdf(edition.id, path);
    } catch (error) {
      fail(`Couldn't export the PDF: ${error}`);
    } finally {
      exporting = false;
    }
  }

  async function exportCoverSpec() {
    if (!edition) return;
    saveEdition.flush();
    message = null;
    try {
      const path = await save({
        defaultPath: fileName(edition, "pdf", " - Cover spec"),
        filters: [{ name: "PDF", extensions: ["pdf"] }],
      });
      if (!path) return;
      exporting = true;
      coverReport = await publishApi.exportCoverSpec(edition.id, path);
    } catch (error) {
      fail(`Couldn't export the cover spec: ${error}`);
    } finally {
      exporting = false;
    }
  }

  async function exportCover() {
    if (!edition) return;
    saveEdition.flush();
    message = null;
    try {
      const path = await save({
        defaultPath: fileName(edition, "pdf", " - Cover"),
        filters: [{ name: "PDF", extensions: ["pdf"] }],
      });
      if (!path) return;
      exporting = true;
      coverSaved = await publishApi.exportCover(edition.id, path);
    } catch (error) {
      fail(`Couldn't export the cover: ${error}`);
    } finally {
      exporting = false;
    }
  }

  async function exportEpub() {
    if (!edition) return;
    saveEdition.flush();
    message = null;
    try {
      const path = await save({
        defaultPath: fileName(edition, "epub"),
        filters: [{ name: "EPUB", extensions: ["epub"] }],
      });
      if (!path) return;
      exporting = true;
      epubReport = await publishApi.exportEpub(edition.id, path);
    } catch (error) {
      fail(`Couldn't export the EPUB: ${error}`);
    } finally {
      exporting = false;
    }
  }

  /** Every edition into one folder: print PDFs with cover specs, and EPUBs. */
  async function exportAll() {
    saveEdition.flush();
    message = null;
    try {
      const folder = await openDialog({
        title: "Export every edition to a folder",
        directory: true,
        multiple: false,
        defaultPath: dirName(info.path) || undefined,
      });
      if (typeof folder !== "string") return;
      exporting = true;
      allReport = await publishApi.exportAll(folder);
      showAll = true;
    } catch (error) {
      fail(`Couldn't export the editions: ${error}`);
    } finally {
      exporting = false;
    }
  }

  // ---- Page review ----

  /** Apply an issue's print-flag fix, keeping the old flags for Undo. */
  async function fixIssue(issue: PreflightIssue) {
    if (!issue.fix) return;
    message = null;
    try {
      const current = await publishApi.getPrintFlags(bookId);
      const next = applyFix(issue.fix, current);
      const before = current.find(
        (f) => f.target === next.target && f.target_id === next.target_id
      ) ?? {
        ...next,
        overrides: { start_on_recto: null, drop_cap: null, ornament: null },
      };
      await publishApi.setPrintFlags(next);
      undoFlags = before;
      message = { tone: "success", text: "That scene break now uses the ornament." };
      revision++;
    } catch (error) {
      fail(`Couldn't change the scene break: ${error}`);
    }
  }

  async function undoFix() {
    const flags = undoFlags;
    if (!flags) return;
    try {
      await publishApi.setPrintFlags(flags);
      undoFlags = null;
      message = null;
      revision++;
    } catch (error) {
      fail(`Couldn't undo the change: ${error}`);
    }
  }

  // The preview can fill the window, and then the screen.
  let expanded = $state(false);
  let fullScreen = $state(false);

  async function toggleFullScreen() {
    const next = !fullScreen;
    try {
      await setFullScreen(next);
      fullScreen = next;
    } catch (error) {
      fail(`Couldn't change full screen: ${error}`);
    }
  }

  function collapsePreview() {
    if (fullScreen) void toggleFullScreen();
    expanded = false;
  }

  function onKeydown(event: { key: string; preventDefault(): void }) {
    if (event.key !== "Escape" || !expanded) return;
    if (document.querySelector("dialog[open]")) return;
    event.preventDefault();
    collapsePreview();
  }

  function openNarration() {
    if (!edition) return;
    saveEdition.flush();
    showNarration = true;
  }

  function openSettings() {
    saveEdition.flush();
    app.openSettings();
  }

  function reveal(path: string) {
    revealItemInDir(path).catch((error) => fail(`Couldn't show the file: ${error}`));
  }

  function close() {
    saveEdition.flush();
    void app.closeBook();
  }

  // Live preflight follows the preview; after an export, what it reported.
  const issues = $derived(
    coverMode
      ? (coverPreview?.preflight ?? [])
      : print
        ? (facts?.preflight ?? report?.preflight ?? [])
        : ebookIssues(ebookPreflight, epubReport)
  );
  const blocking = $derived(errorCount(print ? (facts?.preflight ?? []) : ebookPreflight));
  const coverBlocking = $derived(errorCount(coverPreview?.preflight ?? []));
  const savedPath = $derived(print ? report?.path : epubReport?.path);
</script>

<svelte:window onkeydown={onKeydown} />

<div
  aria-labelledby="publish-workspace-title"
  class="workspace publish-workspace"
  data-testid="publish-workspace"
  aria-busy={exporting || undefined}
>
  <header class="pw-appbar">
    <div class="pw-appbar-row">
      <div class="pw-title">
        <h1 id="publish-workspace-title">{bookTitle}</h1>
        <span class="pw-meta">{info.book.author ?? "No author yet"}</span>
      </div>
      <div class="pw-appbar-actions">
        {#if editions.length}
          <Button variant="secondary" disabled={exporting} onclick={exportAll}>Export all…</Button>
        {/if}
        <Button variant="ghost" disabled={exporting} onclick={close}>Close book</Button>
      </div>
    </div>
    {#if editions.length}
      <div class="pw-editions-row">
        <div class="ws-tablist pw-editions" role="tablist" aria-label="Editions">
          {#each editions as e (e.id)}
            <button
              type="button"
              role="tab"
              aria-selected={e.id === edition?.id}
              tabindex={e.id === edition?.id ? 0 : -1}
              onclick={() => select(e.id)}
              ><span>{e.name}</span>{#if kindInfo(e.kind).label !== e.name}<small
                  >{kindInfo(e.kind).label}</small
                >{/if}</button
            >
          {/each}
        </div>
        <div class="pw-add">
          <Button variant="ghost" aria-expanded={adding} onclick={() => (adding = !adding)}
            >+ Add edition</Button
          >
          {#if adding}
            <ul class="pw-menu" aria-label="Edition type">
              {#each EDITION_KINDS as k (k.kind)}
                <li>
                  <button type="button" onclick={() => addEdition(k.kind)}
                    ><span>{k.label}</span><small>{k.description}</small></button
                  >
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      </div>
    {/if}
  </header>

  {#if message}
    <div class="pw-message">
      <Notice
        tone={message.tone}
        title={message.tone === "error" ? "Something went wrong" : "Done"}
        message={message.text}
      >
        <div>
          {#if message.tone === "success" && undoFlags}
            <Button variant="secondary" onclick={undoFix}>Undo</Button>
          {/if}
          <Button
            variant="ghost"
            onclick={() => {
              message = null;
              undoFlags = null;
            }}>Dismiss</Button
          >
        </div>
      </Notice>
    </div>
  {/if}

  {#if loading}
    <div class="ws-empty ws-stack pw-empty" role="status">
      <h4>Opening the book</h4>
    </div>
  {:else if loadError}
    <div class="ws-empty ws-stack pw-empty" role="alert">
      <h4>The book couldn't open</h4>
      <p>{loadError}</p>
      <Button variant="secondary" onclick={load}>Try again</Button>
    </div>
  {:else if !edition}
    <div class="ws-empty ws-stack pw-empty">
      <h4>Choose your first edition</h4>
      <p>
        Each edition is one book you upload: a paperback, a hardcover or an ebook. They share the
        manuscript and the front and back matter, and keep their own layout and ISBN.
      </p>
      <div class="pw-kinds">
        {#each EDITION_KINDS as k (k.kind)}
          <button type="button" class="pw-kind" onclick={() => addEdition(k.kind)}
            ><strong>{k.label}</strong><span>{k.description}</span></button
          >
        {/each}
      </div>
    </div>
  {:else}
    <div class="pw-body">
      <aside class="pw-nav">
        <nav class="ws-tree" aria-label="Publish settings">
          <ul class="ws-tree-list">
            {#each sections as s (s.id)}
              <li>
                <button
                  type="button"
                  class:ws-tree-selected={activeSection.id === s.id}
                  aria-current={activeSection.id === s.id ? "page" : undefined}
                  onclick={() => (section = s.id)}
                  ><span class="ws-field ws-fill"
                    ><span>{s.label}</span><small>{s.description}</small></span
                  ></button
                >
              </li>
            {/each}
          </ul>
        </nav>
        <p class="ws-help pw-nav-note" role="status">
          {saving ? "Saving…" : "Changes save as you go."}
        </p>
      </aside>

      <section class="pw-pane" aria-label={activeSection.label}>
        <div class="pw-pane-head">
          <p class="pw-meta">
            {edition.name}{kindInfo(edition.kind).label !== edition.name
              ? ` · ${kindInfo(edition.kind).label}`
              : ""}
          </p>
          <h3>{activeSection.label}</h3>
        </div>

        {#key edition.id}
          {#if activeSection.id === "setup"}
            <div class="pw-group pw-first">
              <Field
                label="Edition name"
                value={edition.name}
                helper="Only you see this. It names the exported file."
                onChange={(v) => v.trim() && change({ name: v })}
              />
              <div class="pw-row">
                {#if confirmDelete}
                  <Button variant="danger" onclick={deleteEdition}>Delete {edition.name}</Button>
                  <Button variant="ghost" onclick={() => (confirmDelete = false)}>Keep it</Button>
                {:else}
                  <Button variant="ghost" onclick={() => (confirmDelete = true)}
                    >Delete edition…</Button
                  >
                {/if}
              </div>
            </div>
            <BookSetupSection
              {edition}
              {profiles}
              {bookTitle}
              coverPicture={info.cover_picture ?? null}
              printEditions={editions.filter((e) => isPrint(e.kind))}
              onChange={change}
              onProfilesChanged={profilesChanged}
              {series}
              {bookSeries}
              onSeriesChanged={seriesChanged}
              onError={fail}
            />
          {:else if activeSection.id === "matter"}
            <MatterSection
              {bookId}
              {edition}
              {editions}
              {matter}
              onMatterChanged={matterChanged}
              onError={fail}
            />
          {:else if activeSection.id === "design"}
            <DesignSection {edition} {presets} onChange={change} />
          {:else if activeSection.id === "page" && edition.kind !== "epub"}
            <PageSection
              edition={edition as Edition & { kind: PrintKind }}
              preview={facts}
              onChange={change}
            />
          {:else if activeSection.id === "cover"}
            <CoverSection
              {edition}
              coverPicture={info.cover_picture ?? null}
              onChange={change}
              onError={fail}
            />
          {/if}
        {/key}
      </section>

      <section class="pw-preview" class:pw-expanded={expanded} aria-label="Preview">
        <header class="pw-preview-head">
          <span class="pw-label">Preview</span>
          {#if coverMode}
            <span class="pw-meta">
              {#if coverPreview}{coverSummary(coverPreview.spec)}{/if}
            </span>
          {:else if print}
            <span class="pw-meta">
              {#if facts}{facts.trimWidthIn} × {facts.trimHeightIn} in{facts.bleed
                  ? " with bleed"
                  : ""}{/if}
            </span>
          {/if}
          <div class="pw-preview-actions">
            {#if expanded}
              <Button variant="secondary" onclick={toggleFullScreen}
                >{fullScreen ? "Exit full screen" : "Full screen"}</Button
              >
              <Button variant="ghost" onclick={collapsePreview}>Back to editing</Button>
            {:else}
              <Button variant="ghost" onclick={() => (expanded = true)}>Expand preview</Button>
            {/if}
          </div>
        </header>
        {#if coverMode}
          <CoverPreviewPane
            editionId={edition.id}
            {revision}
            onPreview={(p, e) => {
              coverPreview = p;
              coverError = e;
            }}
          />
        {:else if print}
          <PrintPreviewPane
            editionId={edition.id}
            {revision}
            issues={facts?.preflight ?? []}
            focus={pageFocus}
            onFix={fixIssue}
            onFacts={(f, e) => {
              facts = f;
              previewError = e;
            }}
          />
        {:else}
          <EbookPreviewPane
            editionId={edition.id}
            {revision}
            onPreflight={(w, e) => {
              ebookPreflight = w;
              previewError = e;
            }}
          />
        {/if}

        <footer class="pw-report" hidden={expanded}>
          {#if coverMode ? !coverError : !previewError}
            <PreflightPanel
              {issues}
              checking={coverMode ? !coverPreview : print && !facts}
              onJump={print && !coverMode ? (issue) => (pageFocus = { issue }) : undefined}
            />
          {/if}
          {#if print && !coverMode && facts?.cover}
            <p class="ws-help pw-check" data-testid="cover-summary">
              {coverSummary(facts.cover)}.
            </p>
          {/if}
          {#if coverMode && coverSaved}
            <div class="pw-done" role="status">
              <span>Saved the cover to <code>{coverSaved.path}</code></span>
              <Button variant="ghost" onclick={() => reveal(coverSaved!.path)}>Show file</Button>
            </div>
          {/if}
          {#if print && coverReport}
            <div class="pw-done" role="status">
              <span
                >Saved the cover spec to <code>{coverReport.pdfPath}</code> and its Markdown sheet</span
              >
              <Button variant="ghost" onclick={() => reveal(coverReport!.pdfPath)}>Show file</Button
              >
            </div>
          {/if}
          {#if savedPath}
            <div class="pw-done" role="status">
              <span
                >{#if report && print}Saved {report.pageCount} pages to{:else}Saved the EPUB to{/if}
                <code>{savedPath}</code></span
              >
              <Button variant="ghost" onclick={() => reveal(savedPath)}>Show file</Button>
            </div>
          {/if}
          {#if !print && epubReport}
            <p class="ws-help pw-check" data-testid="epubcheck-result">
              {#if epubReport.epubcheck}
                {#if epubReport.epubcheck.errors + epubReport.epubcheck.fatal === 0}
                  EPUBCheck {epubReport.epubcheck.version} found no errors{epubReport.epubcheck
                    .warnings
                    ? `, and ${epubReport.epubcheck.warnings} ${epubReport.epubcheck.warnings === 1 ? "warning" : "warnings"} to look at`
                    : ""}. Stores should accept this file.
                {:else}
                  EPUBCheck {epubReport.epubcheck.version} found {epubReport.epubcheck.errors +
                    epubReport.epubcheck.fatal}
                  {epubReport.epubcheck.errors + epubReport.epubcheck.fatal === 1
                    ? "error"
                    : "errors"}. Stores will reject the file until they're fixed.
                {/if}
              {:else if epubReport.epubcheckHint}
                {epubReport.epubcheckHint}
              {/if}
            </p>
            {#if epubReport.koboPath}
              <p class="ws-help" data-testid="kobo-copy">
                Kobo sideload copy: <code>{epubReport.koboPath}</code>
              </p>
            {/if}
          {/if}
          <div class="pw-export">
            {#if coverMode}
              <Button
                busy={exporting}
                disabled={!!coverError || !coverPreview || coverBlocking > 0}
                onclick={exportCover}>{exporting ? "Exporting…" : "Export cover"}</Button
              >
              {#if coverError}<span class="ws-help">Fix the preview error first.</span>
              {:else if coverBlocking}<span class="ws-help"
                  >Fix the {coverBlocking === 1 ? "cover error" : `${coverBlocking} cover errors`} first.</span
                >{/if}
            {:else if print}
              <Button busy={exporting} disabled={!!previewError || blocking > 0} onclick={exportPdf}
                >{exporting ? "Exporting…" : "Export print PDF"}</Button
              >
              <Button
                variant="secondary"
                disabled={exporting || !!previewError || !facts}
                onclick={exportCoverSpec}>Export cover spec</Button
              >
              {#if previewError}<span class="ws-help">Fix the preview error first.</span>
              {:else if blocking}<span class="ws-help"
                  >Fix the {blocking === 1 ? "preflight error" : `${blocking} preflight errors`} first.</span
                >{/if}
            {:else}
              <Button
                busy={exporting}
                disabled={!!previewError || blocking > 0}
                onclick={exportEpub}>{exporting ? "Exporting…" : "Export EPUB"}</Button
              >
              {#if previewError}<span class="ws-help">Fix the preview error first.</span>
              {:else if blocking}<span class="ws-help"
                  >Fix the {blocking === 1 ? "preflight error" : `${blocking} preflight errors`} first.</span
                >{/if}
            {/if}
          </div>
        </footer>
      </section>
    </div>
  {/if}
</div>

<UpdateManuscriptDialog
  bind:open={updating}
  {info}
  fromPath={updateFrom}
  onUpdated={manuscriptUpdated}
/>
<ExportAllDialog bind:open={showAll} report={allReport} onReveal={reveal} />
{#if edition && showNarration}
  <NarrationDialog
    bind:open={showNarration}
    {edition}
    defaultFolder={dirName(info.path) || null}
    onReveal={reveal}
  />
{/if}

<style>
  .publish-workspace {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--color-bg);
    color: var(--color-text);
    overflow: hidden;
    font: var(--text-ui) / 1.5 var(--font-ui);
  }

  .pw-meta,
  .publish-workspace :global(.pw-meta) {
    font: var(--text-small) / 1.5 var(--font-ui);
    color: var(--color-text-muted);
  }
  .publish-workspace :global(.pw-label) {
    margin: 0;
    padding: 0;
    font: 500 var(--text-ui) / 1.4 var(--font-ui);
    color: var(--color-text);
  }
  .publish-workspace :global(.pw-group) {
    display: grid;
    gap: var(--space-s);
    min-width: 0;
    padding-top: var(--space-m);
    margin-top: var(--space-m);
    border-top: var(--border-hair);
  }
  .publish-workspace :global(.pw-first) {
    margin-top: 0;
    padding-top: 0;
    border-top: 0;
  }
  .publish-workspace :global(.pw-row) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2xs);
  }
  .publish-workspace :global(.pw-pair) {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--space-s);
  }

  /* App bar */
  .pw-appbar {
    flex: none;
    display: grid;
    gap: var(--space-3xs);
    padding: var(--space-xs) var(--space-m) 0;
    border-bottom: var(--border-hair);
  }
  /* The whole title on the left, wrapping if it must; Export all and Close
     book on the right. The other book actions live in the File menu. */
  .pw-appbar-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-xs) var(--space-m);
    min-height: 56px;
  }
  .pw-title {
    display: grid;
    flex: 1 1 320px;
    min-width: 0;
  }
  .pw-title h1 {
    margin: 0;
    overflow-wrap: anywhere;
    font: 550 var(--text-h3) / var(--leading-tight) var(--font-display);
    letter-spacing: var(--tracking-tight);
  }
  .pw-appbar-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-xs);
    margin-left: auto;
  }
  .pw-appbar-actions :global(button) {
    flex: none;
    white-space: nowrap;
  }
  .pw-editions-row {
    display: flex;
    align-items: flex-end;
    gap: var(--space-2xs);
    min-width: 0;
  }
  .pw-editions {
    min-width: 0;
    overflow-x: auto;
  }
  .pw-editions button {
    display: grid;
    flex: none;
    justify-items: start;
    text-align: left;
    white-space: nowrap;
  }
  .pw-editions small {
    font: var(--text-small) / 1.3 var(--font-ui);
    color: var(--color-text-muted);
  }
  .pw-add {
    position: relative;
    flex: none;
    padding-bottom: var(--space-3xs);
  }
  .pw-add > :global(button) {
    white-space: nowrap;
  }
  .pw-menu {
    position: absolute;
    left: 0;
    top: calc(100% + var(--space-3xs));
    z-index: var(--z-popover);
    display: grid;
    width: min(320px, calc(100vw - 2 * var(--space-m)));
    margin: 0;
    padding: var(--space-3xs);
    list-style: none;
    background: var(--color-surface);
    border: var(--border-hair);
    border-radius: var(--radius-m);
    box-shadow: var(--shadow-overlay);
  }
  .pw-menu button,
  .pw-kind {
    display: grid;
    gap: 2px;
    width: 100%;
    min-height: var(--control-target);
    padding: var(--space-2xs) var(--space-xs);
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--color-text);
    text-align: left;
    cursor: pointer;
    font: var(--text-ui) / 1.4 var(--font-ui);
  }
  .pw-menu small,
  .pw-kind span {
    font: var(--text-small) / 1.4 var(--font-ui);
    color: var(--color-text-muted);
  }
  @media (hover: hover) {
    .pw-menu button:hover,
    .pw-kind:hover {
      background: var(--color-surface-sunken);
    }
  }
  .pw-menu button:focus-visible,
  .pw-kind:focus-visible {
    outline: 2px solid var(--color-accent-text);
    outline-offset: 3px;
  }
  .pw-message {
    flex: none;
    padding: var(--space-s) var(--space-m) 0;
  }

  .pw-empty {
    flex: 1;
    max-width: 640px;
    margin: 0 auto;
    padding: var(--space-xl) var(--space-m);
  }
  .pw-empty h4 {
    margin: 0;
    font: 550 var(--text-h3) / var(--leading-tight) var(--font-display);
  }
  .pw-kinds {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-2xs);
    width: 100%;
  }
  .pw-kind {
    border: var(--border-hair);
  }

  /* Three panes */
  .pw-body {
    flex: 1 1 auto;
    min-height: 0;
    display: grid;
    grid-template-columns: 240px minmax(340px, 1fr) minmax(420px, 1.25fr);
  }
  .pw-nav {
    display: flex;
    flex-direction: column;
    gap: var(--space-s);
    min-width: 0;
    padding: var(--space-s);
    border-right: var(--border-hair);
    overflow: auto;
  }
  .pw-nav .ws-tree small {
    display: block;
  }
  .pw-nav-note {
    margin-top: auto;
  }
  .pw-pane {
    min-width: 0;
    overflow: auto;
    padding: var(--space-l) var(--space-l) var(--space-xl);
  }
  .pw-pane-head {
    display: grid;
    gap: var(--space-3xs);
    margin-bottom: var(--space-l);
  }
  .pw-pane-head h3 {
    margin: 0;
    font: 550 var(--text-h2) / var(--leading-tight) var(--font-display);
    letter-spacing: var(--tracking-tight);
  }
  .pw-preview {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--color-surface-sunken);
    border-left: var(--border-hair);
  }
  /* Expanded: the preview covers the whole window. */
  .pw-preview.pw-expanded {
    position: fixed;
    inset: 0;
    z-index: var(--z-overlay);
    border-left: 0;
  }
  .pw-preview-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2xs);
    margin-left: auto;
  }
  .pw-preview-actions :global(button) {
    white-space: nowrap;
  }
  .pw-preview-head {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-2xs);
    min-height: var(--control-target);
    padding: var(--space-s) var(--space-m) var(--space-2xs);
  }
  .pw-report {
    flex: none;
    display: grid;
    gap: var(--space-s);
    padding: var(--space-s) var(--space-m);
    border-top: var(--border-hair);
    background: var(--color-bg);
  }
  .pw-done {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2xs);
    color: var(--color-success);
  }
  .pw-done code {
    font: var(--text-small) / 1.5 var(--font-mono);
    overflow-wrap: anywhere;
    color: var(--color-text);
  }
  .pw-export {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-s);
  }

  @media (max-width: 1100px) {
    .pw-body {
      grid-template-columns: minmax(320px, 1fr) minmax(360px, 1fr);
    }
    .pw-nav {
      grid-column: 1 / -1;
      flex-direction: row;
      border-right: 0;
      border-bottom: var(--border-hair);
    }
    .pw-nav .ws-tree-list {
      display: flex;
    }
    .pw-nav .ws-tree small,
    .pw-nav-note {
      display: none;
    }
  }
</style>
