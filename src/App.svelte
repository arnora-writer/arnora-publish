<script lang="ts">
  import { loadAppInfo, type AppInfo } from "$lib/appInfo";

  let info = $state<AppInfo | null>(null);
  let loaded = $state(false);

  $effect(() => {
    loadAppInfo().then((result) => {
      info = result;
      loaded = true;
    });
  });

  const targets = [
    "KDP paperback and hardcover",
    "IngramSpark, Lulu, Barnes & Noble Press and Draft2Digital print",
    "Retail EPUB for Kindle, Apple Books, Kobo and Google Play Books",
  ];
</script>

<main class="flex h-full items-center justify-center p-8">
  <section
    class="w-full max-w-xl rounded-lg border border-rule bg-surface p-10 text-center"
    aria-labelledby="app-title"
  >
    <picture>
      <source srcset="/arnora/arnora-icon-reversed.svg" media="(prefers-color-scheme: dark)" />
      <img src="/arnora/arnora-icon.svg" alt="" class="mx-auto mb-6 h-20 w-20" />
    </picture>
    <h1 id="app-title" class="font-serif text-4xl text-ink">Arnora Publish</h1>
    <p class="mt-3 text-lg text-ink-muted">
      Turn a finished manuscript into files ready to upload.
    </p>

    <ul class="mt-8 space-y-2 text-left text-ink">
      {#each targets as target (target)}
        <li class="border-t border-rule pt-2">{target}</li>
      {/each}
    </ul>

    <p class="mt-8 text-sm text-ink-muted" data-testid="version">
      {#if !loaded}
        Starting…
      {:else if info}
        Version {info.version}
      {:else}
        <span class="text-danger">Couldn't reach the app backend.</span>
      {/if}
    </p>
  </section>
</main>
