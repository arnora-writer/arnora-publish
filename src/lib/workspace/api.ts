/**
 * Typed wrappers over the publish Tauri commands. Argument names are the
 * camelCase forms of the Rust parameters; keep them in step with
 * `src-tauri/src/commands/publish/mod.rs`. Every call rejects with the Rust
 * error string, so callers must catch.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  CoverPreview,
  CoverReport,
  CoverSpecReport,
  Edition,
  EditionKind,
  EpubCheckStatus,
  EpubPreview,
  EpubReport,
  ExportAllReport,
  IrBook,
  MatterItem,
  MatterKind,
  PenNameProfile,
  Placement,
  Preset,
  BookSeries,
  Series,
  NarrationReport,
  PrintFlags,
  PrintPreview,
  PrintReport,
} from "./types";

export const publishApi = {
  listEditions: (bookId: string) => invoke<Edition[]>("list_editions", { bookId }),
  createEdition: (bookId: string, name: string, kind: EditionKind) =>
    invoke<Edition>("create_edition", { bookId, name, kind }),
  updateEdition: (edition: Edition) => invoke<Edition>("update_edition", { edition }),
  deleteEdition: (editionId: string) => invoke<void>("delete_edition", { editionId }),

  listMatterItems: (bookId: string) => invoke<MatterItem[]>("list_matter_items", { bookId }),
  createMatterItem: (bookId: string, kind: MatterKind, placement: Placement | null = null) =>
    invoke<MatterItem>("create_matter_item", { bookId, kind, placement }),
  updateMatterItem: (item: MatterItem) => invoke<MatterItem>("update_matter_item", { item }),
  deleteMatterItem: (matterItemId: string) => invoke<void>("delete_matter_item", { matterItemId }),
  reorderMatterItems: (bookId: string, placement: Placement, matterItemIds: string[]) =>
    invoke<void>("reorder_matter_items", { bookId, placement, matterItemIds }),

  listPresets: () => invoke<Preset[]>("list_presets"),

  listPenNameProfiles: () => invoke<PenNameProfile[]>("list_pen_name_profiles"),
  createPenNameProfile: (penName: string) =>
    invoke<PenNameProfile>("create_pen_name_profile", { penName }),
  updatePenNameProfile: (profile: PenNameProfile) =>
    invoke<PenNameProfile>("update_pen_name_profile", { profile }),
  deletePenNameProfile: (profileId: string) =>
    invoke<void>("delete_pen_name_profile", { profileId }),

  listSeries: () => invoke<Series[]>("list_series"),
  getBookSeries: () => invoke<BookSeries>("get_book_series"),
  /** Each returns every series, with book lists brought up to date. */
  saveSeries: (series: Series) => invoke<Series[]>("save_series", { series }),
  setBookSeries: (value: BookSeries) => invoke<Series[]>("set_book_series", { value }),
  deleteSeries: (seriesId: string) => invoke<Series[]>("delete_series", { seriesId }),

  getPrintFlags: (bookId: string) => invoke<PrintFlags[]>("get_print_flags", { bookId }),
  /** All-`null` overrides clear the row. */
  setPrintFlags: (flags: PrintFlags) => invoke<void>("set_print_flags", { flags }),

  getBookIr: (bookId: string) => invoke<IrBook>("get_book_ir", { bookId }),

  previewPrintEdition: (editionId: string, pages: number[], pixelsPerPt: number) =>
    invoke<PrintPreview>("preview_print_edition", { editionId, pages, pixelsPerPt }),
  exportPrintPdf: (editionId: string, path: string) =>
    invoke<PrintReport>("export_print_pdf", { editionId, path }),
  exportCoverSpec: (editionId: string, path: string) =>
    invoke<CoverSpecReport>("export_cover_spec", { editionId, path }),
  previewCover: (editionId: string, widthPx: number) =>
    invoke<CoverPreview>("preview_cover", { editionId, widthPx }),
  exportCover: (editionId: string, path: string) =>
    invoke<CoverReport>("export_cover", { editionId, path }),

  previewEpubEdition: (editionId: string) =>
    invoke<EpubPreview>("preview_epub_edition", { editionId }),
  exportEpub: (editionId: string, path: string) =>
    invoke<EpubReport>("export_epub", { editionId, path }),
  epubcheckStatus: () => invoke<EpubCheckStatus>("epubcheck_status"),
  exportNarration: (editionId: string, folder: string, narrator: string | null, docx: boolean) =>
    invoke<NarrationReport>("export_narration", { editionId, folder, narrator, docx }),
  exportAll: (folder: string) => invoke<ExportAllReport>("export_all_editions", { folder }),
};

export type PublishApi = typeof publishApi;
