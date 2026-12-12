<script lang="ts">
  import { Badge, Button, Notice } from "$lib/ui";
  import type { AppState } from "$lib/app.svelte";
  import { baseName, dirName } from "$lib/api/book";

  let { app, version = "" }: { app: AppState; version?: string } = $props();

  function when(iso: string): string {
    const date = new Date(iso);
    return Number.isNaN(date.getTime())
      ? ""
      : date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }
</script>

<main class="mx-auto flex min-h-full max-w-3xl flex-col gap-8 px-8 py-12">
  <header class="flex items-center gap-4">
    <picture>
      {#if app.settings.theme === "system"}
        <source srcset="/arnora/arnora-icon-reversed.svg" media="(prefers-color-scheme: dark)" />
      {/if}
      <img
        src={app.settings.theme === "dark"
          ? "/arnora/arnora-icon-reversed.svg"
          : "/arnora/arnora-icon.svg"}
        alt=""
        class="h-14 w-14"
      />
    </picture>
    <div class="flex-1">
      <h1 class="font-serif text-3xl text-ink">Arnora Publish</h1>
      <p class="text-ink-muted">Turn a finished manuscript into files ready to upload.</p>
    </div>
    <Button variant="ghost" onclick={() => app.openSettings()}>Settings</Button>
  </header>

  {#if app.error}
    <div class="flex flex-col gap-2">
      <Notice tone="error" title="Something went wrong" message={app.error} />
      <Button variant="ghost" class="self-start" onclick={() => app.clearError()}>Dismiss</Button>
    </div>
  {/if}

  <section class="flex flex-wrap gap-3" aria-label="Start">
    <Button onclick={() => app.chooseManuscript()} disabled={app.busy}>
      New book from a manuscript…
    </Button>
    <Button variant="secondary" onclick={() => app.chooseBook()} disabled={app.busy}>
      Open a book…
    </Button>
  </section>
  <p class="-mt-5 text-sm text-ink-muted">
    Reads Word and Google Docs files (.docx), Markdown, Scrivener 3 projects and EPUB ebooks without
    DRM. Your manuscript is never changed.
  </p>

  <section aria-labelledby="recent-title" class="flex flex-col gap-3">
    <h2 id="recent-title" class="font-serif text-xl text-ink">Recent books</h2>
    {#if app.recent.length === 0}
      <p class="rounded-md border border-dashed border-rule p-6 text-center text-ink-muted">
        Books you make or open appear here.
      </p>
    {:else}
      <ul class="divide-y divide-rule rounded-md border border-rule bg-surface">
        {#each app.recent as book (book.path)}
          <li class="flex items-center gap-3 px-4 py-3">
            <button
              type="button"
              class="flex min-h-10 flex-1 flex-col items-start rounded text-left disabled:cursor-not-allowed"
              disabled={!book.exists || app.busy}
              onclick={() => app.openAt(book.path)}
              title={book.path}
            >
              <span class="font-medium {book.exists ? 'text-ink' : 'text-ink-muted'}"
                >{book.title}</span
              >
              <span class="text-sm text-ink-muted">
                {book.author ? `${book.author} · ` : ""}{baseName(book.path)} · {when(
                  book.opened_at
                )}
              </span>
              <span class="sr-only">in {dirName(book.path)}</span>
            </button>
            {#if !book.exists}<Badge tone="warning" label="Not found" />{/if}
            <Button
              variant="ghost"
              aria-label="Remove {book.title} from recent books"
              onclick={() => app.forget(book.path)}>Remove</Button
            >
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if version}
    <p class="mt-auto text-sm text-ink-muted" data-testid="version">Version {version}</p>
  {/if}
</main>
