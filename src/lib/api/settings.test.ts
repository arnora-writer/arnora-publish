import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { DEFAULT_SETTINGS, applyTheme, importCounts, joinPath, settingsApi } from "./settings";

const mockedInvoke = vi.mocked(invoke);

describe("settings api", () => {
  beforeEach(() => mockedInvoke.mockReset().mockResolvedValue(undefined));

  it("calls the library commands with camelCase arguments", async () => {
    await settingsApi.get();
    await settingsApi.update(DEFAULT_SETTINGS);
    await settingsApi.arnoraWriterStatus(null);
    await settingsApi.importFromArnoraWriter("/x/kindling.db");
    expect(mockedInvoke.mock.calls).toEqual([
      ["get_settings"],
      ["update_settings", { settings: DEFAULT_SETTINGS }],
      ["arnora_writer_status", { path: null }],
      ["import_from_arnora_writer", { path: "/x/kindling.db" }],
    ]);
  });

  it("sets or clears the theme on the root element", () => {
    const root = document.createElement("html");
    applyTheme("dark", root);
    expect(root.dataset.theme).toBe("dark");
    applyTheme("light", root);
    expect(root.dataset.theme).toBe("light");
    applyTheme("system", root);
    expect(root.dataset.theme).toBeUndefined();
    applyTheme("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    applyTheme("system");
  });

  it("counts what an import brings", () => {
    expect(importCounts({ presets: 2, penNames: 1 })).toBe("2 presets and 1 pen name");
    expect(importCounts({ presets: 1, penNames: 0 })).toBe("1 preset");
    expect(importCounts({ presets: 0, penNames: 3 })).toBe("3 pen names");
    expect(importCounts({ presets: 0, penNames: 0 })).toBe("nothing new");
  });

  it("joins paths with the folder's own separator", () => {
    expect(joinPath("/books", "a.arnorabook")).toBe("/books/a.arnorabook");
    expect(joinPath("/books/", "a.arnorabook")).toBe("/books/a.arnorabook");
    expect(joinPath("C:\\Books", "a.arnorabook")).toBe("C:\\Books\\a.arnorabook");
    expect(joinPath("C:\\Books\\", "a.arnorabook")).toBe("C:\\Books\\a.arnorabook");
  });
});
