<script lang="ts">
  import { app } from "$lib/app.svelte";
  import { loadAppInfo } from "$lib/appInfo";
  import { startDesktop } from "$lib/desktop";
  import Workspace from "$lib/workspace/Workspace.svelte";
  import ImportDialog from "$lib/screens/ImportDialog.svelte";
  import Library from "$lib/screens/Library.svelte";
  import Settings from "$lib/screens/Settings.svelte";

  let version = $state("");

  $effect(() => {
    void app.start();
    void loadAppInfo().then((info) => {
      version = info?.version ?? "";
    });
    const stop = startDesktop(app);
    return () => void stop.then((s) => s());
  });
</script>

{#if app.screen === "settings" && app.started}
  <Settings {app} />
{:else if app.book}
  {#key app.book.book.id}
    <Workspace {app} info={app.book} />
  {/key}
{:else if app.started}
  <Library {app} {version} />
{/if}
<ImportDialog {app} />
{#if app.dragging}
  <div
    class="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-paper/80 p-8"
    data-testid="drop-overlay"
  >
    <p
      class="rounded-lg border-2 border-dashed border-accent bg-surface px-8 py-6 font-serif text-xl text-ink"
    >
      {app.dropHint}
    </p>
  </div>
{/if}
