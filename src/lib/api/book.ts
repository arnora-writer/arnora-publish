/**
 * Typed wrappers over the book and library commands in
 * `src-tauri/src/commands/book.rs`. Argument names are the camelCase forms of
 * the Rust parameters. Every call rejects with the Rust error string, so
 * callers must catch.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  BookInfo,
  BookMeta,
  ImportOptions,
  ImportPreview,
  ManuscriptUpdate,
  RecentBook,
  SectionRole,
  UpdatedBook,
} from "./types";

export const bookApi = {
  previewImport: (path: string, options: ImportOptions | null) =>
    invoke<ImportPreview>("preview_manuscript_import", { path, options }),
  createFromManuscript: (sourcePath: string, bookPath: string, options: ImportOptions | null) =>
    invoke<BookInfo>("create_book_from_manuscript", { sourcePath, bookPath, options }),
  open: (path: string) => invoke<BookInfo>("open_book", { path }),
  close: () => invoke<void>("close_book"),
  getOpen: () => invoke<BookInfo | null>("get_open_book"),
  updateDetails: (book: BookMeta) => invoke<BookMeta>("update_book_details", { book }),
  listRecent: () => invoke<RecentBook[]>("list_recent_books"),
  forgetRecent: (path: string) => invoke<void>("forget_recent_book", { path }),
  /** `sourcePath` points at a manuscript that has moved; null keeps the stored path. */
  previewUpdate: (sourcePath: string | null) =>
    invoke<ManuscriptUpdate>("preview_manuscript_update", { sourcePath, options: null }),
  applyUpdate: (sourcePath: string | null) =>
    invoke<UpdatedBook>("update_manuscript", { sourcePath, options: null }),
  /** Rebuild the app menu (Open Recent, and the items that need a book). */
  refreshMenu: () => invoke<void>("refresh_menu"),
};

/** One-line summary of an update, such as "2 chapters changed, 1 added". */
export function updateSummary(update: ManuscriptUpdate): string {
  const parts: string[] = [];
  const chapters = (n: number) => `${n} chapter${n === 1 ? "" : "s"}`;
  if (update.changed) parts.push(`${chapters(update.changed)} changed`);
  if (update.added) parts.push(`${chapters(update.added)} added`);
  if (update.removed) parts.push(`${chapters(update.removed)} removed`);
  if (update.renamed) parts.push(`${chapters(update.renamed)} renamed`);
  if (update.reordered) parts.push("chapters reordered");
  const pages = update.matter_added?.length ?? 0;
  if (pages) parts.push(`${pages} front and back page${pages === 1 ? "" : "s"} added`);
  if (parts.length === 0) return "Nothing to update: the book already matches the manuscript.";
  const text = parts.join(", ");
  return text.charAt(0).toUpperCase() + text.slice(1) + ".";
}

/** What a manuscript section can become, for the import preview. */
export const SECTION_ROLE_OPTIONS: { value: SectionRole; label: string }[] = [
  { value: "chapter", label: "Chapter" },
  { value: "title-page", label: "Title page (Arnora Publish makes it)" },
  { value: "half-title", label: "Half title (Arnora Publish makes it)" },
  { value: "copyright", label: "Copyright page" },
  { value: "dedication", label: "Dedication" },
  { value: "epigraph", label: "Epigraph" },
  { value: "contents", label: "Contents (made from the chapters)" },
  { value: "also-by", label: "Also by" },
  { value: "also-in-series", label: "Also in the series" },
  { value: "acknowledgments", label: "Acknowledgments" },
  { value: "about-author", label: "About the author" },
  { value: "newsletter", label: "Newsletter" },
  { value: "other-page", label: "Another page that isn't a chapter" },
  { value: "skip", label: "Leave it out" },
];

/** Short name of a section role, for sentences. */
export function sectionRoleName(role: SectionRole): string {
  const label = SECTION_ROLE_OPTIONS.find((o) => o.value === role)?.label ?? role;
  return label.replace(/ \(.*\)$/, "").toLowerCase();
}

/** Manuscript file types the importer reads, for the file picker. */
export const MANUSCRIPT_FILTERS = [
  {
    name: "Manuscripts",
    extensions: ["docx", "md", "markdown", "txt", "scriv", "scrivx", "epub"],
  },
  { name: "Word or Google Docs (.docx)", extensions: ["docx"] },
  { name: "Markdown", extensions: ["md", "markdown", "txt"] },
  { name: "Scrivener 3", extensions: ["scriv", "scrivx"] },
  { name: "EPUB ebook (without DRM)", extensions: ["epub"] },
];

export const BOOK_FILTERS = [{ name: "Arnora Publish book", extensions: ["arnorabook"] }];

export type ManuscriptKind = "docx" | "markdown" | "scrivener" | "epub";

/** Which reader a path goes to, by extension (the same rule as the Rust side). */
export function manuscriptKind(path: string): ManuscriptKind {
  if (/\.scrivx?[\\/]?$/i.test(path)) return "scrivener";
  if (/\.(md|markdown|txt)$/i.test(path)) return "markdown";
  if (/\.epub$/i.test(path)) return "epub";
  return "docx";
}

/** The last part of a path, on any platform. */
export function baseName(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  return trimmed.split(/[\\/]/).pop() || trimmed;
}

/** The folder part of a path, keeping its separator style. */
export function dirName(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const at = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  return at > 0 ? trimmed.slice(0, at) : "";
}

/**
 * A suggested book file path: the book's title, made safe for a file name,
 * in the manuscript's folder. A `.scrivx` inside a bundle suggests the
 * bundle's folder.
 */
export function suggestBookPath(manuscriptPath: string, title: string): string {
  let folder = dirName(manuscriptPath);
  if (/\.scrivx$/i.test(manuscriptPath)) folder = dirName(folder);
  const safe =
    title
      .replace(/[<>:"/\\|?*]/g, "")
      .replace(/\s+/g, " ")
      .trim() || "Untitled";
  const sep = manuscriptPath.includes("\\") && !manuscriptPath.includes("/") ? "\\" : "/";
  const name = `${safe}.arnorabook`;
  return folder ? `${folder}${sep}${name}` : name;
}

/** Plain-language notes on what an import leaves out or changes. */
export function droppedNotes(preview: ImportPreview): string[] {
  const d = preview.dropped;
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  const notes: string[] = [];
  if (preview.headings_from_text) {
    notes.push(
      "The file has no heading styles, so chapters were found from lines like “Chapter 3” and “Prologue”."
    );
  }
  const kept: string[] = [];
  if (preview.image_count) kept.push(plural(preview.image_count, "image", "images"));
  if (preview.note_count) kept.push(plural(preview.note_count, "note", "notes"));
  if (kept.length) {
    notes.push(`${kept.join(" and ")} came through. They're placed in print and the ebook.`);
  }
  if (d.tracked_changes > 0) {
    notes.push(
      `${plural(d.tracked_changes, "tracked change was", "tracked changes were")} read as accepted.`
    );
  }
  if (d.comments > 0) notes.push(`${plural(d.comments, "comment is", "comments are")} left out.`);
  if (d.notes > 0) {
    notes.push(
      `${plural(d.notes, "footnote or endnote is", "footnotes and endnotes are")} left out.`
    );
  }
  if (d.images > 0) {
    notes.push(
      `${plural(d.images, "image is", "images are")} left out. Only PNG and JPEG pictures are kept.`
    );
  }
  if (d.tables > 0) {
    notes.push(`${plural(d.tables, "table becomes", "tables become")} plain paragraphs.`);
  }
  if (preview.skipped_part_paragraphs > 0) {
    notes.push(
      `${plural(preview.skipped_part_paragraphs, "paragraph", "paragraphs")} between a part heading and its first chapter ${preview.skipped_part_paragraphs === 1 ? "is" : "are"} skipped.`
    );
  }
  if (preview.skipped_documents.length > 0) {
    const n = preview.skipped_documents.length;
    notes.push(
      `${plural(n, "document is", "documents are")} left out because “Include in Compile” is off: ${preview.skipped_documents.join(", ")}.`
    );
  }
  return notes;
}
