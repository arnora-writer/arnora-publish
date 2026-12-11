/**
 * Publish workspace types, mirroring the Rust structs in
 * `src-tauri/src/db/publish/models.rs`, `commands/publish/ir.rs` and
 * `commands/publish/preview.rs`, `commands/publish/epubcheck.rs` and the EPUB
 * commands in `commands/publish/mod.rs`. Database rows keep Rust's snake_case field
 * names; the preview structs are camelCase. Nothing checks these at build
 * time, so change both sides together.
 */

export type PrintKind =
  | "paperback"
  | "hardcover"
  | "ingram"
  | "lulu_paperback"
  | "lulu_hardcover"
  | "bn_paperback"
  | "bn_hardcover"
  | "d2d_paperback";
export type EditionKind = PrintKind | "epub";
export type Paper = "white" | "cream";
export type FrontMatterFolios = "roman" | "unnumbered";

export interface MarginsIn {
  top: number;
  bottom: number;
  inside: number;
  outside: number;
}

export interface EditionSettings {
  custom_margins_in: MarginsIn | null;
  bleed: boolean;
  front_matter_folios: FrontMatterFolios;
  strict_widows: boolean;
  /** `null` follows the preset. */
  hyphenation: boolean | null;
  /** Preset fields this edition changes, by `PresetSettings` key. */
  preset_overrides: Partial<PresetSettings>;
  /** BCP 47 tag such as "en" or "en-GB"; `null` is English. */
  language?: string | null;
  /** Ebook-only settings; print editions ignore them. */
  ebook?: EbookSettings;
  /** Print-only wraparound cover; ebooks ignore it. */
  cover?: CoverSettings;
}

/** The wraparound print cover. Art paths are files on this computer. */
export interface CoverSettings {
  front_image_path: string | null;
  back_image_path: string | null;
  /** Back and spine colour, `#rrggbb`. */
  background: string;
  /** Back and spine text colour, `#rrggbb`. */
  text_colour: string;
  /** Back cover copy; a blank line starts a new paragraph. */
  blurb: string;
  spine_text: boolean;
  /** `null` uses the edition's title. */
  spine_title: string | null;
  /** `null` uses the pen name. */
  spine_author: string | null;
  spine_logo_path: string | null;
  author_photo_path: string | null;
}

export interface EbookSettings {
  description: string | null;
  subjects: string[];
  rights: string | null;
  cover_image_path: string | null;
  embed_fonts: boolean;
  accessibility_summary: string | null;
  /** The store this EPUB is tuned for. Older editions have none: generic. */
  store?: Store;
  /** A print edition whose page numbers go in the EPUB's page list. */
  page_numbers_from?: string | null;
  /** Also write a Kobo sideload copy (`.kepub.epub`). */
  kobo_copy?: boolean;
}

/** `db::publish::Store` */
export type Store = "generic" | "kindle" | "apple" | "kobo" | "google";

export interface Edition {
  id: string;
  book_id: string;
  name: string;
  kind: EditionKind;
  trim_size: string | null;
  paper: Paper | null;
  preset_id: string | null;
  pen_name_profile_id: string | null;
  title: string | null;
  subtitle: string | null;
  series_name: string | null;
  series_number: string | null;
  isbn: string | null;
  settings: EditionSettings;
  position: number;
  created_at: string;
  modified_at: string;
}

export type MatterKind =
  | "half-title"
  | "title"
  | "copyright"
  | "dedication"
  | "epigraph"
  | "contents"
  | "also-by"
  | "also-in-series"
  | "acknowledgments"
  | "about-author"
  | "newsletter"
  | "custom";

export type Placement = "front" | "back";

export interface MatterItem {
  id: string;
  book_id: string;
  kind: MatterKind;
  placement: Placement;
  position: number;
  title: string | null;
  content_html: string;
  all_editions: boolean;
  edition_ids: string[];
  created_at: string;
  modified_at: string;
}

export type ChapterNumberStyle = "word" | "numeral" | "ornament" | "none";
export type HeadingAlign = "center" | "left";
export type RunningHeads = "author_title" | "title_chapter" | "none";

export interface PresetSettings {
  body_font: string;
  heading_font: string;
  body_size_pt: number;
  leading_pt: number;
  justify: boolean;
  hyphenation: boolean;
  chapter_sink_in: number;
  chapter_number_style: ChapterNumberStyle;
  heading_align: HeadingAlign;
  drop_cap: boolean;
  small_caps_lead_in: boolean;
  scene_break_glyph: string;
  running_heads: RunningHeads;
  small_caps_running_heads: boolean;
  chapters_start_recto: boolean;
  /** Preflight checks the body is at least 16pt. Missing in older presets. */
  large_print?: boolean;
  /** Default margins nearer the platform minimums. */
  compact_margins?: boolean;
  /** Poetry: lines and stanzas as written. */
  verse?: boolean;
  /** Chapters (poems) follow on instead of starting a page. */
  run_on_chapters?: boolean;
  /** Print notes at the page foot, or gathered after each chapter. */
  notes?: NoteStyle;
}

export type NoteStyle = "footnotes" | "endnotes";

export interface Preset {
  id: string;
  name: string;
  imprint: string | null;
  builtin: boolean;
  based_on: string | null;
  settings: PresetSettings;
  created_at: string;
  modified_at: string;
}

export interface AlsoByEntry {
  title: string;
  series: string | null;
  url: string | null;
}

export interface PenNameProfile {
  id: string;
  pen_name: string;
  imprint: string | null;
  logo_path: string | null;
  copyright_template: string | null;
  also_by: AlsoByEntry[];
  bio_html: string | null;
  website: string | null;
  newsletter_url: string | null;
  created_at: string;
  modified_at: string;
}

/** `db::publish::series::SeriesBook` */
export interface SeriesBook {
  /** The book file's id, for books made in the app; `null` for a typed-in book. */
  book_id: string | null;
  title: string;
  number: string | null;
  url: string | null;
}

/** `db::publish::series::Series`, shared by every book through the app library. */
export interface Series {
  id: string;
  name: string;
  pen_name_profile_id: string | null;
  /** `{series}` and `{number}` placeholders; `null` is the default, "" turns it off. */
  title_line: string | null;
  newsletter_html: string | null;
  books: SeriesBook[];
  created_at: string;
  modified_at: string;
}

/** `commands::publish::narration::NarrationReport` */
export interface NarrationReport {
  folder: string;
  files: string[];
  docxPath: string | null;
  wordCount: number;
}

/** The open book's place in a series. */
export interface BookSeries {
  series_id: string | null;
  series_number: string | null;
}

export interface PreviewPage {
  /** 1-based page number. */
  page: number;
  widthPx: number;
  heightPx: number;
  dataUrl: string;
}

// Preflight and cover spec (commands/publish/preflight.rs, cover_spec.rs)

export interface PreflightIssue {
  severity: "error" | "warning";
  /** Stable rule id, e.g. `margin`, `missing-glyph`, `isbn-missing`. */
  code: string;
  message: string;
  /** 1-based page, when the issue is about one page. */
  page: number | null;
  /** How far down that page, 0 (top of the trim) to 1, when it's one spot. */
  at?: number | null;
  /** A print flag that fixes it, when there is one. */
  fix?: IssueFix | null;
}

/** Turn on the ornament for the scene break before this scene. */
export interface IssueFix {
  kind: "ornament";
  sceneId: string;
}

export interface PrintOverrides {
  start_on_recto: boolean | null;
  drop_cap: boolean | null;
  ornament: boolean | null;
}

export interface PrintFlags {
  target: "chapter" | "scene";
  target_id: string;
  overrides: PrintOverrides;
}

/** A box on the full cover, in inches from its top-left corner. */
export interface CoverBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface CoverSpec {
  platform: string;
  caseLaminate: boolean;
  title: string;
  author: string;
  isbn: string | null;
  trimWidthIn: number;
  trimHeightIn: number;
  pageCount: number;
  paper: "white" | "cream";
  spineWidthIn: number;
  /** False when the spine is an estimate to check against the platform. */
  spineExact: boolean;
  spineTextAllowed: boolean;
  spineTextMinPages: number;
  spineTextClearanceIn: number;
  bleedIn: number;
  hingeIn: number;
  safeIn: number;
  fullWidthIn: number;
  fullHeightIn: number;
  fullWidthPx: number;
  fullHeightPx: number;
  back: CoverBox;
  spine: CoverBox;
  front: CoverBox;
  barcode: CoverBox;
  source: string;
  templateNote: string;
}

export interface CoverSpecReport {
  pdfPath: string;
  markdownPath: string;
  spec: CoverSpec;
}

export interface CoverPreview {
  /** A PNG data URL of the whole cover, with trim, safe and barcode guides. */
  dataUrl: string;
  widthPx: number;
  heightPx: number;
  spec: CoverSpec;
  /** Cover preflight, errors first; any error blocks the cover export. */
  preflight: PreflightIssue[];
}

export interface CoverReport {
  path: string;
  spec: CoverSpec;
  /** Warnings only: errors stop the export. */
  preflight: PreflightIssue[];
}

export interface PrintPreview {
  pageCount: number;
  trimWidthIn: number;
  trimHeightIn: number;
  bleed: boolean;
  marginsIn: MarginsIn;
  passes: number;
  /** Errors first; any error blocks export. */
  preflight: PreflightIssue[];
  cover: CoverSpec;
  pages: PreviewPage[];
}

export interface PrintReport {
  path: string;
  pageCount: number;
  trimWidthIn: number;
  trimHeightIn: number;
  bleed: boolean;
  marginsIn: MarginsIn;
  passes: number;
  /** The warnings that remained; errors stop the export. */
  preflight: PreflightIssue[];
}

// Retail EPUB (commands/publish/mod.rs, epubcheck.rs)

export interface EpubPreview {
  /** One HTML page: the EPUB's documents and stylesheet, images inlined. */
  html: string;
  warnings: string[];
  /** The warnings as issues, plus errors that block export (a bad ISBN). */
  preflight: PreflightIssue[];
  documentCount: number;
}

export interface EpubCheckMessage {
  severity: "FATAL" | "ERROR" | "WARNING";
  id: string;
  message: string;
  location: string | null;
}

export interface EpubCheckReport {
  version: string;
  fatal: number;
  errors: number;
  warnings: number;
  messages: EpubCheckMessage[];
}

export interface EpubReport {
  path: string;
  documentCount: number;
  /** Export warnings followed by one line per EPUBCheck message. */
  warnings: string[];
  /** `null` when EPUBCheck isn't installed or couldn't run. */
  epubcheck: EpubCheckReport | null;
  /** How to install EPUBCheck, when it isn't installed. */
  epubcheckHint: string | null;
  /** The Kobo sideload copy, when the edition asks for one. */
  koboPath?: string | null;
}

export interface EpubCheckStatus {
  found: boolean;
  path: string | null;
  installHint: string;
}

// Export all (commands/publish/export_all.rs)

export interface EditionExport {
  editionId: string;
  name: string;
  kind: EditionKind;
  /** Full paths of the files written. */
  files: string[];
  /** Why nothing (or not everything) was written. */
  error: string | null;
  warnings: number;
  /** EPUBCheck's verdict for an EPUB; null when it didn't run. */
  epubcheckPassed: boolean | null;
}

export interface ExportAllReport {
  folder: string;
  editions: EditionExport[];
  epubcheckHint: string | null;
}

// Book IR (commands/publish/ir.rs)

export interface IrRun {
  text: string;
  italic: boolean;
  bold: boolean;
  underline: boolean;
  strikethrough: boolean;
  small_caps: boolean;
}

export type IrInline =
  | ({ type: "text" } & IrRun)
  | { type: "line_break" }
  /** A soft-wrapped source line: a space in prose, a line end in poetry. */
  | { type: "source_line" };

export type IrBlock =
  | {
      type: "paragraph";
      inlines: IrInline[];
      indent: "first_line" | "none";
      /** A blank line came before it (a stanza break in poetry). */
      gap_before?: boolean;
    }
  | { type: "heading"; level: number; inlines: IrInline[] }
  | { type: "scene_break"; scene?: string }
  | { type: "blockquote"; blocks: IrBlock[] }
  | { type: "list"; ordered: boolean; items: IrBlock[][] };

export type IrSection =
  | { type: "part"; id: string; title: string }
  | { type: "chapter"; id: string; number: number; title: string; blocks: IrBlock[] };

export interface IrBook {
  book_id: string;
  title: string;
  author: string | null;
  sections: IrSection[];
}
