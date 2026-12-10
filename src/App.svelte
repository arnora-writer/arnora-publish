<script lang="ts">
  import { app } from "$lib/app.svelte";
  import { loadAppInfo } from "$lib/appInfo";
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
