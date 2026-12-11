import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { createAppState } from "./app.svelte";
import { bookFixture, previewFixture, recentFixture } from "../test/fixtures";

const mockedInvoke = vi.mocked(invoke);
const mockedOpen = vi.mocked(open);
const mockedSave = vi.mocked(save);

/** Route invoke calls by command name; unknown commands resolve undefined. */
function backend(handlers: Record<string, (args?: Record<string, unknown>) => unknown>) {
  mockedInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const handler = handlers[cmd];
    return handler ? handler(args as Record<string, unknown>) : undefined;
  });
}

describe("app state", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedOpen.mockReset();
    mockedSave.mockReset();
    vi.spyOn(console, "error").mockImplementation(() => {});
  });

  it("starts with the open book and the recent list", async () => {
    backend({ get_open_book: () => bookFixture(), list_recent_books: () => [recentFixture()] });
    const app = createAppState();
    await app.start();
    expect(app.started).toBe(true);
    expect(app.book?.book.title).toBe("The Lantern Ledger");
    expect(app.recent).toHaveLength(1);
  });

  it("reports an unreachable backend and an empty recent list", async () => {
    backend({
      get_open_book: () => Promise.reject("down"),
      list_recent_books: () => Promise.reject("down"),
    });
    const app = createAppState();
    await app.start();
    expect(app.error).toContain("Couldn't reach the app backend: down");
    expect(app.recent).toEqual([]);
    app.clearError();
    expect(app.error).toBe("");
  });

  it("picks a manuscript for the preview, or does nothing on cancel", async () => {
    const app = createAppState();
    mockedOpen.mockResolvedValueOnce(null);
    await app.chooseManuscript();
    expect(app.importPath).toBeNull();
    mockedOpen.mockResolvedValueOnce("/books/ledger.docx");
    await app.chooseManuscript();
    expect(app.importPath).toBe("/books/ledger.docx");
    app.cancelImport();
    expect(app.importPath).toBeNull();
    mockedOpen.mockRejectedValueOnce(new Error("no picker"));
    await app.chooseManuscript();
    expect(app.error).toBe("Couldn't open the file picker: no picker");
  });

  it("makes a book where the writer saves it", async () => {
    backend({
      create_book_from_manuscript: () => bookFixture(),
      list_recent_books: () => [recentFixture()],
    });
    const app = createAppState();
    expect(await app.createBook(null, "x")).toBe(false);

    app.importPath = "/books/ledger.docx";
    mockedSave.mockResolvedValueOnce(null);
    expect(await app.createBook(null, "The Lantern Ledger")).toBe(false);
    expect(mockedSave).toHaveBeenCalledWith(
      expect.objectContaining({ defaultPath: "/books/The Lantern Ledger.arnorabook" })
    );

    const options = previewFixture().options;
    mockedSave.mockResolvedValueOnce("/books/Ledger");
    expect(await app.createBook(options, "The Lantern Ledger")).toBe(true);
    expect(mockedInvoke).toHaveBeenCalledWith("create_book_from_manuscript", {
      sourcePath: "/books/ledger.docx",
      bookPath: "/books/Ledger.arnorabook",
      options,
    });
    expect(app.book?.book.title).toBe("The Lantern Ledger");
    expect(app.importPath).toBeNull();
    expect(app.recent).toHaveLength(1);
    expect(app.busy).toBe(false);
  });

  it("passes a failed create back to the preview", async () => {
    backend({ create_book_from_manuscript: () => Promise.reject("exists") });
    const app = createAppState();
    app.importPath = "/books/ledger.md";
    mockedSave.mockResolvedValueOnce("/books/Ledger.arnorabook");
    await expect(app.createBook(null, "Ledger")).rejects.toBe("exists");
    expect(app.importPath).toBe("/books/ledger.md");
    expect(app.busy).toBe(false);
  });

  it("opens a chosen or recent book and shows why one won't open", async () => {
    backend({
      open_book: (args) =>
        args?.path === "/bad.arnorabook" ? Promise.reject("Not a book file") : bookFixture(),
      list_recent_books: () => [],
    });
    const app = createAppState();
    mockedOpen.mockResolvedValueOnce(null);
    await app.chooseBook();
    expect(app.book).toBeNull();

    mockedOpen.mockResolvedValueOnce("/good.arnorabook");
    await app.chooseBook();
    expect(app.book?.path).toBe("/books/The Lantern Ledger.arnorabook");

    await app.openAt("/bad.arnorabook");
    expect(app.error).toBe("Not a book file");

    mockedOpen.mockRejectedValueOnce("broken");
    await app.chooseBook();
    expect(app.error).toBe("Couldn't open the file picker: broken");
  });

  it("forgets recent books and closes the book", async () => {
    let recent = [recentFixture(), recentFixture({ path: "/b.arnorabook", title: "B" })];
    backend({
      forget_recent_book: (args) => {
        recent = recent.filter((r) => r.path !== args?.path);
      },
      list_recent_books: () => recent,
      close_book: () => undefined,
    });
    const app = createAppState();
    app.book = bookFixture();
    await app.forget("/b.arnorabook");
    expect(app.recent.map((r) => r.title)).toEqual(["The Lantern Ledger"]);
    await app.closeBook();
    expect(app.book).toBeNull();
  });

  it("keeps the book open and says so when closing or forgetting fails", async () => {
    backend({
      forget_recent_book: () => Promise.reject(new Error("locked")),
      close_book: () => Promise.reject("busy"),
      list_recent_books: () => [],
    });
    const app = createAppState();
    app.book = bookFixture();
    await app.forget("/x");
    expect(app.error).toBe("Couldn't update the recent list: locked");
    await app.closeBook();
    expect(app.error).toBe("Couldn't close the book: busy");
    expect(app.book).not.toBeNull();
  });
});

describe("app settings", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedSave.mockReset();
    vi.spyOn(console, "error").mockImplementation(() => {});
    delete document.documentElement.dataset.theme;
  });

  const saved = {
    theme: "dark" as const,
    defaultFolder: "/library",
    epubcheckPath: null,
    arnoraWriterImportedAt: null,
  };

  it("loads settings on start and applies the theme", async () => {
    backend({ get_open_book: () => null, list_recent_books: () => [], get_settings: () => saved });
    const app = createAppState();
    await app.start();
    expect(app.settings).toEqual(saved);
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("falls back to the defaults when settings can't load", async () => {
    backend({ get_settings: () => Promise.reject("no library") });
    const app = createAppState();
    await app.loadSettings();
    expect(app.settings.theme).toBe("system");
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });

  it("saves settings, and puts the theme back when saving fails", async () => {
    backend({ update_settings: (a) => a!.settings });
    const app = createAppState();
    await app.saveSettings({ ...app.settings, theme: "light" });
    expect(app.settings.theme).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");

    backend({ update_settings: () => Promise.reject("read-only") });
    await expect(app.saveSettings({ ...app.settings, theme: "dark" })).rejects.toBe("read-only");
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("switches to Settings and back", () => {
    const app = createAppState();
    expect(app.screen).toBe("main");
    app.openSettings();
    expect(app.screen).toBe("settings");
    app.closeSettings();
    expect(app.screen).toBe("main");
  });

  it("suggests new book files in the default folder", async () => {
    const app = createAppState();
    app.settings = { ...app.settings, defaultFolder: "/library" };
    app.importPath = "/drafts/ledger.docx";
    mockedSave.mockResolvedValueOnce(null);
    expect(await app.createBook(null, "The Lantern Ledger")).toBe(false);
    expect(mockedSave.mock.calls[0][0]).toMatchObject({
      defaultPath: "/library/The Lantern Ledger.arnorabook",
    });
  });

  it("refreshes the menu with the recent list and logs a failure", async () => {
    backend({ list_recent_books: () => [], refresh_menu: () => Promise.reject("no menu") });
    const app = createAppState();
    await app.refreshRecent();
    expect(mockedInvoke).toHaveBeenCalledWith("refresh_menu");
    expect(console.error).toHaveBeenCalledWith("refresh_menu failed", "no menu");
  });

  it("previews a manuscript from a path and only asks an open workspace for work", () => {
    const app = createAppState();
    app.error = "old";
    app.openSettings();
    app.importFrom("/m/draft.docx");
    expect(app.importPath).toBe("/m/draft.docx");
    expect(app.error).toBe("");
    expect(app.screen).toBe("main");
    app.requestWorkspace({ kind: "exportAll" });
    expect(app.workspaceRequest).toBeNull();
  });
});
