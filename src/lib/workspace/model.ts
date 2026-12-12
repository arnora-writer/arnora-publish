/**
 * Pure helpers for the Publish workspace: edition and matter vocabularies,
 * trim sizes, preset overrides, page spreads and small parsing helpers.
 * Kept free of Svelte and Tauri so they are unit tested directly.
 */
import type {
  AlsoByEntry,
  CoverSpec,
  CoverSettings,
  EbookSettings,
  Edition,
  EditionKind,
  EpubReport,
  IssueFix,
  MarginsIn,
  MatterItem,
  MatterKind,
  Placement,
  PreflightIssue,
  Preset,
  Series,
  SeriesBook,
  PresetSettings,
  PrintFlags,
  PrintKind,
  Store,
} from "./types";

// ============================================================================
// Editions
// ============================================================================

export interface EditionKindInfo {
  kind: EditionKind;
  label: string;
  /** Name given to a new edition of this kind. */
  defaultName: string;
  description: string;
}

export const EDITION_KINDS: EditionKindInfo[] = [
  {
    kind: "paperback",
    label: "KDP paperback",
    defaultName: "KDP Paperback",
    description: "KDP print-on-demand paperback PDF",
  },
  {
    kind: "hardcover",
    label: "KDP hardcover",
    defaultName: "KDP Hardcover",
    description: "KDP case-laminate hardcover PDF",
  },
  {
    kind: "ingram",
    label: "IngramSpark",
    defaultName: "IngramSpark",
    description: "IngramSpark paperback or hardcover PDF",
  },
  {
    kind: "lulu_paperback",
    label: "Lulu paperback",
    defaultName: "Lulu Paperback",
    description: "Lulu perfect-bound paperback PDF",
  },
  {
    kind: "lulu_hardcover",
    label: "Lulu hardcover",
    defaultName: "Lulu Hardcover",
    description: "Lulu casewrap hardcover PDF",
  },
  {
    kind: "bn_paperback",
    label: "B&N Press paperback",
    defaultName: "B&N Paperback",
    description: "Barnes & Noble Press paperback PDF",
  },
  {
    kind: "bn_hardcover",
    label: "B&N Press hardcover",
    defaultName: "B&N Hardcover",
    description: "Barnes & Noble Press printed-case hardcover PDF",
  },
  {
    kind: "d2d_paperback",
    label: "D2D Print",
    defaultName: "D2D Print",
    description: "Draft2Digital Print paperback PDF (black and white)",
  },
  {
    kind: "epub",
    label: "EPUB",
    defaultName: "Ebook",
    description: "Retail EPUB 3 for KDP, Draft2Digital, Apple and Kobo",
  },
];

export function kindInfo(kind: EditionKind): EditionKindInfo {
  return EDITION_KINDS.find((info) => info.kind === kind) ?? EDITION_KINDS[0];
}

export function isPrint(kind: EditionKind): kind is PrintKind {
  return kind !== "epub";
}

/** A name for a new edition of `kind` that no existing edition uses. */
export function uniqueEditionName(kind: EditionKind, editions: Edition[]): string {
  const base = kindInfo(kind).defaultName;
  const taken = new Set(editions.map((e) => e.name.trim().toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  let n = 2;
  while (taken.has(`${base} ${n}`.toLowerCase())) n++;
  return `${base} ${n}`;
}

// ============================================================================
// Trim sizes
// ============================================================================

export interface TrimOption {
  value: string;
  label: string;
}

const trim = (value: string, label: string): TrimOption => ({ value, label });

/** Common fiction trims each platform offers, in inches (width x height). */
export const TRIM_SIZES: Record<PrintKind, TrimOption[]> = {
  paperback: [
    trim("5x8", "5 × 8 in"),
    trim("5.06x7.81", "5.06 × 7.81 in"),
    trim("5.25x8", "5.25 × 8 in"),
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("6x9", "6 × 9 in"),
    trim("6.14x9.21", "6.14 × 9.21 in"),
  ],
  hardcover: [
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("6x9", "6 × 9 in"),
    trim("6.14x9.21", "6.14 × 9.21 in"),
    trim("7x10", "7 × 10 in"),
  ],
  ingram: [
    trim("5x8", "5 × 8 in"),
    trim("5.25x8", "5.25 × 8 in"),
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("6x9", "6 × 9 in"),
    trim("6.14x9.21", "6.14 × 9.21 in"),
  ],
  lulu_paperback: [
    trim("4.25x6.875", "4.25 × 6.875 in (pocketbook)"),
    trim("5x8", "5 × 8 in"),
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("5.83x8.27", "A5 (5.83 × 8.27 in)"),
    trim("6x9", "6 × 9 in"),
    trim("6.14x9.21", "6.14 × 9.21 in"),
  ],
  lulu_hardcover: [
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("5.83x8.27", "A5 (5.83 × 8.27 in)"),
    trim("6x9", "6 × 9 in"),
    trim("6.14x9.21", "6.14 × 9.21 in"),
    trim("7x10", "7 × 10 in"),
  ],
  bn_paperback: [
    trim("5x8", "5 × 8 in"),
    trim("5.06x7.81", "5.06 × 7.81 in"),
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("6x9", "6 × 9 in"),
    trim("6.14x9.21", "6.14 × 9.21 in"),
  ],
  bn_hardcover: [
    trim("5x8", "5 × 8 in"),
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("6x9", "6 × 9 in"),
    trim("6.14x9.21", "6.14 × 9.21 in"),
    trim("7x10", "7 × 10 in"),
  ],
  d2d_paperback: [
    trim("5x8", "5 × 8 in"),
    trim("5.25x8", "5.25 × 8 in"),
    trim("5.5x8.5", "5.5 × 8.5 in"),
    trim("6x9", "6 × 9 in"),
    trim("7.5x9.25", "7.5 × 9.25 in"),
  ],
};

export const CUSTOM_TRIM = "custom";

/** Parse `"6x9"` or `"5.5 × 8.5"` into inches, as the backend does. */
export function parseTrim(raw: string | null | undefined): [number, number] | null {
  if (!raw) return null;
  const parts = raw.split(/[xX×]/);
  if (parts.length !== 2) return null;
  const [w, h] = parts.map((p) => Number(p.trim()));
  if (!parts.every((p) => p.trim() !== "") || !(w > 0) || !(h > 0)) return null;
  if (!Number.isFinite(w) || !Number.isFinite(h)) return null;
  return [w, h];
}

/** The trim option an edition's trim size matches, or `custom`. */
export function trimChoice(kind: EditionKind, trimSize: string | null): string {
  if (!isPrint(kind)) return CUSTOM_TRIM;
  const parsed = parseTrim(trimSize);
  const match = TRIM_SIZES[kind].find((option) => {
    const size = parseTrim(option.value)!;
    return parsed !== null && size[0] === parsed[0] && size[1] === parsed[1];
  });
  return match?.value ?? CUSTOM_TRIM;
}

// ============================================================================
// Margins
// ============================================================================

/** Starting custom margins when a writer turns automatic margins off. */
export function defaultCustomMargins(pageCountHint: MarginsIn | null): MarginsIn {
  return pageCountHint
    ? { ...pageCountHint }
    : { top: 0.75, bottom: 0.75, inside: 0.75, outside: 0.5 };
}

/** Read an inch value from a text field; `null` when it isn't a usable number. */
export function parseInches(raw: string): number | null {
  const value = Number(raw.trim());
  if (raw.trim() === "" || !Number.isFinite(value) || value < 0 || value > 3) return null;
  return value;
}

export function formatInches(value: number): string {
  return `${Number(value.toFixed(3))}″`;
}

// ============================================================================
// Presets and overrides
// ============================================================================

/** Fonts bundled with the print renderer (and embeddable in EPUBs). */
export const BUNDLED_FONTS = [
  "EB Garamond",
  "Cormorant Garamond",
  "Spectral",
  "Libre Baskerville",
  "Literata",
];

export function presetLabel(preset: Preset): string {
  if (preset.imprint && preset.imprint !== preset.name) return `${preset.name} (${preset.imprint})`;
  return preset.name;
}

/** The fonts a preset needs that aren't bundled yet. */
export function missingFonts(settings: PresetSettings): string[] {
  return [...new Set([settings.body_font, settings.heading_font])].filter(
    (font) => !BUNDLED_FONTS.includes(font)
  );
}

/** The preset an edition uses: its own, else the first built-in. */
export function editionPreset(edition: Edition, presets: Preset[]): Preset | undefined {
  return (
    presets.find((p) => p.id === edition.preset_id) ?? presets.find((p) => p.builtin) ?? presets[0]
  );
}

/** The preset's settings with the edition's overrides applied. */
/** Preset switches added after 0.2.0; presets saved earlier lack them. */
const LATER_SWITCHES: Partial<PresetSettings> = {
  large_print: false,
  compact_margins: false,
  verse: false,
  run_on_chapters: false,
  notes: "footnotes",
};

export function effectiveSettings(
  preset: PresetSettings,
  overrides: Partial<PresetSettings>
): PresetSettings {
  const merged = { ...LATER_SWITCHES, ...preset };
  for (const key of Object.keys(overrides) as (keyof PresetSettings)[]) {
    if (key in merged && overrides[key] !== undefined && overrides[key] !== null) {
      (merged as Record<string, unknown>)[key] = overrides[key];
    }
  }
  return merged;
}

/**
 * Set one override. A value equal to the preset's own removes the override,
 * so switching presets later isn't pinned to stale values.
 */
export function withOverride<K extends keyof PresetSettings>(
  overrides: Partial<PresetSettings>,
  preset: PresetSettings,
  key: K,
  value: PresetSettings[K]
): Partial<PresetSettings> {
  const next = { ...overrides };
  if ({ ...LATER_SWITCHES, ...preset }[key] === value) delete next[key];
  else next[key] = value;
  return next;
}

export function withoutOverride(
  overrides: Partial<PresetSettings>,
  key: keyof PresetSettings
): Partial<PresetSettings> {
  const next = { ...overrides };
  delete next[key];
  return next;
}

export const CHAPTER_NUMBER_STYLES = [
  { value: "word", label: "Words (Chapter One)" },
  { value: "numeral", label: "Numerals (1)" },
  { value: "ornament", label: "Ornament only" },
  { value: "none", label: "No number" },
];

export const HEADING_ALIGNS = [
  { value: "center", label: "Centered" },
  { value: "left", label: "Left" },
];

export const RUNNING_HEADS = [
  { value: "author_title", label: "Author and title" },
  { value: "title_chapter", label: "Title and chapter" },
  { value: "none", label: "None" },
];

export const SCENE_BREAKS = ["* * *", "⁂", "❦", "◆", "~"];

// ============================================================================
// Matter
// ============================================================================

export interface MatterKindInfo {
  kind: MatterKind;
  label: string;
  /** Laid out by the renderer; there is nothing to write. */
  generated: boolean;
  /** What an empty item falls back to, if anything. */
  fallback?: string;
}

export const MATTER_KINDS: MatterKindInfo[] = [
  { kind: "half-title", label: "Half title", generated: true },
  { kind: "title", label: "Title page", generated: true },
  {
    kind: "copyright",
    label: "Copyright",
    generated: false,
    fallback: "Leave it empty to use the pen-name profile's copyright text.",
  },
  { kind: "dedication", label: "Dedication", generated: false },
  { kind: "epigraph", label: "Epigraph", generated: false },
  { kind: "contents", label: "Contents", generated: true },
  {
    kind: "also-by",
    label: "Also by",
    generated: false,
    fallback:
      "Leave it empty to list the pen name's series in reading order, then the books typed into its profile.",
  },
  {
    kind: "also-in-series",
    label: "Also in this series",
    generated: false,
    fallback: "Leave it empty to list the other books in this book's series, in reading order.",
  },
  { kind: "acknowledgments", label: "Acknowledgments", generated: false },
  {
    kind: "about-author",
    label: "About the author",
    generated: false,
    fallback: "Leave it empty to use the pen-name profile's bio.",
  },
  {
    kind: "newsletter",
    label: "Newsletter",
    generated: false,
    fallback:
      "Leave it empty to use the series' newsletter text, or else the profile's newsletter link.",
  },
  { kind: "custom", label: "Custom page", generated: false },
];

export function matterInfo(kind: MatterKind): MatterKindInfo {
  return MATTER_KINDS.find((info) => info.kind === kind) ?? MATTER_KINDS[MATTER_KINDS.length - 1];
}

export function matterLabel(item: MatterItem): string {
  const title = item.title?.trim();
  return title ? title : matterInfo(item.kind).label;
}

/** A typical novel's matter, in reading order. */
export const STANDARD_MATTER: { kind: MatterKind; placement: Placement }[] = [
  { kind: "half-title", placement: "front" },
  { kind: "also-by", placement: "front" },
  { kind: "title", placement: "front" },
  { kind: "copyright", placement: "front" },
  { kind: "dedication", placement: "front" },
  { kind: "contents", placement: "front" },
  { kind: "acknowledgments", placement: "back" },
  { kind: "about-author", placement: "back" },
  { kind: "newsletter", placement: "back" },
];

/** The standard pages the book has no page of that kind for yet. */
export function missingStandard(items: MatterItem[]): { kind: MatterKind; placement: Placement }[] {
  return STANDARD_MATTER.filter((s) => !items.some((m) => m.kind === s.kind));
}

/**
 * Ids of one placement's items in the standard reading order. Pages of a
 * standard kind sort by STANDARD_MATTER; any other page stays right after the
 * page it follows now.
 */
export function standardOrder(items: MatterItem[], placement: Placement): string[] {
  let rank = -1;
  const ranked = matterIn(items, placement).map((item, index) => {
    const at = STANDARD_MATTER.findIndex((s) => s.kind === item.kind);
    if (at >= 0) rank = at;
    return { id: item.id, rank, index };
  });
  ranked.sort((a, b) => a.rank - b.rank || a.index - b.index);
  return ranked.map((r) => r.id);
}

/** Matter items in one placement, in order. */
export function matterIn(items: MatterItem[], placement: Placement): MatterItem[] {
  return items.filter((m) => m.placement === placement).sort((a, b) => a.position - b.position);
}

/** Move `id` to `toIndex` within its list, returning the new id order. */
export function moveId(ids: string[], id: string, toIndex: number): string[] {
  const from = ids.indexOf(id);
  if (from < 0) return ids;
  const next = ids.filter((x) => x !== id);
  next.splice(Math.max(0, Math.min(toIndex, next.length)), 0, id);
  return next;
}

/** Whether a matter item appears in an edition. */
export function inEdition(item: MatterItem, editionId: string): boolean {
  return item.all_editions || item.edition_ids.includes(editionId);
}

/** Toggle a matter item in one edition, expanding "all editions" first. */
export function toggleEdition(
  item: MatterItem,
  editionId: string,
  allEditionIds: string[]
): Pick<MatterItem, "all_editions" | "edition_ids"> {
  const current = item.all_editions ? [...allEditionIds] : [...item.edition_ids];
  const next = current.includes(editionId)
    ? current.filter((id) => id !== editionId)
    : [...current, editionId];
  const everywhere = allEditionIds.length > 0 && allEditionIds.every((id) => next.includes(id));
  return everywhere
    ? { all_editions: true, edition_ids: [] }
    : { all_editions: false, edition_ids: allEditionIds.filter((id) => next.includes(id)) };
}

// ============================================================================
// Preview
// ============================================================================

/**
 * Facing spreads: page 1 is a recto on its own, then 2–3, 4–5 and so on.
 * `null` is an empty slot.
 */
export function spreads(pageCount: number): [number | null, number | null][] {
  if (pageCount < 1) return [];
  const out: [number | null, number | null][] = [[null, 1]];
  for (let left = 2; left <= pageCount; left += 2) {
    out.push([left, left + 1 <= pageCount ? left + 1 : null]);
  }
  return out;
}

/** Page numbers 1..n that have no image yet, among those wanted. */
export function missingPages(wanted: Iterable<number>, have: Map<number, unknown>): number[] {
  return [...new Set(wanted)].filter((n) => n >= 1 && !have.has(n)).sort((a, b) => a - b);
}

/** Device widths for the ebook preview, in CSS pixels. */
export const EBOOK_DEVICES = [
  { value: "phone", label: "Phone", width: 375 },
  { value: "ereader", label: "E-reader", width: 600 },
  { value: "tablet", label: "Tablet", width: 820 },
];

export function deviceWidth(device: string): number {
  return (EBOOK_DEVICES.find((d) => d.value === device) ?? EBOOK_DEVICES[1]).width;
}

export const DEFAULT_EBOOK: EbookSettings = {
  description: null,
  subjects: [],
  rights: null,
  cover_image_path: null,
  embed_fonts: false,
  accessibility_summary: null,
  store: "generic",
  page_numbers_from: null,
  kobo_copy: false,
};

export interface StoreInfo {
  value: Store;
  label: string;
  /** What tuning for this store changes, in a sentence. */
  help: string;
}

export const STORES: StoreInfo[] = [
  {
    value: "generic",
    label: "Every store",
    help: "One EPUB for Draft2Digital and any other store, checked against the strictest cover rules.",
  },
  {
    value: "kindle",
    label: "Kindle (KDP)",
    help: "Checks KDP's cover rules. A cover inside the EPUB stays out of the reading order, as KDP takes the cover separately.",
  },
  {
    value: "apple",
    label: "Apple Books",
    help: "Checks Apple's cover (1400 px, RGB) and image limits, and tells Apple Books to use embedded fonts.",
  },
  {
    value: "kobo",
    label: "Kobo",
    help: "Checks Kobo's cover shape (about 3:4) and its 10 MB limit per chapter file.",
  },
  {
    value: "google",
    label: "Google Play Books",
    help: "Checks that every image is a type Google Play Books reads.",
  },
];

export function storeInfo(store: Store | undefined): StoreInfo {
  return STORES.find((s) => s.value === store) ?? STORES[0];
}

/** An edition's ebook settings, with defaults for rows saved before Phase 4. */
export function ebookSettings(edition: Edition): EbookSettings {
  return { ...DEFAULT_EBOOK, ...(edition.settings.ebook ?? {}) };
}

/** Matches the Rust `CoverSettings` default. */
export const DEFAULT_COVER: CoverSettings = {
  front_image_path: null,
  back_image_path: null,
  background: "#22262e",
  text_colour: "#f5f1ea",
  blurb: "",
  spine_text: true,
  spine_title: null,
  spine_author: null,
  spine_logo_path: null,
  author_photo_path: null,
};

export function coverSettings(edition: Edition): CoverSettings {
  return { ...DEFAULT_COVER, ...(edition.settings.cover ?? {}) };
}

/** A colour the cover accepts: `#rgb` or `#rrggbb`. */
export function isCoverColour(value: string): boolean {
  return /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(value.trim());
}

/** One subject per line; blank lines dropped. */
export function parseSubjects(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
}

/** The last part of a file path, for showing a chosen file. */
export function fileNameOf(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

/** Empty text fields store `null`, as the backend expects. */
export function optionalText(value: string): string | null {
  const trimmed = value.trim();
  return trimmed ? value : null;
}

/** A call that runs `fn` once `ms` after the last call; `flush` runs it now. */
export function debounce<A extends unknown[]>(fn: (...args: A) => void, ms: number) {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let pending: A | null = null;
  const run = () => {
    timer = null;
    const args = pending;
    pending = null;
    if (args) fn(...args);
  };
  const call = (...args: A) => {
    pending = args;
    if (timer) clearTimeout(timer);
    timer = setTimeout(run, ms);
  };
  call.flush = () => {
    if (timer) clearTimeout(timer);
    run();
  };
  call.cancel = () => {
    if (timer) clearTimeout(timer);
    timer = null;
    pending = null;
  };
  return call;
}

// ============================================================================
// Pen-name profile text fields
// ============================================================================

/** Bio HTML as plain paragraphs separated by blank lines, for a textarea. */
export function htmlToParagraphs(html: string | null): string {
  if (!html) return "";
  return html
    .replace(/<br\s*\/?>/gi, "\n")
    .split(/<\/p>/i)
    .map((p) =>
      p
        .replace(/<[^>]*>/g, "")
        .replace(/&nbsp;/g, " ")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&quot;/g, '"')
        .replace(/&#39;/g, "'")
        .replace(/&amp;/g, "&")
        .trim()
    )
    .filter(Boolean)
    .join("\n\n");
}

/** Paragraphs separated by blank lines back to HTML; `null` when empty. */
export function paragraphsToHtml(text: string): string | null {
  const paragraphs = text
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .filter(Boolean);
  if (!paragraphs.length) return null;
  const esc = (s: string) =>
    s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  return paragraphs.map((p) => `<p>${esc(p).replace(/\n/g, "<br>")}</p>`).join("");
}

/** One book per line: `Title | Series`. */
export function alsoByToText(entries: AlsoByEntry[]): string {
  return entries.map((e) => (e.series ? `${e.title} | ${e.series}` : e.title)).join("\n");
}

export function textToAlsoBy(text: string, previous: AlsoByEntry[] = []): AlsoByEntry[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const [title, ...rest] = line.split("|");
      const series = rest.join("|").trim() || null;
      const t = title.trim();
      const url = previous.find((p) => p.title === t)?.url ?? null;
      return { title: t, series, url };
    })
    .filter((e) => e.title);
}

/** One book per line: `Title | Number | Link`. */
export function seriesBooksToText(books: SeriesBook[]): string {
  return books
    .map((b) => {
      const parts = [b.title, b.number ?? "", b.url ?? ""];
      while (parts.length > 1 && !parts[parts.length - 1]) parts.pop();
      return parts.join(" | ");
    })
    .join("\n");
}

/** Books made in the app keep their ids when their line keeps its title. */
export function textToSeriesBooks(text: string, previous: SeriesBook[] = []): SeriesBook[] {
  return text
    .split("\n")
    .map((line) => line.split("|").map((part) => part.trim()))
    .filter(([title]) => title)
    .map(([title, number, url]) => ({
      book_id:
        previous.find((p) => p.book_id && p.title.toLowerCase() === title.toLowerCase())?.book_id ??
        null,
      title,
      number: number || null,
      url: url || null,
    }));
}

/** A new, unsaved series. */
export function newSeries(name: string, penNameId: string | null): Series {
  const now = new Date().toISOString();
  return {
    id: crypto.randomUUID(),
    name,
    pen_name_profile_id: penNameId,
    title_line: null,
    newsletter_html: null,
    books: [],
    created_at: now,
    modified_at: now,
  };
}

export const SERIES_LINE_DEFAULT = "Book {number} of {series}";

export const COPYRIGHT_PLACEHOLDERS = "{year}, {pen_name}, {imprint} and {isbn}";

// ============================================================================
// Preflight and cover spec
// ============================================================================

/** Errors first, then warnings, each in page order (book-wide ones first). */
export function sortIssues(issues: PreflightIssue[]): PreflightIssue[] {
  const rank = (i: PreflightIssue) => (i.severity === "error" ? 0 : 1);
  return [...issues].sort((a, b) => rank(a) - rank(b) || (a.page ?? 0) - (b.page ?? 0));
}

export function errorCount(issues: PreflightIssue[]): number {
  return issues.filter((i) => i.severity === "error").length;
}

/** An ebook's preflight after export: EPUBCheck errors join as errors. */
export function ebookIssues(
  preflight: PreflightIssue[],
  report: EpubReport | null
): PreflightIssue[] {
  if (!report) return preflight;
  const issues: PreflightIssue[] = report.warnings.map((message) => ({
    severity: "warning",
    code: "epub",
    message,
    page: null,
  }));
  const check = report.epubcheck;
  if (check && check.errors + check.fatal > 0) {
    const n = check.errors + check.fatal;
    issues.unshift({
      severity: "error",
      code: "epubcheck",
      message: `EPUBCheck ${check.version} found ${n} ${n === 1 ? "error" : "errors"}. Stores will reject the file until they're fixed.`,
      page: null,
    });
  }
  return issues;
}

/** "2 errors and 3 warnings", "1 warning", or "" for none. */
export function issueSummary(issues: PreflightIssue[]): string {
  const errors = errorCount(issues);
  const warnings = issues.length - errors;
  const part = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  return [errors && part(errors, "error"), warnings && part(warnings, "warning")]
    .filter(Boolean)
    .join(" and ");
}

/** "12.926 × 9.25 in, spine 0.676 in" (with "estimate" when it is one). */
export function coverSummary(spec: CoverSpec): string {
  const n = (x: number) => String(Number(x.toFixed(3)));
  return `Full cover ${n(spec.fullWidthIn)} × ${n(spec.fullHeightIn)} in, spine ${n(spec.spineWidthIn)} in${spec.spineExact ? "" : " (estimate)"}`;
}

// ---- Page review ----

export type MarkerFilter = "all" | "errors" | "off";

/** The issues a page review marks on the pages, by page, for a filter. */
export function pageMarkers(
  issues: PreflightIssue[],
  filter: MarkerFilter
): Map<number, PreflightIssue[]> {
  const byPage = new Map<number, PreflightIssue[]>();
  if (filter === "off") return byPage;
  for (const issue of issues) {
    if (issue.page === null) continue;
    if (filter === "errors" && issue.severity !== "error") continue;
    byPage.set(issue.page, [...(byPage.get(issue.page) ?? []), issue]);
  }
  return byPage;
}

/** Pages with a marked problem, in order. */
export function problemPages(markers: Map<number, PreflightIssue[]>): number[] {
  return [...markers.keys()].sort((a, b) => a - b);
}

/**
 * The next (`step` 1) or previous (`step` -1) problem page from `current`,
 * wrapping round; `null` when there are none.
 */
export function stepProblem(pages: number[], current: number | null, step: 1 | -1): number | null {
  if (!pages.length) return null;
  if (current === null) return step === 1 ? pages[0] : pages[pages.length - 1];
  if (step === 1) return pages.find((p) => p > current) ?? pages[0];
  return [...pages].reverse().find((p) => p < current) ?? pages[pages.length - 1];
}

/** The button text for an issue's fix. */
export function fixLabel(fix: IssueFix): string {
  switch (fix.kind) {
    case "ornament":
      return "Use an ornament for this break";
  }
}

/** The print flags with an issue's fix applied, from the scene's current flags. */
export function applyFix(fix: IssueFix, current: PrintFlags[]): PrintFlags {
  const existing = current.find((f) => f.target === "scene" && f.target_id === fix.sceneId);
  const overrides = existing?.overrides ?? { start_on_recto: null, drop_cap: null, ornament: null };
  return { target: "scene", target_id: fix.sceneId, overrides: { ...overrides, ornament: true } };
}
