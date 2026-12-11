<script lang="ts">
  import { Button, Checkbox, Dialog, Field, Notice } from "$lib/ui";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { publishApi } from "./api";
  import type { Edition, NarrationReport } from "./types";

  let {
    open = $bindable(false),
    edition,
    defaultFolder,
    onReveal,
  }: {
    open?: boolean;
    edition: Edition;
    defaultFolder: string | null;
    onReveal: (path: string) => void;
  } = $props();

  let narrator = $state("");
  let docx = $state(true);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let report = $state<NarrationReport | null>(null);

  async function save() {
    error = null;
    try {
      const folder = await openDialog({
        title: "Save the narrator's manuscript in a folder",
        directory: true,
        multiple: false,
        defaultPath: defaultFolder ?? undefined,
      });
      if (typeof folder !== "string") return;
      busy = true;
      report = await publishApi.exportNarration(edition.id, folder, narrator.trim() || null, docx);
    } catch (e) {
      error = `Couldn't save the narrator's manuscript: ${e}`;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  wide
  title="Narrator's manuscript"
  subtitle="The book's text as plain text files, one per chapter, for recording an audiobook."
  onClose={() => {
    report = null;
    error = null;
  }}
>
  <div class="flex flex-col gap-4">
    <p class="text-sm text-ink">
      Uses {edition.name}'s title, pen name and pages. Title pages, copyright, contents and book
      lists are left out, scene breaks become [PAUSE] and pictures a bracketed note. The words are
      exactly the book's.
    </p>
    <Field
      label="Narrator"
      value={narrator}
      helper="For the opening and closing credits. Leave empty to leave a gap to fill in."
      onChange={(v) => (narrator = v)}
    />
    <Checkbox
      label="Also save one Word file"
      helper="The whole script in one document, each chapter on a new page, with italics kept."
      checked={docx}
      onChange={(v) => (docx = v)}
    />
    {#if error}
      <Notice tone="error" title="Not saved" message={error} />
    {/if}
    {#if report}
      <Notice
        tone="success"
        title="Saved"
        message={`${report.files.length} text files (${report.wordCount.toLocaleString("en")} words)${report.docxPath ? " and a Word script" : ""} in ${report.folder}`}
      />
    {/if}
  </div>
  {#snippet footer()}
    {#if report}
      <Button variant="secondary" onclick={() => onReveal(report!.folder)}>Show the files</Button>
    {/if}
    <Button variant={report ? "secondary" : "primary"} {busy} onclick={save}
      >{report ? "Save again…" : "Choose a folder and save…"}</Button
    >
    {#if report}
      <Button onclick={() => (open = false)}>Done</Button>
    {/if}
  {/snippet}
</Dialog>
