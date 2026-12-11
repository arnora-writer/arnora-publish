<script lang="ts">
  import { Button, Checkbox, Field, Notice, Select } from "$lib/ui";
  import type { Edition, NoteStyle, Preset, PresetSettings } from "./types";

  const NOTE_OPTIONS = [
    { value: "footnotes", label: "Footnotes at the foot of the page" },
    { value: "endnotes", label: "Notes after each chapter" },
  ];
  import {
    BUNDLED_FONTS,
    CHAPTER_NUMBER_STYLES,
    HEADING_ALIGNS,
    RUNNING_HEADS,
    SCENE_BREAKS,
    ebookSettings,
    editionPreset,
    effectiveSettings,
    isPrint,
    missingFonts,
    presetLabel,
    withOverride,
    withoutOverride,
  } from "./model";

  let {
    edition,
    presets,
    onChange,
  }: {
    edition: Edition;
    presets: Preset[];
    onChange: (patch: Partial<Edition>) => void;
  } = $props();

  const preset = $derived(editionPreset(edition, presets));
  const overrides = $derived(edition.settings.preset_overrides ?? {});
  const settings = $derived(preset ? effectiveSettings(preset.settings, overrides) : null);
  const missing = $derived(settings ? missingFonts(settings) : []);
  const overrideCount = $derived(Object.keys(overrides).length);
  const print = $derived(isPrint(edition.kind));

  const presetOptions = $derived(presets.map((p) => ({ value: p.id, label: presetLabel(p) })));

  function fontOptions(current: string) {
    const fonts = BUNDLED_FONTS.includes(current) ? BUNDLED_FONTS : [...BUNDLED_FONTS, current];
    return fonts.map((f) => ({
      value: f,
      label: BUNDLED_FONTS.includes(f) ? f : `${f} (not bundled)`,
    }));
  }

  function set<K extends keyof PresetSettings>(key: K, value: PresetSettings[K]) {
    if (!preset) return;
    onChange({
      settings: {
        ...edition.settings,
        preset_overrides: withOverride(overrides, preset.settings, key, value),
      },
    });
  }

  function reset(key?: keyof PresetSettings) {
    onChange({
      settings: {
        ...edition.settings,
        preset_overrides: key ? withoutOverride(overrides, key) : {},
      },
    });
  }

  function number(
    key: "body_size_pt" | "leading_pt" | "chapter_sink_in",
    min: number,
    max: number
  ) {
    return (raw: string) => {
      const value = Number(raw);
      if (raw.trim() !== "" && Number.isFinite(value) && value >= min && value <= max)
        set(key, value);
    };
  }

  const changed = (key: keyof PresetSettings) => key in overrides;
</script>

{#if !preset || !settings}
  <p class="ws-help">No presets are available.</p>
{:else}
  <div class="pw-group">
    <h4 class="pw-label">Preset</h4>
    <Select
      label="Imprint preset"
      value={preset.id}
      options={presetOptions}
      helper="A preset sets the fonts, chapter openers and running heads in one go."
      onChange={(id) => onChange({ preset_id: id })}
    />
    {#if missing.length}
      <Notice
        tone="warning"
        title="Fonts not bundled"
        message={`${missing.join(" and ")} ${missing.length === 1 ? "isn't" : "aren't"} bundled, so this preset can't lay out a print book. Choose bundled fonts below.`}
      />
    {/if}
    {#if overrideCount}
      <div class="pw-row">
        <span class="ws-help">
          {overrideCount}
          {overrideCount === 1 ? "setting differs" : "settings differ"} from the preset.
        </span>
        <Button variant="ghost" onclick={() => reset()}>Reset to preset</Button>
      </div>
    {/if}
  </div>

  <div class="pw-group">
    <h4 class="pw-label">Kind of book</h4>
    <Checkbox
      label="Poetry: keep every line as written"
      helper="Line breaks and blank lines between stanzas stay as you typed them, with no justification or indents, and long lines hang. For a book made from Word or Markdown before this update, run Update manuscript once to bring in its blank lines and line ends."
      checked={settings.verse ?? false}
      onChange={(v) => set("verse", v)}
    />
    {#if print && settings.verse}
      <Checkbox
        label="Run poems on"
        helper="Each poem follows the one before instead of starting a new page."
        checked={settings.run_on_chapters ?? false}
        onChange={(v) => set("run_on_chapters", v)}
      />
    {/if}
    {#if print}
      <Checkbox
        label="Large print"
        helper="Preflight checks that the body text is at least 16pt."
        checked={settings.large_print ?? false}
        onChange={(v) => set("large_print", v)}
      />
      <Checkbox
        label="Compact margins"
        helper="Margins nearer the platform's minimums, for small trims such as 5 × 8. Custom margins on the Page section still win."
        checked={settings.compact_margins ?? false}
        onChange={(v) => set("compact_margins", v)}
      />
      <Select
        label={changed("notes") ? "Notes (changed)" : "Notes"}
        value={settings.notes ?? "footnotes"}
        options={NOTE_OPTIONS}
        helper="Where footnotes and endnotes from the manuscript are printed. The ebook always links them to a list at the end of each chapter."
        onChange={(v) => set("notes", v as NoteStyle)}
      />
    {/if}
  </div>

  <div class="pw-group">
    <h4 class="pw-label">Type</h4>
    <div class="pw-pair">
      <Select
        label={changed("body_font") ? "Body font (changed)" : "Body font"}
        value={settings.body_font}
        options={fontOptions(settings.body_font)}
        onChange={(v) => set("body_font", v)}
      />
      <Select
        label={changed("heading_font") ? "Heading font (changed)" : "Heading font"}
        value={settings.heading_font}
        options={fontOptions(settings.heading_font)}
        onChange={(v) => set("heading_font", v)}
      />
    </div>
    {#if print}
      <div class="pw-pair">
        <Field
          label={changed("body_size_pt") ? "Body size, pt (changed)" : "Body size, pt"}
          type="number"
          value={String(settings.body_size_pt)}
          helper="8 to 16"
          onChange={number("body_size_pt", 8, 16)}
        />
        <Field
          label={changed("leading_pt") ? "Leading, pt (changed)" : "Leading, pt"}
          type="number"
          value={String(settings.leading_pt)}
          helper="Line spacing, 9 to 24"
          onChange={number("leading_pt", 9, 24)}
        />
      </div>
    {/if}
    <Checkbox
      label="Justify paragraphs"
      checked={settings.justify}
      onChange={(v) => set("justify", v)}
    />
    {#if !print}
      <Checkbox
        label="Embed fonts in the EPUB"
        helper="Off keeps the reader's own font, which most readers prefer. On embeds the bundled fonts above, and readers can still switch."
        checked={ebookSettings(edition).embed_fonts}
        onChange={(v) =>
          onChange({
            settings: {
              ...edition.settings,
              ebook: { ...ebookSettings(edition), embed_fonts: v },
            },
          })}
      />
    {/if}
  </div>

  <div class="pw-group">
    <h4 class="pw-label">Chapter openers</h4>
    <Select
      label="Chapter number"
      value={settings.chapter_number_style}
      options={CHAPTER_NUMBER_STYLES}
      onChange={(v) => set("chapter_number_style", v as PresetSettings["chapter_number_style"])}
    />
    <Select
      label="Heading alignment"
      value={settings.heading_align}
      options={HEADING_ALIGNS}
      onChange={(v) => set("heading_align", v as PresetSettings["heading_align"])}
    />
    {#if print}
      <Field
        label={changed("chapter_sink_in") ? "Chapter sink, in (changed)" : "Chapter sink, in"}
        type="number"
        value={String(settings.chapter_sink_in)}
        helper="Space above the chapter heading, 0 to 4 inches"
        onChange={number("chapter_sink_in", 0, 4)}
      />
    {/if}
    <Checkbox
      label="Drop cap"
      helper="A large first letter on each chapter's opening paragraph."
      checked={settings.drop_cap}
      onChange={(v) => set("drop_cap", v)}
    />
    <Checkbox
      label="Small caps lead-in"
      helper="Set the first words of each chapter in small caps."
      checked={settings.small_caps_lead_in}
      onChange={(v) => set("small_caps_lead_in", v)}
    />
    {#if print}
      <Checkbox
        label="Chapters start on a right-hand page"
        checked={settings.chapters_start_recto}
        onChange={(v) => set("chapters_start_recto", v)}
      />
    {/if}
  </div>

  <div class="pw-group">
    <h4 class="pw-label">Scene breaks and running heads</h4>
    <Select
      label="Scene break ornament"
      value={settings.scene_break_glyph}
      options={(SCENE_BREAKS.includes(settings.scene_break_glyph)
        ? SCENE_BREAKS
        : [settings.scene_break_glyph, ...SCENE_BREAKS]
      ).map((g) => ({ value: g, label: g }))}
      onChange={(v) => set("scene_break_glyph", v)}
    />
    {#if print}
      <Select
        label="Running heads"
        value={settings.running_heads}
        options={RUNNING_HEADS}
        onChange={(v) => set("running_heads", v as PresetSettings["running_heads"])}
      />
      <Checkbox
        label="Small caps running heads"
        checked={settings.small_caps_running_heads}
        onChange={(v) => set("small_caps_running_heads", v)}
      />
    {/if}
  </div>
{/if}
