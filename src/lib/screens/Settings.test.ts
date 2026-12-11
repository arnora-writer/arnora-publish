import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { createAppState } from "$lib/app.svelte";
import Settings from "./Settings.svelte";
import Library from "./Library.svelte";

const mockedInvoke = vi.mocked(invoke);
const mockedOpen = vi.mocked(open);

type Handler = (args: Record<string, unknown>) => unknown;
let handlers: Record<string, Handler>;
let calls: [string, Record<string, unknown>][];

const found = { presets: 2, penNames: 1, skipped: 0 };

beforeEach(() => {
  calls = [];
  handlers = {
    epubcheck_status: () => ({
      found: false,
      path: null,
      installHint: "Install it with Homebrew.",
    }),
    arnora_writer_status: (a) => ({
      path: (a.path as string | null) ?? "/data/com.arnorawriter.app/kindling.db",
      available: found,
      problem: null,
      importedAt: null,
    }),
    update_settings: (a) => a.settings,
  };
  mockedOpen.mockReset();
  mockedInvoke.mockReset().mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push([cmd, a]);
    return handlers[cmd]?.(a);
  });
  delete document.documentElement.dataset.theme;
});

afterEach(cleanup);

const called = (cmd: string) => calls.filter(([c]) => c === cmd);

describe("Settings", () => {
  it("changes the theme and goes back", async () => {
    const app = createAppState();
    app.openSettings();
    render(Settings, { app });
    await fireEvent.click(screen.getByLabelText("Dark"));
    await waitFor(() => expect(app.settings.theme).toBe("dark"));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(called("update_settings")[0][1]).toMatchObject({ settings: { theme: "dark" } });
    await fireEvent.click(screen.getByRole("button", { name: "Back to the library" }));
    expect(app.screen).toBe("main");
  });

  it("says Back to the book when one is open", () => {
    const app = createAppState();
    app.book = {} as never;
    render(Settings, { app });
    expect(screen.getByRole("button", { name: "Back to the book" })).toBeTruthy();
  });

  it("picks and clears the default folder", async () => {
    const app = createAppState();
    render(Settings, { app });
    expect(screen.getByTestId("default-folder").textContent).toContain("Next to the manuscript");
    mockedOpen.mockResolvedValueOnce(null);
    await fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    expect(called("update_settings")).toHaveLength(0);
    mockedOpen.mockResolvedValueOnce("/library");
    await fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(app.settings.defaultFolder).toBe("/library"));
    expect(screen.getByTestId("default-folder").textContent).toContain("/library");
    await fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    await waitFor(() => expect(app.settings.defaultFolder).toBeNull());

    mockedOpen.mockRejectedValueOnce(new Error("no picker"));
    await fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    expect(await screen.findByText("Couldn't open the folder picker: no picker")).toBeTruthy();
  });

  it("shows a save failure", async () => {
    handlers.update_settings = () => Promise.reject("The app's settings folder isn't available");
    const app = createAppState();
    render(Settings, { app });
    await fireEvent.click(screen.getByLabelText("Light"));
    expect(
      await screen.findByText(/Couldn't save the settings: The app's settings folder/)
    ).toBeTruthy();
  });

  it("points to EPUBCheck and shows whether it's found", async () => {
    const app = createAppState();
    render(Settings, { app });
    expect(await screen.findByText("EPUBCheck wasn't found")).toBeTruthy();
    expect(screen.getByText("Install it with Homebrew.")).toBeTruthy();

    handlers.epubcheck_status = () => ({
      found: true,
      path: "java -jar /tools/epubcheck.jar",
      installHint: "",
    });
    mockedOpen.mockResolvedValueOnce("/tools/epubcheck.jar");
    await fireEvent.click(screen.getByRole("button", { name: "Choose EPUBCheck…" }));
    expect(await screen.findByText("EPUBCheck is ready")).toBeTruthy();
    expect(screen.getByTestId("epubcheck-path").textContent).toContain("/tools/epubcheck.jar");

    handlers.epubcheck_status = () => Promise.reject("boom");
    await fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(await screen.findByText("Couldn't look for EPUBCheck: boom")).toBeTruthy();
    expect(app.settings.epubcheckPath).toBeNull();

    mockedOpen.mockRejectedValueOnce("no picker");
    await fireEvent.click(screen.getByRole("button", { name: "Choose EPUBCheck…" }));
    expect(await screen.findByText("Couldn't open the file picker: no picker")).toBeTruthy();
  });

  it("imports presets and pen names from Arnora Writer", async () => {
    handlers.import_from_arnora_writer = () => ({
      report: found,
      importedAt: "2026-12-10T12:00:00Z",
      book: null,
    });
    const app = createAppState();
    render(Settings, { app });
    expect((await screen.findByTestId("writer-status")).textContent).toContain(
      "Found 2 presets and 1 pen name to bring over."
    );
    expect(
      screen.getByText(
        /Arnora Writer's own data file \(read only, never changed\): \/data\/com.arnorawriter.app/
      )
    ).toBeTruthy();

    handlers.arnora_writer_status = () => ({
      path: "/data/com.arnorawriter.app/kindling.db",
      available: { presets: 0, penNames: 0, skipped: 3 },
      problem: null,
      importedAt: "2026-12-10T12:00:00Z",
    });
    await fireEvent.click(screen.getByRole("button", { name: "Import presets and pen names" }));
    expect(await screen.findByText("Imported 2 presets and 1 pen name")).toBeTruthy();
    expect(screen.getByText("They're ready in every book.")).toBeTruthy();
    expect(app.settings.arnoraWriterImportedAt).toBe("2026-12-10T12:00:00Z");
    expect(called("import_from_arnora_writer")[0][1]).toEqual({ path: null });
    await waitFor(() =>
      expect(screen.getByTestId("writer-status").textContent).toContain(
        "Everything in Arnora Writer is already here."
      )
    );
    expect(screen.getByTestId("writer-status").textContent).toContain("Last imported");
    expect(screen.getByRole("button", { name: "Import again" })).toHaveProperty("disabled", true);
  });

  it("reports skipped items and import failures", async () => {
    handlers.import_from_arnora_writer = () => ({
      report: { presets: 1, penNames: 0, skipped: 2 },
      importedAt: "2026-12-10T12:00:00Z",
      book: { toBook: 1, toLibrary: 0, removedFromBook: 0 },
    });
    const app = createAppState();
    render(Settings, { app });
    await fireEvent.click(
      await screen.findByRole("button", { name: "Import presets and pen names" })
    );
    expect(await screen.findByText("2 already here, so left as they were.")).toBeTruthy();

    handlers.import_from_arnora_writer = () => Promise.reject("locked");
    handlers.arnora_writer_status = () => ({
      path: "/x",
      available: found,
      problem: null,
      importedAt: "2026-12-10T12:00:00Z",
    });
    await fireEvent.click(screen.getByRole("button", { name: "Import presets and pen names" }));
    expect(await screen.findByText("Couldn't import from Arnora Writer: locked")).toBeTruthy();
  });

  it("asks for the data file when Arnora Writer isn't found, and shows problems", async () => {
    handlers.arnora_writer_status = (a) =>
      a.path
        ? { path: a.path, available: null, problem: "Not a database", importedAt: null }
        : { path: "/data/x/kindling.db", available: null, problem: null, importedAt: null };
    const app = createAppState();
    render(Settings, { app });
    expect((await screen.findByTestId("writer-status")).textContent).toContain(
      "Arnora Writer's data wasn't found"
    );
    mockedOpen.mockResolvedValueOnce(null);
    await fireEvent.click(screen.getByRole("button", { name: "Choose its data file…" }));
    mockedOpen.mockResolvedValueOnce("/elsewhere/kindling.db");
    await fireEvent.click(screen.getByRole("button", { name: "Choose its data file…" }));
    expect(await screen.findByText("Arnora Writer's data couldn't be read")).toBeTruthy();
    expect(screen.getByText("Not a database")).toBeTruthy();
    expect(called("arnora_writer_status").slice(-1)[0][1]).toEqual({
      path: "/elsewhere/kindling.db",
    });
  });

  it("explains when it can't look for Arnora Writer", async () => {
    handlers.arnora_writer_status = () => Promise.reject("no app data");
    const app = createAppState();
    render(Settings, { app });
    expect(await screen.findByText("Couldn't look for Arnora Writer: no app data")).toBeTruthy();
  });

  it("lets the writer pick another file, and reports a picker failure", async () => {
    const app = createAppState();
    render(Settings, { app });
    await screen.findByTestId("writer-status");
    mockedOpen.mockRejectedValueOnce("no picker");
    await fireEvent.click(screen.getByRole("button", { name: "Use another file…" }));
    expect(await screen.findByText("Couldn't open the file picker: no picker")).toBeTruthy();
  });
});

describe("Library settings link", () => {
  it("opens Settings and follows a forced theme for its icon", async () => {
    const app = createAppState();
    app.settings = { ...app.settings, theme: "dark" };
    render(Library, { app });
    const img = screen.getByRole("presentation", { hidden: true }) as HTMLImageElement;
    expect(img.getAttribute("src")).toBe("/arnora/arnora-icon-reversed.svg");
    await fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(app.screen).toBe("settings");
  });
});
