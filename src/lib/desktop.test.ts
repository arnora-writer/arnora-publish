import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { createAppState } from "./app.svelte";
import {
  dropHint,
  dropKind,
  handleDragDrop,
  handleDrop,
  handleMenu,
  startDesktop,
} from "./desktop";
import { bookFixture } from "../test/fixtures";

const position = { x: 0, y: 0 } as never;

describe("desktop: menu", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it("runs the action for each menu item", () => {
    const app = createAppState();
    const spies = {
      chooseManuscript: vi.spyOn(app, "chooseManuscript").mockResolvedValue(),
      chooseBook: vi.spyOn(app, "chooseBook").mockResolvedValue(),
      closeBook: vi.spyOn(app, "closeBook").mockResolvedValue(),
      openAt: vi.spyOn(app, "openAt").mockResolvedValue(),
    };
    handleMenu(app, "new_book");
    handleMenu(app, "open_book");
    handleMenu(app, "close_book");
    handleMenu(app, "recent:/books/ledger.arnorabook");
    handleMenu(app, "something_else");
    expect(spies.chooseManuscript).toHaveBeenCalledTimes(1);
    expect(spies.chooseBook).toHaveBeenCalledTimes(1);
    expect(spies.closeBook).toHaveBeenCalledTimes(1);
    expect(spies.openAt).toHaveBeenCalledWith("/books/ledger.arnorabook");

    handleMenu(app, "settings");
    expect(app.screen).toBe("settings");
  });

  it("lets an open workspace close the book or open Settings, so it saves first", () => {
    const app = createAppState();
    const closeBook = vi.spyOn(app, "closeBook").mockResolvedValue();
    app.book = bookFixture();
    handleMenu(app, "settings");
    expect(app.workspaceRequest).toEqual({ kind: "settings" });
    app.workspaceRequest = null;
    handleMenu(app, "close_book");
    expect(app.workspaceRequest).toEqual({ kind: "close" });
    expect(closeBook).not.toHaveBeenCalled();
    // From Settings the workspace is gone and has saved already.
    app.workspaceRequest = null;
    app.openSettings();
    handleMenu(app, "close_book");
    expect(closeBook).toHaveBeenCalledTimes(1);
    handleMenu(app, "settings");
    expect(app.workspaceRequest).toBeNull();
  });

  it("asks the workspace for Update manuscript and Export all, only with a book", () => {
    const app = createAppState();
    handleMenu(app, "export_all");
    expect(app.workspaceRequest).toBeNull();
    app.book = bookFixture();
    app.openSettings();
    handleMenu(app, "export_all");
    expect(app.workspaceRequest).toEqual({ kind: "exportAll" });
    expect(app.screen).toBe("main");
    handleMenu(app, "update_manuscript");
    expect(app.workspaceRequest).toEqual({ kind: "update", path: null });
    handleMenu(app, "narration");
    expect(app.workspaceRequest).toEqual({ kind: "narration" });
  });
});

describe("desktop: drag and drop", () => {
  it("tells books, manuscripts and other files apart", () => {
    expect(dropKind("/b/Ledger.ARNORABOOK")).toBe("book");
    expect(dropKind("/m/draft.docx")).toBe("manuscript");
    expect(dropKind("/m/draft.md")).toBe("manuscript");
    expect(dropKind("/m/novel.epub")).toBe("manuscript");
    expect(dropKind("/m/Novel.scriv/")).toBe("manuscript");
    expect(dropKind("C:\\m\\Novel.scrivx")).toBe("manuscript");
    expect(dropKind("/m/cover.jpg")).toBe("unknown");
  });

  it("says what a drop will do", () => {
    const app = createAppState();
    expect(dropHint(app, ["/b/x.arnorabook"])).toBe("Drop to open this book");
    expect(dropHint(app, ["/m/x.docx"])).toBe("Drop to make a book from this manuscript");
    expect(dropHint(app, [])).toMatch(/^Drop a book/);
    app.book = bookFixture();
    expect(dropHint(app, ["/m/x.docx"])).toBe("Drop to update this book from the manuscript");
  });

  it("opens a book, previews a manuscript, or updates the open book", () => {
    const app = createAppState();
    const openAt = vi.spyOn(app, "openAt").mockResolvedValue();
    handleDrop(app, []);
    handleDrop(app, ["/b/x.arnorabook", "/b/y.arnorabook"]);
    expect(openAt).toHaveBeenCalledWith("/b/x.arnorabook");
    handleDrop(app, ["/m/x.docx"]);
    expect(app.importPath).toBe("/m/x.docx");
    app.importPath = null;
    app.book = bookFixture();
    handleDrop(app, ["/m/x.md"]);
    expect(app.importPath).toBeNull();
    expect(app.workspaceRequest).toEqual({ kind: "update", path: "/m/x.md" });
    handleDrop(app, ["/m/cover.jpg"]);
    expect(app.error).toMatch(/can't read cover\.jpg/);
  });

  it("shows the overlay while dragging and acts on the drop", () => {
    const app = createAppState();
    const openAt = vi.spyOn(app, "openAt").mockResolvedValue();
    handleDragDrop(app, { type: "enter", paths: ["/b/x.arnorabook"], position });
    expect(app.dragging).toBe(true);
    expect(app.dropHint).toBe("Drop to open this book");
    handleDragDrop(app, { type: "leave" });
    expect(app.dragging).toBe(false);
    handleDragDrop(app, { type: "over", position });
    expect(app.dragging).toBe(true);
    handleDragDrop(app, { type: "drop", paths: ["/b/x.arnorabook"], position });
    expect(app.dragging).toBe(false);
    expect(openAt).toHaveBeenCalledWith("/b/x.arnorabook");
  });
});

describe("desktop: listeners", () => {
  it("listens for menu clicks and drops, and stops both", async () => {
    const app = createAppState();
    const stopMenu = vi.fn();
    const stopDrop = vi.fn();
    let menu: ((e: { payload: string }) => void) | undefined;
    let drop: ((e: { payload: unknown }) => void) | undefined;
    vi.mocked(listen).mockImplementationOnce(async (_name, handler) => {
      menu = handler as never;
      return stopMenu;
    });
    vi.mocked(getCurrentWebview).mockReturnValueOnce({
      onDragDropEvent: async (handler: never) => {
        drop = handler;
        return stopDrop;
      },
    } as never);
    const stop = await startDesktop(app);
    expect(vi.mocked(listen).mock.calls[0][0]).toBe("menu");
    menu!({ payload: "settings" });
    expect(app.screen).toBe("settings");
    drop!({ payload: { type: "over", position } });
    expect(app.dragging).toBe(true);
    stop();
    expect(stopMenu).toHaveBeenCalled();
    expect(stopDrop).toHaveBeenCalled();
  });

  it("keeps going when a listener can't start", async () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(listen).mockRejectedValueOnce("no backend");
    vi.mocked(getCurrentWebview).mockImplementationOnce(() => {
      throw new Error("no window");
    });
    const stop = await startDesktop(createAppState());
    expect(error).toHaveBeenCalledTimes(2);
    stop();
  });
});
