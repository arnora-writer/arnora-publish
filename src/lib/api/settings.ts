/**
 * Typed wrappers over the app-library commands in
 * `src-tauri/src/commands/library.rs`: settings and the one-time import from
 * Arnora Writer. Every call rejects with the Rust error string, so callers
 * must catch.
 */
import { invoke } from "@tauri-apps/api/core";
import type { AppSettings, ArnoraWriterImport, ArnoraWriterStatus, Theme } from "./types";

export const settingsApi = {
  get: () => invoke<AppSettings>("get_settings"),
  update: (settings: AppSettings) => invoke<AppSettings>("update_settings", { settings }),
  /** `path` is a data file the writer picked; null looks in the usual place. */
  arnoraWriterStatus: (path: string | null) =>
    invoke<ArnoraWriterStatus>("arnora_writer_status", { path }),
  importFromArnoraWriter: (path: string | null) =>
    invoke<ArnoraWriterImport>("import_from_arnora_writer", { path }),
};

export const DEFAULT_SETTINGS: AppSettings = {
  theme: "system",
  defaultFolder: null,
  epubcheckPath: null,
  arnoraWriterImportedAt: null,
};

export const THEMES: { value: Theme; label: string }[] = [
  { value: "system", label: "Match system" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

/**
 * Show the interface in `theme`. "system" follows the computer's setting
 * (the media query in app.css); light and dark override it.
 */
export function applyTheme(theme: Theme, root: HTMLElement = document.documentElement) {
  if (theme === "system") delete root.dataset.theme;
  else root.dataset.theme = theme;
}

/** "2 presets and 1 pen name", or "nothing new". */
export function importCounts(report: { presets: number; penNames: number }): string {
  const parts: string[] = [];
  if (report.presets) parts.push(`${report.presets} preset${report.presets === 1 ? "" : "s"}`);
  if (report.penNames) parts.push(`${report.penNames} pen name${report.penNames === 1 ? "" : "s"}`);
  return parts.length ? parts.join(" and ") : "nothing new";
}

/** Put a file name in a folder, with the folder's own separator. */
export function joinPath(folder: string, name: string): string {
  const sep = folder.includes("\\") && !folder.includes("/") ? "\\" : "/";
  return folder.endsWith(sep) ? `${folder}${name}` : `${folder}${sep}${name}`;
}
