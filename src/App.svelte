<script lang="ts">
  import { app } from "$lib/app.svelte";
  import { loadAppInfo } from "$lib/appInfo";
  import BookOverview from "$lib/screens/BookOverview.svelte";
  import ImportDialog from "$lib/screens/ImportDialog.svelte";
  import Library from "$lib/screens/Library.svelte";

  let version = $state("");

  $effect(() => {
    void app.start();
    void loadAppInfo().then((info) => {
      version = info?.version ?? "";
    });
  });
</script>

{#if app.book}
  <BookOverview {app} info={app.book} />
{:else if app.started}
  <Library {app} {version} />
{/if}
<ImportDialog {app} />
