<script lang="ts">
  import { untrack } from "svelte";
  import { Button, Dialog, Field } from "$lib/ui";
  import type { PenNameProfile } from "./types";
  import { publishApi } from "./api";
  import {
    COPYRIGHT_PLACEHOLDERS,
    alsoByToText,
    htmlToParagraphs,
    optionalText,
    paragraphsToHtml,
    textToAlsoBy,
  } from "./model";

  let {
    profile,
    onClose,
    onSaved,
    onDeleted,
    onError,
  }: {
    /** `null` creates a new profile. */
    profile: PenNameProfile | null;
    onClose: () => void;
    onSaved: (saved: PenNameProfile, all: PenNameProfile[]) => void;
    onDeleted: (all: PenNameProfile[]) => void;
    onError: (message: string) => void;
  } = $props();

  const start = untrack(() => profile);
  let open = $state(true);
  let penName = $state(start?.pen_name ?? "");
  let imprint = $state(start?.imprint ?? "");
  let website = $state(start?.website ?? "");
  let newsletter = $state(start?.newsletter_url ?? "");
  let copyright = $state(start?.copyright_template ?? "");
  let bio = $state(htmlToParagraphs(start?.bio_html ?? null));
  let alsoBy = $state(alsoByToText(start?.also_by ?? []));
  let busy = $state(false);
  let nameError = $state("");

  async function save() {
    if (!penName.trim()) {
      nameError = "Enter a pen name to continue.";
      return;
    }
    busy = true;
    try {
      const base = start ?? (await publishApi.createPenNameProfile(penName.trim()));
      const saved = await publishApi.updatePenNameProfile({
        ...base,
        pen_name: penName.trim(),
        imprint: optionalText(imprint),
        website: optionalText(website),
        newsletter_url: optionalText(newsletter),
        copyright_template: optionalText(copyright),
        bio_html: paragraphsToHtml(bio),
        also_by: textToAlsoBy(alsoBy, base.also_by),
      });
      onSaved(saved, await publishApi.listPenNameProfiles());
    } catch (error) {
      onError(`Couldn't save the pen-name profile: ${error}`);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!start) return;
    busy = true;
    try {
      await publishApi.deletePenNameProfile(start.id);
      onDeleted(await publishApi.listPenNameProfiles());
    } catch (error) {
      onError(`Couldn't delete the pen-name profile: ${error}`);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  wide
  title={start ? "Edit pen-name profile" : "New pen-name profile"}
  subtitle="Profiles are shared by every book on this computer."
  {onClose}
>
  <div class="pn-form">
    <Field
      label="Pen name"
      required
      value={penName}
      error={nameError}
      onChange={(v) => {
        penName = v;
        nameError = "";
      }}
    />
    <Field label="Imprint" value={imprint} onChange={(v) => (imprint = v)} />
    <Field label="Website" type="url" value={website} onChange={(v) => (website = v)} />
    <Field
      label="Newsletter link"
      type="url"
      value={newsletter}
      helper="Shown on the Newsletter page when it has no text of its own."
      onChange={(v) => (newsletter = v)}
    />
    <Field
      label="Copyright text"
      multiline
      value={copyright}
      helper={`Leave empty for the standard text. You can use ${COPYRIGHT_PLACEHOLDERS}.`}
      onChange={(v) => (copyright = v)}
    />
    <Field
      label="Author bio"
      multiline
      value={bio}
      helper="Separate paragraphs with a blank line."
      onChange={(v) => (bio = v)}
    />
    <Field
      label="Also by"
      multiline
      value={alsoBy}
      helper="One book per line. Add the series after a bar: Title | Series."
      onChange={(v) => (alsoBy = v)}
    />
  </div>
  {#snippet footer()}
    {#if start}
      <Button variant="danger" disabled={busy} onclick={remove}>Delete profile</Button>
    {/if}
    <span class="pn-spacer"></span>
    <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
    <Button {busy} onclick={save}>Save profile</Button>
  {/snippet}
</Dialog>

<style>
  .pn-form {
    display: grid;
    gap: var(--space-s);
  }
  .pn-spacer {
    flex: 1;
  }
</style>
