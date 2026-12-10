<script lang="ts">
  import { Badge, Button, Notice, StatGroup } from "$lib/ui";
  import type { AppState } from "$lib/app.svelte";
  import type { BookInfo } from "$lib/api/types";
  import { baseName } from "$lib/api/book";

  let { app, info }: { app: AppState; info: BookInfo } = $props();

  const SOURCE_LABELS = {
    docx: "Word document",
    markdown: "Markdown",
    scrivener: "Scrivener project",
  };
  const chapters = $derived(info.outline.filter((c) => !c.is_part));
  const words = $derived(chapters.reduce((sum, c) => sum + c.word_count, 0));
</script>

<main class="mx-auto flex max-w-4xl flex-col gap-6 px-8 py-10">
  <header class="flex items-start justify-between gap-4">
    <div>
      <h1 class="font-serif text-3xl text-ink">{info.book.title}</h1>
      {#if info.book.subtitle}<p class="text-lg text-ink-muted">{info.book.subtitle}</p>{/if}
      {#if info.book.author}<p class="mt-1 text-ink">{info.book.author}</p>{/if}
      <p class="mt-1 text-sm text-ink-muted" title={info.path}>{baseName(info.path)}</p>
    </div>
    <Button variant="secondary" onclick={() => app.closeBook()}>Close book</Button>
  </header>

  {#if app.error}
    <Notice tone="error" title="Something went wrong" message={app.error} />
  {/if}

  <StatGroup
    items={[
      { label: "Parts", value: info.outline.length - chapters.length },
      { label: "Chapters", value: chapters.length },
      { label: "Words", value: words },
    ]}
  />

  {#if info.source}
    <p class="text-sm text-ink-muted">
      <Badge label={SOURCE_LABELS[info.source.kind]} />
      <span class="ml-2" title={info.source.path}>From {baseName(info.source.path)}</span>
    </p>
  {/if}

  <section aria-labelledby="outline-title">
    <h2 id="outline-title" class="mb-2 font-serif text-xl text-ink">Contents</h2>
    <ol class="divide-y divide-rule rounded-md border border-rule bg-surface">
      {#each info.outline as row (row.id)}
        <li class="flex justify-between gap-3 px-4 py-2 {row.is_part ? 'font-semibold' : 'pl-8'}">
          <span>{row.title}</span>
          {#if !row.is_part}
            <span class="text-sm whitespace-nowrap text-ink-muted"
              >{row.scene_count} scene{row.scene_count === 1 ? "" : "s"} · {row.word_count.toLocaleString()}
              words</span
            >
          {/if}
        </li>
      {/each}
    </ol>
  </section>

  <p class="text-sm text-ink-muted">
    Editions, front and back matter, design and export arrive in the book workspace next.
  </p>
</main>
