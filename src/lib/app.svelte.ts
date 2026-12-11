/**
 * The app's top-level state: which book is open, the recent list, and the
 * "new book from a manuscript" flow. Screens read this and call its actions;
 * every action catches its own errors and shows them in `error`.
 */
import { open, save } from "@tauri-apps/plugin-dialog";
import { BOOK_FILTERS, MANUSCRIPT_FILTERS, baseName, bookApi, suggestBookPath } from "./api/book";
import { DEFAULT_SETTINGS, applyTheme, joinPath, settingsApi } from "./api/settings";
import type { AppSettings, BookInfo, ImportOptions, RecentBook } from "./api/types";

/** Work the open book's workspace should start: from the menu or a drop. */
export type WorkspaceRequest =
  | { kind: "update"; path: string | null }
  | { kind: "exportAll" }
  | { kind: "narration" }
  | { kind: "settings" }
  | { kind: "close" };

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

class AppState {
  book = $state<BookInfo | null>(null);
  recent = $state<RecentBook[]>([]);
  error = $state("");
  busy = $state(false);
  /** The manuscript waiting in the import preview, if any. */
  importPath = $state<string | null>(null);
  started = $state(false);
  settings = $state<AppSettings>({ ...DEFAULT_SETTINGS });
  /** Which full-screen view shows: the book (or Library) or Settings. */
  screen = $state<"main" | "settings">("main");
  /** Waiting for the workspace to pick up; it clears this when it does. */
  workspaceRequest = $state<WorkspaceRequest | null>(null);
  /** A file is being dragged over the window, and what dropping it does. */
  dragging = $state(false);
  dropHint = $state("");

  /** Load the open book (after a window reload) and the recent list. */
  async start() {
    try {
      this.book = await bookApi.getOpen();
    } catch (e) {
      this.error = `Couldn't reach the app backend: ${message(e)}`;
    }
    await Promise.all([this.refreshRecent(), this.loadSettings()]);
    this.started = true;
  }

  async loadSettings() {
    try {
      this.settings = { ...DEFAULT_SETTINGS, ...(await settingsApi.get()) };
    } catch (e) {
      console.error("get_settings failed", e);
      this.settings = { ...DEFAULT_SETTINGS };
    }
    applyTheme(this.settings.theme);
  }

  /** Save settings; throws with the backend's message so Settings can show it. */
  async saveSettings(next: AppSettings) {
    applyTheme(next.theme);
    try {
      this.settings = await settingsApi.update(next);
    } finally {
      applyTheme(this.settings.theme);
    }
  }

  openSettings() {
    this.screen = "settings";
  }

  closeSettings() {
    this.screen = "main";
  }

  async refreshRecent() {
    try {
      this.recent = await bookApi.listRecent();
    } catch (e) {
      console.error("list_recent_books failed", e);
      this.recent = [];
    }
    // The menu's Open Recent and book items follow the same changes.
    try {
      await bookApi.refreshMenu();
    } catch (e) {
      console.error("refresh_menu failed", e);
    }
  }

  /** Ask the open book's workspace to run a book action from the menu or a drop. */
  requestWorkspace(request: WorkspaceRequest) {
    if (!this.book) return;
    this.screen = "main";
    this.workspaceRequest = request;
  }

  /** Show the import preview for a manuscript at `path`. */
  importFrom(path: string) {
    this.error = "";
    this.screen = "main";
    this.importPath = path;
  }

  clearError() {
    this.error = "";
  }

  /** Pick a manuscript and show its import preview. */
  async chooseManuscript() {
    try {
      const picked = await open({
        title: "Choose a manuscript",
        multiple: false,
        directory: false,
        filters: MANUSCRIPT_FILTERS,
      });
      if (typeof picked === "string") this.importFrom(picked);
    } catch (e) {
      this.error = `Couldn't open the file picker: ${message(e)}`;
    }
  }

  cancelImport() {
    this.importPath = null;
  }

  /**
   * Ask where to save the book file, then make it from the manuscript in the
   * preview. Returns false when the writer cancels the save dialog; throws
   * with the backend's message when the book can't be made, so the preview
   * can show it.
   */
  async createBook(options: ImportOptions | null, title: string): Promise<boolean> {
    const source = this.importPath;
    if (!source) return false;
    const chosen = await save({
      title: "Save the book file",
      defaultPath: this.settings.defaultFolder
        ? joinPath(this.settings.defaultFolder, baseName(suggestBookPath(source, title)))
        : suggestBookPath(source, title),
      filters: BOOK_FILTERS,
    });
    if (!chosen) return false;
    const bookPath = /\.arnorabook$/i.test(chosen) ? chosen : `${chosen}.arnorabook`;
    this.busy = true;
    try {
      this.book = await bookApi.createFromManuscript(source, bookPath, options);
      this.importPath = null;
      this.error = "";
    } finally {
      this.busy = false;
    }
    await this.refreshRecent();
    return true;
  }

  /** Pick a book file and open it. */
  async chooseBook() {
    try {
      const picked = await open({
        title: "Open a book",
        multiple: false,
        directory: false,
        filters: BOOK_FILTERS,
      });
      if (typeof picked === "string") await this.openAt(picked);
    } catch (e) {
      this.error = `Couldn't open the file picker: ${message(e)}`;
    }
  }

  async openAt(path: string) {
    this.busy = true;
    try {
      this.book = await bookApi.open(path);
      this.error = "";
    } catch (e) {
      this.error = message(e);
    } finally {
      this.busy = false;
    }
    await this.refreshRecent();
  }

  async forget(path: string) {
    try {
      await bookApi.forgetRecent(path);
    } catch (e) {
      this.error = `Couldn't update the recent list: ${message(e)}`;
    }
    await this.refreshRecent();
  }

  async closeBook() {
    try {
      await bookApi.close();
      this.book = null;
    } catch (e) {
      this.error = `Couldn't close the book: ${message(e)}`;
    }
    await this.refreshRecent();
  }
}

export type { AppState };
export const app = new AppState();

/** A fresh state, for tests. */
export function createAppState(): AppState {
  return new AppState();
}
