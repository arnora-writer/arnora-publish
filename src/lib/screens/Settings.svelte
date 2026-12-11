<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { Button, Notice, SegmentedControl } from "$lib/ui";
  import type { AppState } from "$lib/app.svelte";
  import { THEMES, importCounts, settingsApi } from "$lib/api/settings";
  import type { AppSettings, ArnoraWriterImport, ArnoraWriterStatus, Theme } from "$lib/api/types";
  import { publishApi } from "$lib/workspace/api";
  import type { EpubCheckStatus } from "$lib/workspace/types";

  let { app }: { app: AppState } = $props();

  let error = $state("");
  let epubcheck = $state<EpubCheckStatus | null>(null);
  let writer = $state<ArnoraWriterStatus | null>(null);
  /** A data file the writer picked; null looks in the usual place. */
  let writerPath = $state<string | null>(null);
  let imported = $state<ArnoraWriterImport | null>(null);
  let importing = $state(false);

  function message(e: unknown): string {
    return e instanceof Error ? e.message : String(e);
  }

  function when(iso: string | null): string {
    if (!iso) return "";
    const date = new Date(iso);
    return Number.isNaN(date.getTime())
      ? ""
      : date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }

  async function refreshEpubcheck() {
    try {
      epubcheck = await publishApi.epubcheckStatus();
    } catch (e) {
      epubcheck = null;
      error = `Couldn't look for EPUBCheck: ${message(e)}`;
    }
  }

  async function refreshWriter() {
    try {
      writer = await settingsApi.arnoraWriterStatus(writerPath);
    } catch (e) {
      writer = null;
      error = `Couldn't look for Arnora Writer: ${message(e)}`;
    }
  }

  onMount(() => {
    void refreshEpubcheck();
    void refreshWriter();
  });

  async function save(patch: Partial<AppSettings>) {
    error = "";
    try {
      await app.saveSettings({ ...app.settings, ...patch });
    } catch (e) {
      error = `Couldn't save the settings: ${message(e)}`;
    }
  }

  async function chooseFolder() {
    try {
      const picked = await open({
        title: "Default folder for new books",
        directory: true,
        multiple: false,
        defaultPath: app.settings.defaultFolder ?? undefined,
      });
      if (typeof picked === "string") await save({ defaultFolder: picked });
    } catch (e) {
      error = `Couldn't open the folder picker: ${message(e)}`;
    }
  }

  async function chooseEpubcheck() {
    try {
      const picked = await open({
        title: "Choose EPUBCheck (epubcheck.jar or the epubcheck program)",
        directory: false,
        multiple: false,
      });
      if (typeof picked === "string") {
        await save({ epubcheckPath: picked });
        await refreshEpubcheck();
      }
    } catch (e) {
      error = `Couldn't open the file picker: ${message(e)}`;
    }
  }

  async function clearEpubcheck() {
    await save({ epubcheckPath: null });
    await refreshEpubcheck();
  }

  async function chooseWriterFile() {
    try {
      const picked = await open({
        title: "Choose Arnora Writer's data file (kindling.db)",
        directory: false,
        multiple: false,
        filters: [{ name: "Arnora Writer data", extensions: ["db"] }],
      });
      if (typeof picked === "string") {
        writerPath = picked;
        imported = null;
        await refreshWriter();
      }
    } catch (e) {
      error = `Couldn't open the file picker: ${message(e)}`;
    }
  }

  async function runImport() {
    error = "";
    importing = true;
    try {
      imported = await settingsApi.importFromArnoraWriter(writerPath);
      app.settings = { ...app.settings, arnoraWriterImportedAt: imported.importedAt };
      await refreshWriter();
    } catch (e) {
      error = `Couldn't import from Arnora Writer: ${message(e)}`;
    } finally {
      importing = false;
    }
  }
</script>

<main class="mx-auto flex min-h-full max-w-3xl flex-col gap-8 px-8 py-12" data-testid="settings">
  <header class="flex items-center justify-between gap-4">
    <h1 class="font-serif text-3xl text-ink">Settings</h1>
    <Button variant="secondary" onclick={() => app.closeSettings()}>
      {app.book ? "Back to the book" : "Back to the library"}
    </Button>
  </header>

  {#if error}
    <Notice tone="error" title="Something went wrong" message={error} />
  {/if}

  <section aria-labelledby="appearance-title" class="flex flex-col gap-3">
    <h2 id="appearance-title" class="font-serif text-xl text-ink">Appearance</h2>
    <SegmentedControl
      label="Theme"
      options={THEMES}
      value={app.settings.theme}
      onChange={(v) => save({ theme: v as Theme })}
    />
  </section>

  <section aria-labelledby="folder-title" class="flex flex-col gap-3">
    <h2 id="folder-title" class="font-serif text-xl text-ink">New books</h2>
    <p class="text-sm text-ink-muted">
      Where the save dialog starts when you make a book file. Without one, it starts next to the
      manuscript.
    </p>
    <p class="text-sm text-ink" data-testid="default-folder">
      {#if app.settings.defaultFolder}
        <code class="rounded bg-sunken px-1.5 py-0.5">{app.settings.defaultFolder}</code>
      {:else}
        Next to the manuscript
      {/if}
    </p>
    <div class="flex flex-wrap gap-3">
      <Button variant="secondary" onclick={chooseFolder}>Choose folder…</Button>
      {#if app.settings.defaultFolder}
        <Button variant="ghost" onclick={() => save({ defaultFolder: null })}>Clear</Button>
      {/if}
    </div>
  </section>

  <section aria-labelledby="epubcheck-title" class="flex flex-col gap-3">
    <h2 id="epubcheck-title" class="font-serif text-xl text-ink">EPUBCheck</h2>
    <p class="text-sm text-ink-muted">
      The free validator the stores use. After an EPUB export the app runs it when it can find it.
      Point to it here if it's installed somewhere the app doesn't look.
    </p>
    {#if epubcheck}
      {#if epubcheck.found}
        <Notice tone="success" title="EPUBCheck is ready" message={epubcheck.path ?? ""} />
      {:else}
        <Notice tone="warning" title="EPUBCheck wasn't found" message={epubcheck.installHint} />
      {/if}
    {/if}
    {#if app.settings.epubcheckPath}
      <p class="text-sm text-ink" data-testid="epubcheck-path">
        Using <code class="rounded bg-sunken px-1.5 py-0.5">{app.settings.epubcheckPath}</code>
      </p>
    {/if}
    <div class="flex flex-wrap gap-3">
      <Button variant="secondary" onclick={chooseEpubcheck}>Choose EPUBCheck…</Button>
      {#if app.settings.epubcheckPath}
        <Button variant="ghost" onclick={clearEpubcheck}>Clear</Button>
      {/if}
    </div>
  </section>

  <section aria-labelledby="writer-title" class="flex flex-col gap-3">
    <h2 id="writer-title" class="font-serif text-xl text-ink">Presets and pen names</h2>
    <p class="text-sm text-ink-muted">
      Presets you make and pen names you add are kept for every book, not only the one you made them
      in. Each book also keeps its own copy, so it looks the same on another computer.
    </p>

    <h3 class="font-medium text-ink">Import from Arnora Writer</h3>
    {#if imported}
      <Notice
        tone="success"
        title="Imported {importCounts(imported.report)}"
        message={imported.report.skipped
          ? `${imported.report.skipped} already here, so left as they were.`
          : "They're ready in every book."}
      />
    {/if}
    {#if writer}
      {#if writer.problem}
        <Notice
          tone="error"
          title="Arnora Writer's data couldn't be read"
          message={writer.problem}
        />
      {:else if writer.available}
        <p class="text-sm text-ink" data-testid="writer-status">
          {#if writer.available.presets || writer.available.penNames}
            Found {importCounts(writer.available)} to bring over.
          {:else}
            Everything in Arnora Writer is already here.
          {/if}
          {#if writer.importedAt}Last imported {when(writer.importedAt)}.{/if}
        </p>
        <div class="flex flex-wrap gap-3">
          <Button
            onclick={runImport}
            disabled={importing || !(writer.available.presets || writer.available.penNames)}
          >
            {writer.importedAt ? "Import again" : "Import presets and pen names"}
          </Button>
          <Button variant="ghost" onclick={chooseWriterFile}>Use another file…</Button>
        </div>
      {:else}
        <p class="text-sm text-ink" data-testid="writer-status">
          Arnora Writer's data wasn't found on this computer. If it's somewhere else, choose its
          <code class="rounded bg-sunken px-1.5 py-0.5">kindling.db</code> file.
        </p>
        <div class="flex flex-wrap gap-3">
          <Button variant="secondary" onclick={chooseWriterFile}>Choose its data file…</Button>
        </div>
      {/if}
      {#if writer.path}
        <p class="text-xs break-all text-ink-muted" data-testid="writer-path">
          Arnora Writer's own data file (read only, never changed): {writer.path}
        </p>
      {/if}
    {/if}
  </section>
</main>
