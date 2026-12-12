/**
 * The app menu and drag-and-drop. The Rust side builds the menu
 * (`src-tauri/src/menu.rs`) and sends a `menu` event with the clicked item's
 * id; Help items open their page in the browser there and never reach here.
 * A file dropped on the window opens a book, starts a new one from a
 * manuscript, or (with a book open) updates the manuscript from it.
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import type { AppState } from "./app.svelte";
import { baseName } from "./api/book";

export const MENU_EVENT = "menu";
const RECENT_PREFIX = "recent:";

/** Run the action for a menu item id. Unknown ids are ignored. */
export function handleMenu(app: AppState, id: string): void {
  if (id.startsWith(RECENT_PREFIX)) {
    void app.openAt(id.slice(RECENT_PREFIX.length));
    return;
  }
  switch (id) {
    case "new_book":
      void app.chooseManuscript();
      break;
    case "open_book":
      void app.chooseBook();
      break;
    // With the workspace showing, it saves pending edits first.
    case "close_book":
      if (app.book && app.screen === "main") app.requestWorkspace({ kind: "close" });
      else void app.closeBook();
      break;
    case "settings":
      if (app.book && app.screen === "main") app.requestWorkspace({ kind: "settings" });
      else app.openSettings();
      break;
    case "update_manuscript":
      app.requestWorkspace({ kind: "update", path: null });
      break;
    case "export_all":
      app.requestWorkspace({ kind: "exportAll" });
      break;
    case "narration":
      app.requestWorkspace({ kind: "narration" });
      break;
  }
}

export type DropKind = "book" | "manuscript" | "unknown";

/** What a dropped path is, by its name. A `.scriv` project is a folder. */
export function dropKind(path: string): DropKind {
  const name = path.replace(/[\\/]+$/, "");
  if (/\.arnorabook$/i.test(name)) return "book";
  if (/\.(docx|md|markdown|txt|scriv|scrivx|epub)$/i.test(name)) return "manuscript";
  return "unknown";
}

/** What dropping `paths` would do, for the overlay while dragging. */
export function dropHint(app: AppState, paths: string[]): string {
  const kind = paths.length ? dropKind(paths[0]) : "unknown";
  if (kind === "book") return "Drop to open this book";
  if (kind === "manuscript") {
    return app.book
      ? "Drop to update this book from the manuscript"
      : "Drop to make a book from this manuscript";
  }
  return "Drop a book, a .docx, Markdown or EPUB file, or a Scrivener project";
}

/** Act on dropped files. Only the first is used. */
export function handleDrop(app: AppState, paths: string[]): void {
  const path = paths[0];
  if (!path) return;
  const kind = dropKind(path);
  if (kind === "book") {
    void app.openAt(path);
  } else if (kind === "manuscript") {
    if (app.book) app.requestWorkspace({ kind: "update", path });
    else app.importFrom(path);
  } else {
    app.error = `Arnora Publish can't read ${baseName(path)}. Drop an .arnorabook book, a Word (.docx), Markdown or EPUB file, or a Scrivener project.`;
  }
}

/** Follow a drag over the window and act on the drop. */
export function handleDragDrop(app: AppState, event: DragDropEvent): void {
  if (event.type === "enter") {
    app.dropHint = dropHint(app, event.paths);
    app.dragging = true;
  } else if (event.type === "over") {
    app.dragging = true;
  } else if (event.type === "leave") {
    app.dragging = false;
  } else {
    app.dragging = false;
    handleDrop(app, event.paths);
  }
}

/**
 * Listen for menu clicks and file drops. Resolves to a function that stops
 * both. A listener that can't be set up (outside the app) is logged and
 * skipped, so the rest of the app still works.
 */
export async function startDesktop(app: AppState): Promise<() => void> {
  const stops: UnlistenFn[] = [];
  try {
    stops.push(await listen<string>(MENU_EVENT, (event) => handleMenu(app, event.payload)));
  } catch (e) {
    console.error("The menu listener couldn't start", e);
  }
  try {
    stops.push(
      await getCurrentWebview().onDragDropEvent((event) => handleDragDrop(app, event.payload))
    );
  } catch (e) {
    console.error("Drag and drop couldn't start", e);
  }
  return () => stops.forEach((stop) => stop());
}
