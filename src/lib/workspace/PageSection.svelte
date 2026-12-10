<script lang="ts">
  import { Checkbox, Field, SegmentedControl, Select } from "$lib/ui";
  import type { Edition, MarginsIn, Paper, PrintPreview } from "./types";
  import {
    CUSTOM_TRIM,
    TRIM_SIZES,
    defaultCustomMargins,
    formatInches,
    parseInches,
    parseTrim,
    trimChoice,
  } from "./model";

  let {
    edition,
    preview,
    onChange,
  }: {
    edition: Edition & { kind: "paperback" | "hardcover" | "ingram" };
    /** The last layout, for the automatic margins it chose. */
    preview: PrintPreview | null;
    onChange: (patch: Partial<Edition>) => void;
  } = $props();

  const choice = $derived(trimChoice(edition.kind, edition.trim_size));
  let customTrim = $state(false);
  const showCustom = $derived(customTrim || choice === CUSTOM_TRIM);
  let trimDraft = $state("");
  let trimError = $state("");

  const trimOptions = $derived([
    ...TRIM_SIZES[edition.kind].map((o) => ({ value: o.value, label: o.label })),
    { value: CUSTOM_TRIM, label: "Custom size…" },
  ]);

  function chooseTrim(value: string) {
    if (value === CUSTOM_TRIM) {
      customTrim = true;
      trimDraft = edition.trim_size ?? "";
      return;
    }
    customTrim = false;
    trimError = "";
    onChange({ trim_size: value });
  }

  function typeTrim(raw: string) {
    trimDraft = raw;
    if (parseTrim(raw)) {
      trimError = "";
      onChange({ trim_size: raw.trim() });
    } else {
      trimError = "Enter width x height in inches, like 5.5x8.5.";
    }
  }

  const margins = $derived(edition.settings.custom_margins_in);
  const settings = $derived(edition.settings);

  function setAuto(auto: boolean) {
    onChange({
      settings: {
        ...settings,
        custom_margins_in: auto ? null : defaultCustomMargins(preview?.marginsIn ?? null),
      },
    });
  }

  function setMargin(side: keyof MarginsIn) {
    return (raw: string) => {
      const value = parseInches(raw);
      if (value === null || !margins) return;
      onChange({ settings: { ...settings, custom_margins_in: { ...margins, [side]: value } } });
    };
  }

  const hyphenation = $derived(
    settings.hyphenation === null ? "preset" : settings.hyphenation ? "on" : "off"
  );
</script>

<div class="pw-group">
  <h4 class="pw-label">Trim and paper</h4>
  <Select
    label="Trim size"
    value={showCustom ? CUSTOM_TRIM : choice}
    options={trimOptions}
    onChange={chooseTrim}
  />
  {#if showCustom}
    <Field
      label="Custom trim, inches"
      value={trimDraft || (edition.trim_size ?? "")}
      placeholder="5.5x8.5"
      error={trimError}
      helper="Width x height. Check that your printer offers it."
      onChange={typeTrim}
    />
  {/if}
  <SegmentedControl
    label="Paper"
    value={edition.paper ?? "cream"}
    options={[
      { value: "cream", label: "Cream" },
      { value: "white", label: "White" },
    ]}
    onChange={(v) => onChange({ paper: v as Paper })}
  />
  <Checkbox
    label="Bleed"
    helper="Adds 0.125 in on the outer edges. Only needed when images run off the page."
    checked={settings.bleed}
    onChange={(v) => onChange({ settings: { ...settings, bleed: v } })}
  />
</div>

<div class="pw-group">
  <h4 class="pw-label">Margins</h4>
  <Checkbox
    label="Automatic margins"
    helper="Follow the platform's table, with the gutter widening as the page count grows."
    checked={margins === null}
    onChange={setAuto}
  />
  {#if margins}
    <div class="pw-pair">
      <Field
        label="Top, in"
        type="number"
        value={String(margins.top)}
        onChange={setMargin("top")}
      />
      <Field
        label="Bottom, in"
        type="number"
        value={String(margins.bottom)}
        onChange={setMargin("bottom")}
      />
    </div>
    <div class="pw-pair">
      <Field
        label="Inside (gutter), in"
        type="number"
        value={String(margins.inside)}
        onChange={setMargin("inside")}
      />
      <Field
        label="Outside, in"
        type="number"
        value={String(margins.outside)}
        onChange={setMargin("outside")}
      />
    </div>
  {:else if preview}
    <p class="ws-help">
      Now: top {formatInches(preview.marginsIn.top)}, bottom {formatInches(
        preview.marginsIn.bottom
      )}, inside {formatInches(preview.marginsIn.inside)}, outside {formatInches(
        preview.marginsIn.outside
      )} for {preview.pageCount} pages.
    </p>
  {/if}
</div>

<div class="pw-group">
  <h4 class="pw-label">Text flow</h4>
  <Checkbox
    label="Strict widows and orphans"
    helper="Never leave a single line of a paragraph at the top or bottom of a page."
    checked={settings.strict_widows}
    onChange={(v) => onChange({ settings: { ...settings, strict_widows: v } })}
  />
  <SegmentedControl
    label="Hyphenation"
    value={hyphenation}
    options={[
      { value: "preset", label: "Preset" },
      { value: "on", label: "On" },
      { value: "off", label: "Off" },
    ]}
    onChange={(v) =>
      onChange({ settings: { ...settings, hyphenation: v === "preset" ? null : v === "on" } })}
  />
  <SegmentedControl
    label="Front matter page numbers"
    value={settings.front_matter_folios}
    options={[
      { value: "roman", label: "Roman (i, ii)" },
      { value: "unnumbered", label: "None" },
    ]}
    onChange={(v) =>
      onChange({
        settings: { ...settings, front_matter_folios: v as "roman" | "unnumbered" },
      })}
  />
</div>
