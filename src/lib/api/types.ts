/**
 * Types that cross the IPC boundary. Each mirrors a Rust struct (serde's
 * snake_case field names); keep them in step with the file named on each.
 */

import type { MatterKind } from "$lib/workspace/types";

/** `db::book::BookMeta` */
export interface BookMeta {
  id: string;
  title: string;
  subtitle: string | null;
  author: string | null;
  language: string;
  created_at: string;
  modified_at: string;
}

export type SourceKind = "docx" | "markdown" | "scrivener" | "epub";

/** `db::book::Source` */
export interface Source {
  kind: SourceKind;
  path: string;
  content_hash: string;
  options: string;
  imported_at: string;
}

/** `commands::book::ChapterOutline` */
export interface ChapterOutline {
  id: string;
  title: string;
  is_part: boolean;
  scene_count: number;
  word_count: number;
}

/** `commands::book::BookInfo` */
export interface BookInfo {
  path: string;
  book: BookMeta;
  source: Source | null;
  outline: ChapterOutline[];
  /** The cover picture the manuscript opens with, used by editions with no cover of their own. */
  cover_picture?: FoundPicture | null;
}

/** `library::RecentBook` */
export interface RecentBook {
  path: string;
  title: string;
  author: string | null;
  opened_at: string;
  exists: boolean;
}

export type HeadingRole = "book_title" | "part" | "chapter" | "scene" | "text";

/** `parsers::matter::SectionRole`: what one headed section becomes. */
export type SectionRole =
  | "chapter"
  | "skip"
  | "title-page"
  | "half-title"
  | "copyright"
  | "dedication"
  | "epigraph"
  | "contents"
  | "also-by"
  | "also-in-series"
  | "acknowledgments"
  | "about-author"
  | "newsletter"
  | "other-page";

/** `parsers::docx::DocxOptions` */
export interface ImportOptions {
  /** Keys are heading levels: "0" is the Title style, "1"–"9" Heading 1–9. */
  heading_roles: Record<string, HeadingRole>;
  /** Empty lines in a row that make a scene break; 0 is off. */
  blank_line_break: number;
  keep_front_matter: boolean;
  /** What each section becomes, by its heading as written. Missing: detected. */
  section_roles: Record<string, SectionRole>;
  /** What a picture alone at the start of the manuscript becomes. Missing: title page. */
  cover_picture?: CoverPicture;
}

/** `parsers::docx::CoverPicture` */
export type CoverPicture = "title_page" | "cover" | "page" | "skip";

/** `parsers::docx::FoundPicture` */
export interface FoundPicture {
  name: string;
  width_px: number;
  height_px: number;
}

export interface LevelSummary {
  level: number;
  label: string;
  count: number;
  role: HeadingRole;
  examples: string[];
}

export interface ChapterSummary {
  title: string;
  is_part: boolean;
  scene_count: number;
  word_count: number;
}

/** `parsers::docx::SectionSummary` */
export interface SectionSummary {
  key: string;
  title: string;
  is_part: boolean;
  role: SectionRole;
  detected: SectionRole;
  scene_count: number;
  word_count: number;
}

export interface Dropped {
  tracked_changes: number;
  comments: number;
  notes: number;
  images: number;
  tables: number;
}

/** `parsers::docx::DocxPreview`, used for every manuscript type. */
export interface ImportPreview {
  book_title: string;
  part_count: number;
  chapter_count: number;
  scene_count: number;
  word_count: number;
  levels: LevelSummary[];
  headings_from_text: boolean;
  chapters: ChapterSummary[];
  /** Every headed section in order, matter pages and left-out ones included. */
  sections: SectionSummary[];
  /** Front and back matter pages the import makes. */
  matter_count: number;
  front_matter_paragraphs: number;
  front_matter_words: number;
  front_matter_kept: boolean;
  skipped_part_paragraphs: number;
  single_blank_runs: number;
  multi_blank_runs: number;
  dropped: Dropped;
  /** Pictures kept (PNG and JPEG). Missing before 0.3.0. */
  image_count?: number;
  /** Footnotes and endnotes kept. Missing before 0.3.0. */
  note_count?: number;
  /** Scrivener only: Draft items left out because Include in Compile is off. */
  skipped_documents: string[];
  /** A picture alone at the start of the manuscript. Missing before 0.4.1. */
  cover_picture?: FoundPicture | null;
  options: ImportOptions;
}

export type ChangeKind = "added" | "removed" | "changed" | "unchanged";

/** `commands::manuscript_update::ChapterChange` */
export interface ChapterChange {
  title: string;
  is_part: boolean;
  kind: ChangeKind;
  renamed_from: string | null;
  scenes_added: number;
  scenes_removed: number;
  scenes_changed: number;
}

/** `commands::manuscript_update::ManuscriptUpdate` */
export interface ManuscriptUpdate {
  source_path: string;
  source_changed: boolean;
  chapters: ChapterChange[];
  added: number;
  removed: number;
  changed: number;
  renamed: number;
  unchanged: number;
  reordered: boolean;
  flags_dropped: number;
  /** Matter pages found in the manuscript, added when the book has none yet. */
  matter_added: AddedMatter[];
}

/** `commands::manuscript_update::AddedMatter` */
export interface AddedMatter {
  kind: MatterKind;
  title: string | null;
}

/** `commands::manuscript_update::UpdatedBook` */
export interface UpdatedBook {
  update: ManuscriptUpdate;
  book: BookInfo;
}

// ---- App library: settings and the Arnora Writer import ----
// Mirrors `src-tauri/src/library/settings.rs` and `commands/library.rs`.

export type Theme = "system" | "light" | "dark";

export interface AppSettings {
  theme: Theme;
  /** Where the save dialog starts for a new book file. */
  defaultFolder: string | null;
  /** An EPUBCheck jar or launcher to use instead of searching for one. */
  epubcheckPath: string | null;
  /** Set by the backend when presets and pen names were imported. */
  arnoraWriterImportedAt: string | null;
}

export interface ImportReport {
  presets: number;
  penNames: number;
  skipped: number;
}

export interface SyncReport {
  toBook: number;
  toLibrary: number;
  removedFromBook: number;
}

export interface ArnoraWriterStatus {
  path: string | null;
  available: ImportReport | null;
  problem: string | null;
  importedAt: string | null;
}

export interface ArnoraWriterImport {
  report: ImportReport;
  importedAt: string;
  book: SyncReport | null;
}
