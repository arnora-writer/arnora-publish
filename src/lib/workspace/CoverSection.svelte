<script lang="ts">
  import { untrack } from "svelte";
  import { Button, Checkbox, Field } from "$lib/ui";
  import { open } from "@tauri-apps/plugin-dialog";
  import type { CoverSettings, Edition } from "./types";
  import type { FoundPicture } from "$lib/api/types";
  import { coverSettings, fileNameOf, isCoverColour, optionalText } from "./model";

  let {
    edition,
    coverPicture = null,
    onChange,
    onError,
  }: {
    edition: Edition;
    /** The cover picture the manuscript opens with: the front art when none is chosen. */
    coverPicture?: FoundPicture | null;
    onChange: (patch: Partial<Edition>) => void;
    onError: (message: string) => void;
  } = $props();

  type ArtKey = "front_image_path" | "back_image_path" | "spine_logo_path" | "author_photo_path";
  const ART: { key: ArtKey; label: string; empty: string; choose: string }[] = [
    {
      key: "front_image_path",
      label: "Front art",
      empty:
        "Needed. The finished front, title and all, at 300 ppi: it fills the front panel and its bleed.",
      choose: "Choose front art…",
    },
    {
      key: "back_image_path",
      label: "Back art",
      empty: "Optional. Without it the back and spine use the background colour.",
      choose: "Choose back art…",
    },
    {
      key: "spine_logo_path",
      label: "Spine logo",
      empty: "Optional. A small imprint mark at the foot of the spine.",
      choose: "Choose logo…",
    },
    {
      key: "author_photo_path",
      label: "Author photo",
      empty: "Optional. Placed at the foot of the back, beside the barcode area.",
      choose: "Choose photo…",
    },
  ];

  const cover = $derived(coverSettings(edition));
  // Colours are typed as text and saved only once they're valid. The section
  // is remounted for each edition, so the first value is the one to keep.
  const initial = untrack(() => coverSettings(edition));
  let background = $state(initial.background);
  let textColour = $state(initial.text_colour);

  function set(patch: Partial<CoverSettings>) {
    onChange({ settings: { ...edition.settings, cover: { ...cover, ...patch } } });
  }

  function setColour(key: "background" | "text_colour", value: string) {
    if (key === "background") background = value;
    else textColour = value;
    if (isCoverColour(value)) set({ [key]: value.trim() });
  }

  async function choose(key: ArtKey, label: string) {
    try {
      const picked = await open({
        multiple: false,
        directory: false,
        filters: [{ name: label, extensions: ["jpg", "jpeg", "png"] }],
      });
      if (typeof picked === "string") set({ [key]: picked });
    } catch (error) {
      onError(`Couldn't choose the ${label.toLowerCase()}: ${error}`);
    }
  }
</script>

<div class="pw-group pw-first">
  <p class="ws-help">
    The cover builder lays your art around the spine at the platform's exact size. It never designs
    the front: bring finished front art and it adds the spine, the back text and the bleed. The
    barcode area stays blank for the platform's barcode.
  </p>
</div>

{#each ART as art (art.key)}
  <div class="pw-group" data-testid={`cover-${art.key}`}>
    <h4 class="pw-label">{art.label}</h4>
    <p class="ws-help">
      {#if cover[art.key]}<code class="pw-path">{fileNameOf(cover[art.key]!)}</code
        >{:else if art.key === "front_image_path" && coverPicture}<span
          data-testid="cover-manuscript-front"
          >The cover picture from the manuscript ({coverPicture.name}, {coverPicture.width_px} × {coverPicture.height_px}
          px). For print it should be the finished front at 300 ppi; choose another if it's smaller.</span
        >{:else}{art.empty}{/if}
    </p>
    <div class="pw-row">
      <Button variant="secondary" onclick={() => choose(art.key, art.label)}
        >{cover[art.key] ? "Choose another…" : art.choose}</Button
      >
      {#if cover[art.key]}
        <Button variant="ghost" onclick={() => set({ [art.key]: null })}
          >Remove {art.label.toLowerCase()}</Button
        >
      {/if}
    </div>
  </div>
{/each}

<div class="pw-group">
  <h4 class="pw-label">Back cover</h4>
  <Field
    label="Back cover text"
    multiline
    value={cover.blurb}
    helper="Plain text. A blank line starts a new paragraph; the first paragraph is set larger, as a tagline."
    onChange={(v) => set({ blurb: v })}
  />
  <div class="pw-row">
    <Field
      label="Background colour"
      value={background}
      helper="Back and spine, as #rrggbb."
      error={isCoverColour(background) ? "" : "Use a colour like #22262e."}
      onChange={(v) => setColour("background", v)}
    />
    <Field
      label="Text colour"
      value={textColour}
      helper="Back and spine text."
      error={isCoverColour(textColour) ? "" : "Use a colour like #f5f1ea."}
      onChange={(v) => setColour("text_colour", v)}
    />
  </div>
</div>

<div class="pw-group">
  <h4 class="pw-label">Spine</h4>
  <Checkbox
    label="Put the title and author on the spine"
    checked={cover.spine_text}
    helper="Left off automatically when the book is too thin for the platform's spine text."
    onChange={(checked) => set({ spine_text: checked })}
  />
  {#if cover.spine_text}
    <Field
      label="Spine title"
      value={cover.spine_title ?? ""}
      placeholder={edition.title ?? ""}
      helper="Leave blank to use the book's title. A shorter form often reads better."
      onChange={(v) => set({ spine_title: optionalText(v) })}
    />
    <Field
      label="Spine author"
      value={cover.spine_author ?? ""}
      helper="Leave blank to use the pen name."
      onChange={(v) => set({ spine_author: optionalText(v) })}
    />
  {/if}
</div>
