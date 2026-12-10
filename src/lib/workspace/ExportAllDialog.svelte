<script lang="ts">
  import { Badge, Button, Dialog, Notice } from "$lib/ui";
  import { baseName } from "$lib/api/book";
  import { kindInfo } from "./model";
  import { editionOutcome, editionTone, exportAllSummary } from "./exportAll";
  import type { ExportAllReport } from "./types";

  let {
    open = $bindable(false),
    report,
    onReveal,
  }: {
    open?: boolean;
    report: ExportAllReport | null;
    onReveal: (path: string) => void;
  } = $props();

  const label = { success: "Exported", warning: "Check", error: "Not exported" } as const;
  const firstFile = $derived(report?.editions.flatMap((e) => e.files)[0] ?? null);
</script>

<Dialog bind:open wide title="Export all" subtitle={report ? exportAllSummary(report) : ""}>
  {#if report}
    <div class="flex flex-col gap-4" data-testid="export-all">
      <p class="text-sm break-all text-ink-muted">Saved in {report.folder}</p>
      <ul class="divide-y divide-rule rounded-md border border-rule bg-surface">
        {#each report.editions as e (e.editionId)}
          {@const tone = editionTone(e)}
          <li class="flex flex-col gap-1 px-4 py-3">
            <div class="flex items-center gap-2">
              <span class="font-medium text-ink">{e.name}</span>
              <span class="text-sm text-ink-muted">{kindInfo(e.kind).label}</span>
              <span class="ml-auto"><Badge {tone} label={label[tone]} /></span>
            </div>
            <p class="text-sm text-ink">{editionOutcome(e)}</p>
            {#if e.files.length}
              <ul class="text-xs text-ink-muted">
                {#each e.files as file (file)}<li>{baseName(file)}</li>{/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
      {#if report.epubcheckHint}
        <Notice tone="info" title="EPUBCheck isn't installed" message={report.epubcheckHint} />
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    {#if firstFile}
      <Button variant="secondary" onclick={() => onReveal(firstFile)}>Show the files</Button>
    {/if}
    <Button onclick={() => (open = false)}>Done</Button>
  {/snippet}
</Dialog>
