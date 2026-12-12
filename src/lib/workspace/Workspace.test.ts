import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Workspace from "./Workspace.svelte";
import { createAppState } from "$lib/app.svelte";
import { bookFixture } from "../../test/fixtures";
import type { BookSeries, Edition, MatterItem, PenNameProfile, Series } from "./types";
import type { BookInfo } from "$lib/api/types";
import {
  BOOK_ID,
  book,
  coverSpec,
  edition,
  issue,
  matterItem,
  page,
  preset,
  presetSettings,
  printPreview,
  profile,
} from "../../test/publishFixtures";

type Handler = (args: Record<string, unknown>) => unknown;

let editions: Edition[];
let matter: MatterItem[];
let profiles: PenNameProfile[];
let seriesList: Series[];
let bookSeries: BookSeries;
let calls: [string, Record<string, unknown>][];
let overrides: Record<string, Handler>;
let nextMatter = 0;

const presets = [
  preset(),
  preset({
    id: "preset-lm",
    name: "Field notes",
    imprint: null,
    settings: presetSettings({ body_font: "Crimson Pro", heading_font: "Crimson Pro" }),
  }),
];

const handlers: Record<string, Handler> = {
  list_editions: () => editions,
  list_presets: () => presets,
  list_pen_name_profiles: () => profiles,
  list_matter_items: () => matter,
  list_series: () => seriesList,
  get_book_series: () => bookSeries,
  save_series: ({ series: s }) => {
    const next = s as Series;
    seriesList = [...seriesList.filter((x) => x.id !== next.id), next];
    return seriesList;
  },
  set_book_series: ({ value }) => {
    bookSeries = value as BookSeries;
    return seriesList;
  },
  delete_series: ({ seriesId }) => {
    seriesList = seriesList.filter((x) => x.id !== seriesId);
    bookSeries = { series_id: null, series_number: bookSeries.series_number };
    return seriesList;
  },
  create_edition: ({ name, kind }) => {
    const created = edition({
      id: `ed-${editions.length + 1}`,
      name: name as string,
      kind: kind as Edition["kind"],
      trim_size: kind === "epub" ? null : "6x9",
    });
    editions = [...editions, created];
    return created;
  },
  update_edition: ({ edition: e }) => {
    editions = editions.map((x) => (x.id === (e as Edition).id ? (e as Edition) : x));
    return e;
  },
  delete_edition: ({ editionId }) => {
    editions = editions.filter((e) => e.id !== editionId);
  },
  create_matter_item: ({ kind, placement }) => {
    const item = matterItem({
      id: `m-${++nextMatter}`,
      kind: kind as MatterItem["kind"],
      placement: (placement as MatterItem["placement"]) ?? "front",
      position: matter.length,
    });
    matter = [...matter, item];
    return item;
  },
  update_matter_item: ({ item }) => {
    matter = matter.map((m) => (m.id === (item as MatterItem).id ? (item as MatterItem) : m));
    return item;
  },
  delete_matter_item: ({ matterItemId }) => {
    matter = matter.filter((m) => m.id !== matterItemId);
  },
  reorder_matter_items: ({ matterItemIds }) => {
    const ids = matterItemIds as string[];
    matter = matter.map((m) => (ids.includes(m.id) ? { ...m, position: ids.indexOf(m.id) } : m));
  },
  create_pen_name_profile: ({ penName }) => {
    const p = profile({ id: `pn-${profiles.length + 1}`, pen_name: penName as string });
    profiles = [...profiles, p];
    return p;
  },
  update_pen_name_profile: ({ profile: p }) => {
    profiles = profiles.map((x) => (x.id === (p as PenNameProfile).id ? (p as PenNameProfile) : x));
    return p;
  },
  delete_pen_name_profile: ({ profileId }) => {
    profiles = profiles.filter((p) => p.id !== profileId);
  },
  get_book_ir: () => book,
  get_print_flags: () => [],
  set_print_flags: () => undefined,
  preview_print_edition: ({ pages }) =>
    printPreview({
      pageCount: 3,
      preflight: [
        issue({
          code: "short-last-page",
          message: "“One” ends with one line alone on page 3.",
          page: 3,
        }),
      ],
      pages: (pages as number[]).filter((n) => n <= 3).map(page),
    }),
  preview_epub_edition: () => ({
    html: "<html><body><h1>The Bakery</h1></body></html>",
    warnings: ["No cover image. KDP takes the cover separately."],
    preflight: [
      issue({ code: "epub", message: "No cover image. KDP takes the cover separately." }),
    ],
    documentCount: 3,
  }),
  export_epub: ({ path }) => ({
    path,
    documentCount: 3,
    warnings: ["No cover image. KDP takes the cover separately."],
    epubcheck: { version: "5.4.0", fatal: 0, errors: 0, warnings: 0, messages: [] },
    epubcheckHint: null,
    koboPath: null,
  }),
  export_print_pdf: ({ path }) => ({
    path,
    pageCount: 3,
    trimWidthIn: 6,
    trimHeightIn: 9,
    bleed: false,
    marginsIn: { top: 0.75, bottom: 0.75, inside: 0.5, outside: 0.5 },
    passes: 1,
    preflight: [],
  }),
  preview_cover: () => ({
    dataUrl: "data:image/png;base64,AAAA",
    widthPx: 1600,
    heightPx: 1000,
    spec: coverSpec(),
    preflight: [
      issue({
        severity: "error",
        code: "cover-front-missing",
        message: "Choose the front cover art.",
      }),
    ],
  }),
  export_cover: ({ path }) => ({ path, spec: coverSpec(), preflight: [] }),
  export_cover_spec: ({ path }) => ({
    pdfPath: path,
    markdownPath: String(path).replace(/\.pdf$/, ".md"),
    spec: coverSpec(),
  }),
};

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  editions = [edition()];
  matter = [];
  nextMatter = 0;
  profiles = [profile()];
  seriesList = [];
  bookSeries = { series_id: null, series_number: null };
  calls = [];
  overrides = {};
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function () {
    this.open = false;
    this.dispatchEvent(new Event("close"));
  };
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push([cmd, a]);
    const handler = overrides[cmd] ?? handlers[cmd];
    if (!handler) return undefined;
    return structuredClone(await handler(a));
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const called = (cmd: string) => calls.filter(([c]) => c === cmd);
const lastOf = <T>(items: T[]): T | undefined => items[items.length - 1];

function renderWorkspace(patch: Partial<BookInfo> = {}) {
  const app = createAppState();
  const onClose = vi.spyOn(app, "closeBook").mockResolvedValue();
  const info = { ...bookFixture(), ...patch };
  info.book.id = BOOK_ID;
  app.book = info;
  render(Workspace, { app, info });
  return { app, onClose };
}

async function mount() {
  const { app, onClose } = renderWorkspace();
  await screen.findByRole("tab", { name: /KDP Paperback/ });
  return { app, onClose };
}

async function openSection(name: RegExp) {
  await fireEvent.click(screen.getByRole("button", { name }));
}

describe("Workspace", { timeout: 20000 }, () => {
  it("opens on the first edition with a print preview and warnings", async () => {
    await mount();
    expect(screen.getByRole("heading", { name: "Book setup" })).toBeTruthy();
    await waitFor(() => expect(screen.getByAltText("Page 1")).toBeTruthy(), { timeout: 2000 });
    expect(screen.getByAltText("Page 3")).toBeTruthy();
    expect(screen.getByText(/ends with one line alone/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "page 3" })).toBeTruthy();
    expect(screen.getByText(/1 warning\./)).toBeTruthy();
    expect(screen.getByTestId("cover-summary").textContent).toContain(
      "Full cover 12.926 × 9.25 in, spine 0.676 in."
    );
    expect(screen.getByText("3 pages")).toBeTruthy();
    expect(screen.getByText("6 × 9 in")).toBeTruthy();
    // Single pages view and zoom.
    await fireEvent.click(screen.getByRole("button", { name: "Single" }));
    await fireEvent.click(screen.getByRole("button", { name: "100%" }));
    expect(screen.getByRole("button", { name: "100%" }).getAttribute("aria-pressed")).toBe("true");
    await fireEvent.click(screen.getByRole("button", { name: "Lay out again" }));
    await waitFor(() => expect(called("preview_print_edition").length).toBeGreaterThan(1));
  });

  it("offers the edition types when there are none, and adds one", async () => {
    editions = [];
    renderWorkspace();
    await screen.findByText("Choose your first edition");
    await fireEvent.click(screen.getByRole("button", { name: /^EPUB/ }));
    await screen.findByRole("tab", { name: /Ebook/ });
    expect(called("create_edition")[0][1]).toMatchObject({ name: "Ebook", kind: "epub" });
    // Ebook editions have no Page section and show the reading preview.
    expect(screen.queryByRole("button", { name: /^Page/ })).toBeNull();
    const frame = await screen.findByTitle("Ebook preview");
    await waitFor(() => expect(frame.getAttribute("srcdoc")).toContain("The Bakery"));
    await fireEvent.click(screen.getByRole("button", { name: "Phone" }));
    expect((frame as HTMLIFrameElement).style.width).toBe("375px");
    expect(screen.getByRole("button", { name: /Export EPUB/ })).toHaveProperty("disabled", false);
    expect(await screen.findByText(/No cover image/)).toBeTruthy();
  });

  it("shows a load error and retries", async () => {
    overrides.list_presets = () => {
      throw "database locked";
    };
    renderWorkspace();
    await screen.findByText("database locked");
    delete overrides.list_presets;
    await fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await screen.findByRole("tab", { name: /KDP Paperback/ });
  });

  it("saves book setup edits after a pause", async () => {
    await mount();
    await fireEvent.input(screen.getByLabelText("Subtitle"), { target: { value: "A Tale" } });
    await fireEvent.input(screen.getByLabelText("ISBN"), { target: { value: "978" } });
    await waitFor(() => expect(called("update_edition").length).toBe(1), { timeout: 2000 });
    expect(called("update_edition")[0][1].edition).toMatchObject({
      subtitle: "A Tale",
      isbn: "978",
    });
    await fireEvent.input(screen.getByLabelText("Edition name"), { target: { value: " " } });
    await fireEvent.input(screen.getByLabelText("Edition name"), { target: { value: "Paper" } });
    await screen.findByRole("tab", { name: /Paper/ });
    // Choosing no profile.
    await fireEvent.change(screen.getByLabelText("Pen-name profile"), { target: { value: "" } });
    await waitFor(() =>
      expect(lastOf(called("update_edition"))![1].edition).toMatchObject({
        pen_name_profile_id: null,
        name: "Paper",
      })
    );
  });

  it("reports a failed save", async () => {
    overrides.update_edition = () => {
      throw "disk full";
    };
    await mount();
    await fireEvent.input(screen.getByLabelText("Title"), { target: { value: "X" } });
    await screen.findByText(/Couldn't save KDP Paperback: disk full/, undefined, { timeout: 2000 });
    await fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/disk full/)).toBeNull();
  });

  it("keeps the header to the title, Export all and Close book", async () => {
    await mount();
    await screen.findByRole("tab", { name: /KDP Paperback/ });
    const header = document.querySelector<HTMLElement>("header.pw-appbar")!;
    expect(
      within(header)
        .getAllByRole("button")
        .map((b) => b.textContent)
    ).toEqual(["Export all…", "Close book", "+ Add edition"]);
    expect(screen.queryByRole("button", { name: "Narrator's manuscript…" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Update manuscript…" })).toBeNull();
  });

  it("expands the preview to the window and to full screen, and back", async () => {
    await mount();
    const preview = screen.getByRole("region", { name: "Preview" });
    await fireEvent.click(screen.getByRole("button", { name: "Expand preview" }));
    expect(preview.classList.contains("pw-expanded")).toBe(true);
    const setFullscreen = vi.mocked(getCurrentWindow().setFullscreen);
    setFullscreen.mockClear();
    await fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
    await screen.findByRole("button", { name: "Exit full screen" });
    expect(setFullscreen).toHaveBeenLastCalledWith(true);
    // Escape leaves full screen and the expanded view together.
    await fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(setFullscreen).toHaveBeenLastCalledWith(false));
    expect(preview.classList.contains("pw-expanded")).toBe(false);
    // Other keys, or Escape when not expanded, do nothing.
    await fireEvent.keyDown(window, { key: "Escape" });
    await fireEvent.click(screen.getByRole("button", { name: "Expand preview" }));
    await fireEvent.keyDown(window, { key: "a" });
    expect(preview.classList.contains("pw-expanded")).toBe(true);
    await fireEvent.click(screen.getByRole("button", { name: "Back to editing" }));
    expect(preview.classList.contains("pw-expanded")).toBe(false);
    expect(setFullscreen).toHaveBeenCalledTimes(2);
  });

  it("keeps the preview expanded when Escape closes a dialog, and reports a full screen error", async () => {
    await mount();
    await fireEvent.click(screen.getByRole("button", { name: "Expand preview" }));
    const dialog = document.createElement("dialog");
    dialog.setAttribute("open", "");
    document.body.append(dialog);
    await fireEvent.keyDown(window, { key: "Escape" });
    const preview = screen.getByRole("region", { name: "Preview" });
    expect(preview.classList.contains("pw-expanded")).toBe(true);
    dialog.remove();
    vi.mocked(getCurrentWindow().setFullscreen).mockRejectedValueOnce("not allowed");
    await fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
    expect(await screen.findByText("Couldn't change full screen: not allowed")).toBeTruthy();
  });

  it("adds, switches and deletes editions", async () => {
    await mount();
    await fireEvent.click(screen.getByRole("button", { name: /Add edition/ }));
    await fireEvent.click(screen.getByRole("button", { name: /^KDP hardcover/ }));
    await screen.findByRole("tab", { name: /KDP Hardcover/ });
    expect(screen.getByRole("tab", { name: /KDP Hardcover/ }).getAttribute("aria-selected")).toBe(
      "true"
    );
    await fireEvent.click(screen.getByRole("tab", { name: /KDP Paperback/ }));
    await fireEvent.click(screen.getByRole("tab", { name: /KDP Paperback/ }));
    await fireEvent.click(screen.getByRole("button", { name: "Delete edition…" }));
    await fireEvent.click(screen.getByRole("button", { name: "Keep it" }));
    await fireEvent.click(screen.getByRole("button", { name: "Delete edition…" }));
    await fireEvent.click(screen.getByRole("button", { name: "Delete KDP Paperback" }));
    await waitFor(() => expect(screen.queryByRole("tab", { name: /KDP Paperback/ })).toBeNull());
    expect(called("delete_edition")[0][1]).toEqual({ editionId: "ed-1" });
  });

  it("reports failures to add or delete an edition", async () => {
    overrides.create_edition = () => {
      throw "nope";
    };
    overrides.delete_edition = () => {
      throw "locked";
    };
    await mount();
    await fireEvent.click(screen.getByRole("button", { name: /Add edition/ }));
    await fireEvent.click(screen.getByRole("button", { name: /^IngramSpark/ }));
    await screen.findByText(/Couldn't add the edition: nope/);
    await fireEvent.click(screen.getByRole("button", { name: "Delete edition…" }));
    await fireEvent.click(screen.getByRole("button", { name: "Delete KDP Paperback" }));
    await screen.findByText(/Couldn't delete KDP Paperback: locked/);
  });

  it("changes design settings as overrides and resets them", async () => {
    await mount();
    await openSection(/^Design/);
    await fireEvent.click(screen.getByLabelText(/Drop cap/));
    await fireEvent.input(screen.getByLabelText("Body size, pt"), { target: { value: "12" } });
    await fireEvent.input(screen.getByLabelText(/Leading, pt/), { target: { value: "99" } });
    await fireEvent.change(screen.getByLabelText("Chapter number"), {
      target: { value: "numeral" },
    });
    await fireEvent.change(screen.getByLabelText("Heading alignment"), {
      target: { value: "left" },
    });
    await fireEvent.change(screen.getByLabelText("Running heads"), { target: { value: "none" } });
    await fireEvent.change(screen.getByLabelText("Scene break ornament"), {
      target: { value: "❦" },
    });
    await fireEvent.change(screen.getByLabelText("Body font"), {
      target: { value: "Cormorant Garamond" },
    });
    await fireEvent.change(screen.getByLabelText("Heading font"), {
      target: { value: "EB Garamond" },
    });
    await fireEvent.input(screen.getByLabelText("Chapter sink, in"), { target: { value: "3" } });
    for (const label of [
      /Justify paragraphs/,
      /Small caps lead-in/,
      /Chapters start on a right-hand page/,
      /Small caps running heads/,
    ])
      await fireEvent.click(screen.getByLabelText(label));
    expect(screen.getByText(/settings differ from the preset/)).toBeTruthy();
    await waitFor(() => expect(called("update_edition").length).toBeGreaterThan(0), {
      timeout: 2000,
    });
    expect(lastOf(called("update_edition"))![1].edition).toMatchObject({
      settings: {
        preset_overrides: {
          drop_cap: true,
          body_size_pt: 12,
          chapter_number_style: "numeral",
          heading_align: "left",
          running_heads: "none",
          scene_break_glyph: "❦",
          chapter_sink_in: 3,
        },
      },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Reset to preset" }));
    expect(screen.queryByText(/differ from the preset/)).toBeNull();
    // A preset with fonts that aren't bundled warns.
    await fireEvent.change(screen.getByLabelText("Imprint preset"), {
      target: { value: "preset-lm" },
    });
    await screen.findByText(/Crimson Pro isn't bundled/);
    expect(screen.getAllByRole("option", { name: "Crimson Pro (not bundled)" })).toHaveLength(2);
    await fireEvent.change(screen.getByLabelText("Body font"), {
      target: { value: "EB Garamond" },
    });
    expect(screen.getByText(/1 setting differs/)).toBeTruthy();
  });

  it("sets the kind of book: poetry, run-on poems, large print, compact margins and notes", async () => {
    await mount();
    await openSection(/^Design/);
    expect(screen.queryByLabelText(/Run poems on/)).toBeNull();
    await fireEvent.click(screen.getByLabelText(/Poetry: keep every line as written/));
    await fireEvent.click(screen.getByLabelText(/Run poems on/));
    await fireEvent.click(screen.getByLabelText(/Large print/));
    await fireEvent.click(screen.getByLabelText(/Compact margins/));
    await fireEvent.change(screen.getByLabelText("Notes"), { target: { value: "endnotes" } });
    await waitFor(
      () =>
        expect(lastOf(called("update_edition"))?.[1].edition).toMatchObject({
          settings: {
            preset_overrides: {
              verse: true,
              run_on_chapters: true,
              large_print: true,
              compact_margins: true,
              notes: "endnotes",
            },
          },
        }),
      { timeout: 2000 }
    );
  });

  it("edits page settings", async () => {
    await mount();
    await openSection(/^Page/);
    await waitFor(() => expect(screen.getByText(/for 3 pages/)).toBeTruthy(), { timeout: 2000 });
    await fireEvent.change(screen.getByLabelText("Trim size"), { target: { value: "5x8" } });
    await fireEvent.change(screen.getByLabelText("Trim size"), { target: { value: "custom" } });
    const custom = screen.getByLabelText("Custom trim, inches");
    await fireEvent.input(custom, { target: { value: "huge" } });
    expect(screen.getByText(/Enter width x height/)).toBeTruthy();
    await fireEvent.input(custom, { target: { value: "5.5x8.25" } });
    await fireEvent.change(screen.getByLabelText("Trim size"), { target: { value: "6x9" } });
    await fireEvent.click(screen.getByLabelText("White"));
    await fireEvent.click(screen.getByLabelText(/^Bleed/));
    await fireEvent.click(screen.getByLabelText(/Strict widows/));
    await fireEvent.click(screen.getByLabelText("Off"));
    await fireEvent.click(screen.getByLabelText("Preset"));
    await fireEvent.click(screen.getByLabelText("On"));
    await fireEvent.click(screen.getByLabelText("None"));
    await fireEvent.click(screen.getByLabelText(/Automatic margins/));
    const gutter = screen.getByLabelText("Inside (gutter), in");
    expect((gutter as HTMLInputElement).value).toBe("0.5");
    await fireEvent.input(gutter, { target: { value: "0.875" } });
    await fireEvent.input(screen.getByLabelText("Top, in"), { target: { value: "x" } });
    await fireEvent.input(screen.getByLabelText("Top, in"), { target: { value: "1" } });
    await fireEvent.input(screen.getByLabelText("Bottom, in"), { target: { value: "0.8" } });
    await fireEvent.input(screen.getByLabelText("Outside, in"), { target: { value: "0.6" } });
    await waitFor(
      () =>
        expect(lastOf(called("update_edition"))?.[1].edition).toMatchObject({
          trim_size: "6x9",
          paper: "white",
          settings: {
            bleed: true,
            strict_widows: true,
            hyphenation: true,
            front_matter_folios: "unnumbered",
            custom_margins_in: { top: 1, bottom: 0.8, inside: 0.875, outside: 0.6 },
          },
        }),
      { timeout: 2000 }
    );
    await fireEvent.click(screen.getByLabelText(/Automatic margins/));
    expect(screen.queryByLabelText("Top, in")).toBeNull();
  });

  it("adds the standard matter, reorders, edits and deletes pages", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    editions = [edition(), edition({ id: "ed-2", name: "Ebook", kind: "epub", trim_size: null })];
    await mount();
    await openSection(/^Matter/);
    await fireEvent.click(screen.getByRole("button", { name: "Add the standard pages" }));
    await screen.findByRole("list", { name: "Back matter" });
    expect(called("create_matter_item")).toHaveLength(9);
    const front = screen.getByRole("list", { name: "Front matter" });
    expect(within(front).getAllByRole("listitem")).toHaveLength(6);

    await fireEvent.click(screen.getByRole("button", { name: "Move Half title down" }));
    await waitFor(() => expect(called("reorder_matter_items")).toHaveLength(1));
    expect(called("reorder_matter_items")[0][1].matterItemIds).toEqual([
      "m-2",
      "m-1",
      "m-3",
      "m-4",
      "m-5",
      "m-6",
    ]);
    await fireEvent.click(screen.getByRole("button", { name: "Move Half title up" }));
    await waitFor(() => expect(called("reorder_matter_items")).toHaveLength(2));

    // A generated page has nothing to write.
    await fireEvent.click(screen.getByRole("button", { name: "Title page" }));
    expect(screen.getByText(/laid out for you/)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Title page" }));
    expect(screen.queryByText(/laid out for you/)).toBeNull();

    // A written page: heading, editions, placement.
    await fireEvent.click(screen.getByRole("button", { name: "Copyright" }));
    expect(screen.getByText(/pen-name profile's copyright text/)).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Copyright text" })).toBeTruthy();
    await fireEvent.input(screen.getByLabelText("Heading"), { target: { value: "Legal" } });
    const group = screen.getByRole("group", { name: "Edit Legal" });
    await fireEvent.click(within(group).getByLabelText("Ebook"));
    await waitFor(() =>
      expect(lastOf(called("update_matter_item"))?.[1].item).toMatchObject({
        title: "Legal",
        all_editions: false,
        edition_ids: ["ed-1"],
      })
    );
    await fireEvent.click(within(group).getByLabelText("Back"));
    await waitFor(() =>
      expect(lastOf(called("update_matter_item"))?.[1].item).toMatchObject({ placement: "back" })
    );
    await fireEvent.click(screen.getByRole("button", { name: "Delete page" }));
    await waitFor(() => expect(called("delete_matter_item")).toHaveLength(1));
    expect(screen.queryByRole("group", { name: /Edit Legal/ })).toBeNull();

    // Add one more from the picker.
    await fireEvent.change(screen.getByLabelText("Add page"), { target: { value: "epigraph" } });
    await screen.findByRole("group", { name: "Edit Epigraph" });
    await fireEvent.change(screen.getByLabelText("Add page"), { target: { value: "" } });
  });

  it("drags matter to reorder and between placements", async () => {
    matter = [
      matterItem({ id: "a", kind: "dedication", position: 0 }),
      matterItem({ id: "b", kind: "epigraph", position: 1 }),
      matterItem({ id: "c", kind: "acknowledgments", placement: "back", position: 0 }),
    ];
    await mount();
    await openSection(/^Matter/);
    const rows = () =>
      within(screen.getByRole("list", { name: "Front matter" })).getAllByRole("listitem");
    await fireEvent.dragStart(rows()[1]);
    await fireEvent.dragOver(rows()[0]);
    await fireEvent.drop(rows()[0]);
    await waitFor(() => expect(called("reorder_matter_items")).toHaveLength(1));
    expect(called("reorder_matter_items")[0][1].matterItemIds).toEqual(["b", "a"]);
    // Dropping on itself changes nothing.
    await fireEvent.dragStart(rows()[0]);
    await fireEvent.drop(rows()[0]);
    await fireEvent.dragEnd(rows()[0]);
    // Into the back matter list.
    await fireEvent.dragStart(rows()[0]);
    await fireEvent.drop(screen.getByRole("list", { name: "Back matter" }));
    await waitFor(() =>
      expect(lastOf(called("update_matter_item"))?.[1].item).toMatchObject({ placement: "back" })
    );
    // A drop with nothing dragged is ignored.
    await fireEvent.drop(screen.getByRole("list", { name: "Back matter" }));
    expect(called("reorder_matter_items")).toHaveLength(1);
  });

  it("reports matter failures", async () => {
    matter = [matterItem({ id: "a" }), matterItem({ id: "b", kind: "epigraph", position: 1 })];
    for (const cmd of [
      "create_matter_item",
      "reorder_matter_items",
      "update_matter_item",
      "delete_matter_item",
    ])
      overrides[cmd] = () => {
        throw `${cmd} failed`;
      };
    await mount();
    await openSection(/^Matter/);
    await fireEvent.change(screen.getByLabelText("Add page"), { target: { value: "custom" } });
    await screen.findByText(/Couldn't add the page/);
    await fireEvent.click(screen.getByRole("button", { name: "Move Epigraph up" }));
    await screen.findByText(/Couldn't reorder the pages/);
    await fireEvent.click(screen.getByRole("button", { name: "Dedication" }));
    await fireEvent.click(screen.getByLabelText("Back"));
    await screen.findByText(/Couldn't save the page/);
    await fireEvent.click(screen.getByRole("button", { name: "Delete page" }));
    await screen.findByText(/Couldn't delete the page/);
    matter = [];
  });

  it("adds only the missing standard pages and puts them in order", async () => {
    matter = [
      matterItem({ id: "a", kind: "dedication", position: 0 }),
      matterItem({ id: "b", kind: "title", position: 1 }),
    ];
    await mount();
    await openSection(/^Matter/);
    expect(screen.getByText(/Adds half title, also by, copyright/)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Add the missing standard pages" }));
    await waitFor(() => expect(called("reorder_matter_items")).toHaveLength(2));
    expect(called("create_matter_item")).toHaveLength(7);
    const front = called("reorder_matter_items")[0][1].matterItemIds as string[];
    expect(front.indexOf("b")).toBeLessThan(front.indexOf("a"));
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Add the missing standard pages" })).toBeNull()
    );
    matter = [];
  });

  it("reports a failure to add the standard pages", async () => {
    overrides.create_matter_item = () => {
      throw "boom";
    };
    await mount();
    await openSection(/^Matter/);
    await fireEvent.click(screen.getByRole("button", { name: "Add the standard pages" }));
    await screen.findByText(/Couldn't add the standard pages: boom/);
  });

  it("creates, edits and deletes pen-name profiles", async () => {
    profiles = [profile({ also_by: [{ title: "Old", series: null, url: "u" }] })];
    await mount();
    await fireEvent.click(screen.getByRole("button", { name: "New profile" }));
    await fireEvent.click(screen.getByRole("button", { name: "Save profile" }));
    expect(screen.getByText("Enter a pen name to continue.")).toBeTruthy();
    await fireEvent.input(screen.getByLabelText(/^Pen name/), {
      target: { value: "Ada Thorne" },
    });
    await fireEvent.input(screen.getByLabelText("Imprint"), {
      target: { value: "Harbor Lane Press" },
    });
    await fireEvent.input(screen.getByLabelText("Website"), { target: { value: "https://a.b" } });
    await fireEvent.input(screen.getByLabelText("Newsletter link"), {
      target: { value: "https://a.b/n" },
    });
    await fireEvent.input(screen.getByLabelText("Copyright text"), {
      target: { value: "© {year} {pen_name}" },
    });
    await fireEvent.input(screen.getByLabelText("Author bio"), { target: { value: "Bio one" } });
    await fireEvent.input(screen.getByLabelText("Also by"), {
      target: { value: "Quiet Hours | Hollow Lane" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Save profile" }));
    await waitFor(() => expect(called("update_pen_name_profile")).toHaveLength(1));
    expect(called("update_pen_name_profile")[0][1].profile).toMatchObject({
      pen_name: "Ada Thorne",
      imprint: "Harbor Lane Press",
      copyright_template: "© {year} {pen_name}",
      bio_html: "<p>Bio one</p>",
      also_by: [{ title: "Quiet Hours", series: "Hollow Lane", url: null }],
    });
    // The new profile is chosen for the edition.
    await waitFor(() =>
      expect((screen.getByLabelText("Pen-name profile") as HTMLSelectElement).value).toBe("pn-2")
    );
    await fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    expect((screen.getByLabelText(/^Pen name/) as HTMLInputElement).value).toBe("Ada Thorne");
    await fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    await fireEvent.click(screen.getByRole("button", { name: "Save profile" }));
    await waitFor(() => expect(called("update_pen_name_profile")).toHaveLength(2));
    await fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    await fireEvent.click(screen.getByRole("button", { name: "Delete profile" }));
    await waitFor(() => expect(called("delete_pen_name_profile")).toHaveLength(1));
    await waitFor(() =>
      expect((screen.getByLabelText("Pen-name profile") as HTMLSelectElement).value).toBe("")
    );
  });

  it("puts the book in a series and edits the series", async () => {
    await mount();
    expect((screen.getByLabelText("Number in series") as HTMLInputElement).disabled).toBe(true);
    await fireEvent.click(screen.getByRole("button", { name: "New series" }));
    await fireEvent.click(screen.getByRole("button", { name: "Save series" }));
    expect(screen.getByText("Enter the series name to continue.")).toBeTruthy();
    await fireEvent.input(screen.getByLabelText(/^Series name/), {
      target: { value: "The Lantern Ledger" },
    });
    await fireEvent.input(screen.getByLabelText("Books in the series"), {
      target: { value: "Harbour Lamps | 1 | https://store.example/1\nSecond Light" },
    });
    await fireEvent.input(screen.getByLabelText("Newsletter text"), {
      target: { value: "Join the Ledger readers." },
    });
    await fireEvent.click(screen.getByLabelText("Series line on the title page"));
    await fireEvent.click(screen.getByRole("button", { name: "Save series" }));
    await waitFor(() => expect(called("set_book_series")).toHaveLength(1));
    const saved = called("save_series")[0][1].series as Series;
    expect(saved).toMatchObject({
      name: "The Lantern Ledger",
      pen_name_profile_id: null,
      title_line: "",
      newsletter_html: "<p>Join the Ledger readers.</p>",
      books: [
        { book_id: null, title: "Harbour Lamps", number: "1", url: "https://store.example/1" },
        { book_id: null, title: "Second Light", number: null, url: null },
      ],
    });
    // A new series takes the book in straight away.
    expect(called("set_book_series")[0][1].value).toEqual({
      series_id: saved.id,
      series_number: null,
    });
    await waitFor(() =>
      expect((screen.getByLabelText("Series") as HTMLSelectElement).value).toBe(saved.id)
    );
    await fireEvent.input(screen.getByLabelText("Number in series"), { target: { value: "2" } });
    await waitFor(() =>
      expect(lastOf(called("set_book_series"))?.[1].value).toEqual({
        series_id: saved.id,
        series_number: "2",
      })
    );

    // Editing keeps the book where it is; the line comes back on.
    await fireEvent.click(screen.getByRole("button", { name: "Edit series" }));
    expect((screen.getByLabelText(/^Series name/) as HTMLInputElement).value).toBe(
      "The Lantern Ledger"
    );
    await fireEvent.click(screen.getByLabelText("Series line on the title page"));
    await fireEvent.input(screen.getByLabelText("Title page line"), {
      target: { value: "A {series} novel" },
    });
    await fireEvent.change(screen.getByLabelText("Pen name"), { target: { value: "pn-1" } });
    await fireEvent.click(screen.getByRole("button", { name: "Save series" }));
    await waitFor(() => expect(called("save_series")).toHaveLength(2));
    expect(called("save_series")[1][1].series).toMatchObject({
      title_line: "A {series} novel",
      pen_name_profile_id: "pn-1",
    });
    expect(called("set_book_series")).toHaveLength(2);

    // Leaving the series, then deleting it.
    await fireEvent.change(screen.getByLabelText("Series"), { target: { value: "" } });
    await waitFor(() =>
      expect(lastOf(called("set_book_series"))?.[1].value).toEqual({
        series_id: null,
        series_number: "2",
      })
    );
    await fireEvent.change(screen.getByLabelText("Series"), { target: { value: saved.id } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Edit series" })).toBeTruthy());
    await fireEvent.click(screen.getByRole("button", { name: "Edit series" }));
    await fireEvent.click(screen.getByRole("button", { name: "Delete series" }));
    await waitFor(() => expect(called("delete_series")).toHaveLength(1));
    await waitFor(() =>
      expect((screen.getByLabelText("Series") as HTMLSelectElement).value).toBe("")
    );
  });

  it("reports series failures", async () => {
    seriesList = [
      {
        id: "sr-1",
        name: "Northlight Tales",
        pen_name_profile_id: "pn-1",
        title_line: null,
        newsletter_html: null,
        books: [{ book_id: "book-1", title: "The Bakery", number: "1", url: null }],
        created_at: "",
        modified_at: "",
      },
    ];
    bookSeries = { series_id: "sr-1", series_number: "1" };
    overrides.save_series = () => {
      throw "full";
    };
    overrides.delete_series = () => {
      throw "locked";
    };
    overrides.set_book_series = () => {
      throw "nope";
    };
    await mount();
    expect((screen.getByLabelText("Number in series") as HTMLInputElement).value).toBe("1");
    await fireEvent.input(screen.getByLabelText("Number in series"), { target: { value: "3" } });
    await screen.findByText(/Couldn't change the book's series: nope/);
    await fireEvent.click(screen.getByRole("button", { name: "Edit series" }));
    expect((screen.getByLabelText("Books in the series") as HTMLTextAreaElement).value).toBe(
      "The Bakery | 1"
    );
    await fireEvent.click(screen.getByRole("button", { name: "Save series" }));
    await screen.findByText(/Couldn't save the series: full/);
    await fireEvent.click(screen.getByRole("button", { name: "Delete series" }));
    await screen.findByText(/Couldn't delete the series: locked/);
  });

  it("reports pen-name profile failures", async () => {
    overrides.update_pen_name_profile = () => {
      throw "bad";
    };
    overrides.delete_pen_name_profile = () => {
      throw "worse";
    };
    editions = [edition({ pen_name_profile_id: "pn-1" })];
    await mount();
    await fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    await fireEvent.click(screen.getByRole("button", { name: "Save profile" }));
    await screen.findByText(/Couldn't save the pen-name profile: bad/);
    await fireEvent.click(screen.getByRole("button", { name: "Delete profile" }));
    await screen.findByText(/Couldn't delete the pen-name profile: worse/);
  });

  it("exports the print PDF and reveals it", async () => {
    vi.mocked(save).mockResolvedValueOnce(null).mockResolvedValueOnce("/books/ledger.pdf");
    await mount();
    await fireEvent.click(screen.getByRole("button", { name: /Export print PDF/ }));
    expect(called("export_print_pdf")).toHaveLength(0);
    expect(vi.mocked(save).mock.calls[0][0]).toMatchObject({
      defaultPath: "The Lantern Ledger - KDP Paperback.pdf",
    });
    await fireEvent.click(screen.getByRole("button", { name: /Export print PDF/ }));
    await screen.findByText("/books/ledger.pdf");
    expect(called("export_print_pdf")[0][1]).toEqual({
      editionId: "ed-1",
      path: "/books/ledger.pdf",
    });
    vi.mocked(revealItemInDir).mockRejectedValueOnce("gone");
    await fireEvent.click(screen.getByRole("button", { name: "Show file" }));
    await screen.findByText(/Couldn't show the file: gone/);
  });

  it("reports a failed export and a broken preview", async () => {
    vi.mocked(save).mockResolvedValue("/x.pdf");
    overrides.export_print_pdf = () => {
      throw "no space";
    };
    editions = [edition({ title: 'Bad/Name?: "x"' })];
    await mount();
    await fireEvent.click(screen.getByRole("button", { name: /Export print PDF/ }));
    await screen.findByText(/Couldn't export the PDF: no space/);
    expect(lastOf(vi.mocked(save).mock.calls)![0]).toMatchObject({
      defaultPath: "BadName x - KDP Paperback.pdf",
    });
  });

  it("shows a preview error and blocks export", async () => {
    overrides.preview_print_edition = () => {
      throw "Choose a trim size first.";
    };
    await mount();
    await screen.findByText("Choose a trim size first.", undefined, { timeout: 2000 });
    expect(screen.getByRole("button", { name: /Export print PDF/ })).toHaveProperty(
      "disabled",
      true
    );
  });

  it("shows an error when the ebook can't load", async () => {
    editions = [edition({ kind: "epub", trim_size: null })];
    overrides.preview_epub_edition = () => {
      throw "no book";
    };
    await mount();
    await screen.findByText("no book");
    expect(screen.getByRole("button", { name: /Export EPUB/ })).toHaveProperty("disabled", true);
  });

  async function mountEbook() {
    editions = [edition({ name: "Ebook", kind: "epub", trim_size: null, paper: null })];
    renderWorkspace();
    await screen.findByRole("tab", { name: /Ebook/ });
  }

  it("exports the EPUB and shows that EPUBCheck passed", async () => {
    vi.mocked(save).mockReset();
    vi.mocked(save).mockResolvedValueOnce(null).mockResolvedValueOnce("/books/ledger.epub");
    await mountEbook();
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    expect(called("export_epub")).toHaveLength(0);
    expect(vi.mocked(save).mock.calls[0][0]).toMatchObject({
      defaultPath: "The Lantern Ledger - Ebook.epub",
      filters: [{ name: "EPUB", extensions: ["epub"] }],
    });
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    await screen.findByText("/books/ledger.epub");
    expect(called("export_epub")[0][1]).toEqual({ editionId: "ed-1", path: "/books/ledger.epub" });
    expect(screen.getByText(/Saved the EPUB to/)).toBeTruthy();
    expect(screen.getByTestId("epubcheck-result").textContent).toMatch(
      /EPUBCheck 5\.4\.0 found no errors\. Stores should accept this file\./
    );
    // A change clears the report.
    await fireEvent.input(screen.getByLabelText("Subtitle"), { target: { value: "S" } });
    expect(screen.queryByTestId("epubcheck-result")).toBeNull();
  });

  it("shows EPUBCheck errors and warnings", async () => {
    vi.mocked(save).mockResolvedValue("/x.epub");
    overrides.export_epub = ({ path }) => ({
      path,
      documentCount: 3,
      warnings: ["EPUBCheck Error RSC-005 in OEBPS/a.xhtml:1:1: bad"],
      epubcheck: { version: "5.4.0", fatal: 0, errors: 1, warnings: 0, messages: [] },
      epubcheckHint: null,
    });
    await mountEbook();
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    await screen.findByText(/RSC-005/);
    expect(screen.getByTestId("epubcheck-result").textContent).toMatch(/found 1\s+error\./);
    expect(screen.getByTestId("preflight").textContent).toContain(
      "EPUBCheck 5.4.0 found 1 error. Stores will reject the file"
    );

    overrides.export_epub = ({ path }) => ({
      path,
      documentCount: 3,
      warnings: [],
      epubcheck: { version: "5.4.0", fatal: 1, errors: 1, warnings: 0, messages: [] },
      epubcheckHint: null,
    });
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    await waitFor(() =>
      expect(screen.getByTestId("epubcheck-result").textContent).toMatch(/found 2\s+errors/)
    );

    overrides.export_epub = ({ path }) => ({
      path,
      documentCount: 3,
      warnings: [],
      epubcheck: { version: "5.4.0", fatal: 0, errors: 0, warnings: 2, messages: [] },
      epubcheckHint: null,
    });
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    await waitFor(() =>
      expect(screen.getByTestId("epubcheck-result").textContent).toMatch(
        /no errors, and 2 warnings to look at/
      )
    );
    overrides.export_epub = ({ path }) => ({
      path,
      documentCount: 3,
      warnings: [],
      epubcheck: { version: "5.4.0", fatal: 0, errors: 0, warnings: 1, messages: [] },
      epubcheckHint: null,
    });
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    await waitFor(() =>
      expect(screen.getByTestId("epubcheck-result").textContent).toMatch(/1 warning to look at/)
    );
  });

  it("blocks print export on preflight errors but still exports the cover spec", async () => {
    vi.mocked(save).mockReset();
    vi.mocked(save)
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce("/books/cover.pdf")
      .mockResolvedValueOnce("/books/again.pdf");
    overrides.preview_print_edition = ({ pages }) =>
      printPreview({
        preflight: [
          issue({ severity: "error", code: "margin", message: "The top margin is too small." }),
          issue({ code: "small-body", message: "Body text is 9pt." }),
        ],
        cover: coverSpec({ spineExact: false }),
        pages: (pages as number[]).filter((n) => n <= 3).map(page),
      });
    await mount();
    await screen.findByText("The top margin is too small.");
    expect(screen.getByText(/1 error and 1 warning\. Errors stop the export\./)).toBeTruthy();
    expect(screen.getByText("Fix the preflight error first.")).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: /Export print PDF/ }) as HTMLButtonElement).disabled
    ).toBe(true);
    expect(screen.getByTestId("cover-summary").textContent).toContain("(estimate)");

    const coverButton = screen.getByRole("button", { name: /Export cover spec/ });
    await fireEvent.click(coverButton);
    expect(called("export_cover_spec")).toHaveLength(0);
    expect(vi.mocked(save).mock.calls[0][0]).toMatchObject({
      defaultPath: "The Lantern Ledger - KDP Paperback - Cover spec.pdf",
    });
    await fireEvent.click(coverButton);
    await screen.findByText("/books/cover.pdf");
    expect(called("export_cover_spec")[0][1]).toEqual({
      editionId: "ed-1",
      path: "/books/cover.pdf",
    });
    vi.mocked(revealItemInDir).mockResolvedValueOnce(undefined);
    await fireEvent.click(screen.getByRole("button", { name: "Show file" }));
    expect(vi.mocked(revealItemInDir)).toHaveBeenLastCalledWith("/books/cover.pdf");

    overrides.export_cover_spec = () => {
      throw "no room";
    };
    await fireEvent.click(coverButton);
    await screen.findByText(/Couldn't export the cover spec: no room/);
  });

  it("shows a clean preflight and many errors in plain words", async () => {
    overrides.preview_print_edition = ({ pages }) =>
      printPreview({ pages: (pages as number[]).filter((n) => n <= 3).map(page) });
    await mount();
    await screen.findByText("No problems found.");
    overrides.preview_print_edition = () =>
      printPreview({
        preflight: [
          issue({ severity: "error", code: "a", message: "One." }),
          issue({ severity: "error", code: "b", message: "Two.", page: 4 }),
          issue({ code: "c", message: "Three." }),
          issue({ code: "d", message: "Four." }),
        ],
      });
    await fireEvent.click(screen.getByRole("button", { name: "Lay out again" }));
    await screen.findByText(/2 errors and 2 warnings/);
    expect(screen.getByText("Fix the 2 preflight errors first.")).toBeTruthy();
  });

  it("blocks an ebook with a bad ISBN and lists EPUBCheck errors in preflight", async () => {
    overrides.preview_epub_edition = () => ({
      html: "<html><body></body></html>",
      warnings: [],
      preflight: [
        issue({ severity: "error", code: "isbn-invalid", message: "The ISBN is wrong." }),
      ],
      documentCount: 1,
    });
    await mountEbook();
    await screen.findByText("The ISBN is wrong.");
    expect(
      (screen.getByRole("button", { name: /Export EPUB/ }) as HTMLButtonElement).disabled
    ).toBe(true);
    expect(screen.getByText("Fix the preflight error first.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Export cover spec/ })).toBeNull();
  });

  it("explains how to install EPUBCheck, and reports failed exports", async () => {
    vi.mocked(save).mockResolvedValue("/x.epub");
    overrides.export_epub = ({ path }) => ({
      path,
      documentCount: 3,
      warnings: [],
      epubcheck: null,
      epubcheckHint: "EPUBCheck isn't installed. brew install epubcheck",
    });
    await mountEbook();
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    await screen.findByText(/brew install epubcheck/);
    overrides.export_epub = () => {
      throw "disk full";
    };
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    await screen.findByText(/Couldn't export the EPUB: disk full/);
  });

  it("edits the ebook's cover, listing and language", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await mountEbook();
    const saved = () => lastOf(called("update_edition"))![1].edition as Edition;
    const flush = async () => {
      await vi.advanceTimersByTimeAsync(600);
    };

    expect(screen.getByText(/strictest cover rules/)).toBeTruthy();
    await fireEvent.change(screen.getByLabelText("Tuned for"), { target: { value: "kobo" } });
    await flush();
    expect(saved().settings.ebook?.store).toBe("kobo");
    expect(screen.getByText(/Kobo's cover shape/)).toBeTruthy();

    vi.mocked(open).mockResolvedValueOnce("/art/cover.jpg");
    await fireEvent.click(screen.getByRole("button", { name: "Choose cover…" }));
    await screen.findByText("cover.jpg");
    await flush();
    expect(saved().settings.ebook?.cover_image_path).toBe("/art/cover.jpg");
    await fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await flush();
    expect(saved().settings.ebook?.cover_image_path).toBeNull();

    vi.mocked(open).mockRejectedValueOnce("no dialog");
    await fireEvent.click(screen.getByRole("button", { name: "Choose cover…" }));
    await screen.findByText(/Couldn't choose the cover: no dialog/);
    vi.mocked(open).mockResolvedValueOnce(null);
    await fireEvent.click(screen.getByRole("button", { name: "Choose cover…" }));

    await fireEvent.input(screen.getByLabelText("Description"), {
      target: { value: "A baker and a river." },
    });
    await fireEvent.input(screen.getByLabelText("Subjects"), {
      target: { value: "FICTION / Fantasy\n\n Cozy " },
    });
    await fireEvent.input(screen.getByLabelText("Rights"), { target: { value: "CC BY" } });
    await fireEvent.input(screen.getByLabelText("Accessibility summary"), {
      target: { value: " " },
    });
    await fireEvent.input(screen.getByLabelText("Language"), { target: { value: " sv " } });
    await flush();
    const e = saved();
    expect(e.settings.ebook).toMatchObject({
      description: "A baker and a river.",
      subjects: ["FICTION / Fantasy", "Cozy"],
      rights: "CC BY",
      accessibility_summary: null,
    });
    expect(e.settings.language).toBe("sv");
    await fireEvent.input(screen.getByLabelText("Language"), { target: { value: "" } });
    await flush();
    expect(saved().settings.language).toBeNull();
    expect(screen.getByText(/Optional for ebooks/)).toBeTruthy();

    await openSection(/^Design/);
    expect(screen.queryByLabelText(/Body size/)).toBeNull();
    await fireEvent.click(screen.getByLabelText("Embed fonts in the EPUB"));
    await flush();
    expect(saved().settings.ebook?.embed_fonts).toBe(true);
  });

  it("takes print page numbers from a print edition and asks for a Kobo copy", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    editions = [
      edition({ name: "Ebook", kind: "epub", trim_size: null, paper: null }),
      edition({ id: "ed-2", name: "KDP Paperback" }),
    ];
    renderWorkspace();
    await screen.findByRole("tab", { name: /Ebook/ });
    const saved = () => lastOf(called("update_edition"))![1].edition as Edition;
    await fireEvent.change(screen.getByLabelText("Print page numbers from"), {
      target: { value: "ed-2" },
    });
    await vi.advanceTimersByTimeAsync(600);
    expect(saved().settings.ebook?.page_numbers_from).toBe("ed-2");
    await fireEvent.change(screen.getByLabelText("Print page numbers from"), {
      target: { value: "" },
    });
    await vi.advanceTimersByTimeAsync(600);
    expect(saved().settings.ebook?.page_numbers_from).toBeNull();
    await fireEvent.click(screen.getByLabelText("Also save a Kobo sideload copy (.kepub.epub)"));
    await vi.advanceTimersByTimeAsync(600);
    expect(saved().settings.ebook?.kobo_copy).toBe(true);
  });

  it("says where the Kobo copy went", async () => {
    vi.mocked(save).mockResolvedValue("/books/ledger.epub");
    overrides.export_epub = ({ path }) => ({
      path,
      documentCount: 3,
      warnings: [],
      epubcheck: null,
      epubcheckHint: null,
      koboPath: "/books/ledger.kepub.epub",
    });
    await mountEbook();
    expect(screen.getByText(/Add a print edition to put its page numbers/)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: /Export EPUB/ }));
    expect((await screen.findByTestId("kobo-copy")).textContent).toContain(
      "/books/ledger.kepub.epub"
    );
  });

  it("saves pending edits before closing the book", async () => {
    const { onClose } = await mount();
    await fireEvent.input(screen.getByLabelText("Subtitle"), { target: { value: "S" } });
    await fireEvent.click(screen.getByRole("button", { name: "Close book" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(called("update_edition")).toHaveLength(1));
  });
});

describe("Workspace: export all and settings", { timeout: 20000 }, () => {
  const allReport = (folder: string) => ({
    folder,
    editions: [
      {
        editionId: "e1",
        name: "KDP Paperback",
        kind: "paperback",
        files: [`${folder}/Ledger - KDP Paperback.pdf`],
        error: null,
        warnings: 0,
        epubcheckPassed: null,
      },
    ],
    epubcheckHint: null,
  });

  it("exports every edition into a chosen folder and shows the report", async () => {
    await mount();
    vi.mocked(open).mockResolvedValueOnce(null);
    await fireEvent.click(screen.getByRole("button", { name: "Export all…" }));
    expect(called("export_all_editions")).toHaveLength(0);

    overrides.export_all_editions = (a) => allReport(a.folder as string);
    vi.mocked(open).mockResolvedValueOnce("/out");
    await fireEvent.click(screen.getByRole("button", { name: "Export all…" }));
    await screen.findByTestId("export-all");
    expect(lastOf(vi.mocked(open).mock.calls)![0]).toMatchObject({
      directory: true,
      defaultPath: "/books",
    });
    expect(called("export_all_editions")[0][1]).toEqual({ folder: "/out" });
    expect(screen.getByText("The edition was exported.")).toBeTruthy();
    vi.mocked(revealItemInDir).mockResolvedValueOnce();
    await fireEvent.click(screen.getByRole("button", { name: "Show the files" }));
    expect(vi.mocked(revealItemInDir)).toHaveBeenCalledWith("/out/Ledger - KDP Paperback.pdf");
    await fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(screen.queryByTestId("export-all")).toBeNull());
  });

  it("saves the narrator's manuscript", async () => {
    const { app } = await mount();
    app.requestWorkspace({ kind: "narration" });
    await screen.findByRole("button", { name: "Choose a folder and save…" });
    vi.mocked(open).mockResolvedValueOnce(null);
    await fireEvent.click(screen.getByRole("button", { name: "Choose a folder and save…" }));
    expect(called("export_narration")).toHaveLength(0);

    overrides.export_narration = ({ folder, docx }) => ({
      folder: `${folder}/The Bakery - narration`,
      files: ["00 - Opening Credits.txt", "01 - Chapter One.txt"],
      docxPath: docx ? `${folder}/script.docx` : null,
      wordCount: 1234,
    });
    await fireEvent.input(screen.getByLabelText("Narrator"), { target: { value: " Ada Thorne " } });
    await fireEvent.click(screen.getByLabelText("Also save one Word file"));
    vi.mocked(open).mockResolvedValueOnce("/out");
    await fireEvent.click(screen.getByRole("button", { name: "Choose a folder and save…" }));
    await screen.findByText(/2 text files \(1,234 words\) in \/out\/The Bakery - narration/);
    expect(called("export_narration")[0][1]).toEqual({
      editionId: "ed-1",
      folder: "/out",
      narrator: "Ada Thorne",
      docx: false,
    });
    vi.mocked(revealItemInDir).mockResolvedValueOnce();
    await fireEvent.click(screen.getByRole("button", { name: "Show the files" }));
    expect(vi.mocked(revealItemInDir)).toHaveBeenCalledWith("/out/The Bakery - narration");

    overrides.export_narration = () => Promise.reject("Disk full");
    vi.mocked(open).mockResolvedValueOnce("/out");
    await fireEvent.click(screen.getByRole("button", { name: "Save again…" }));
    expect(
      await screen.findByText("Couldn't save the narrator's manuscript: Disk full")
    ).toBeTruthy();
    await fireEvent.click(screen.getByLabelText("Also save one Word file"));
    overrides.export_narration = ({ folder, docx }) => ({
      folder,
      files: [],
      docxPath: docx ? `${folder}/script.docx` : null,
      wordCount: 0,
    });
    vi.mocked(open).mockResolvedValueOnce("/out");
    await fireEvent.click(screen.getByRole("button", { name: "Save again…" }));
    await screen.findByText(/and a Word script/);
    await fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(screen.queryByText("Narrator's manuscript")).toBeNull());
  });

  it("explains a failed export all", async () => {
    await mount();
    overrides.export_all_editions = () => Promise.reject("Disk full");
    vi.mocked(open).mockResolvedValueOnce("/out");
    await fireEvent.click(screen.getByRole("button", { name: "Export all…" }));
    expect(await screen.findByText("Couldn't export the editions: Disk full")).toBeTruthy();
  });

  it("saves pending edits, then opens Settings or closes the book from the menu", async () => {
    const { app } = renderWorkspace();
    await screen.findByRole("tab", { name: /KDP Paperback/ });
    await fireEvent.input(screen.getByLabelText("Subtitle"), { target: { value: "S" } });
    app.requestWorkspace({ kind: "settings" });
    await waitFor(() => expect(app.screen).toBe("settings"));
    expect(called("update_edition")).toHaveLength(1);
  });

  it("closes the book when the menu asks", async () => {
    const { app } = renderWorkspace();
    await screen.findByRole("tab", { name: /KDP Paperback/ });
    app.requestWorkspace({ kind: "close" });
    await waitFor(() => expect(app.closeBook).toHaveBeenCalledTimes(1));
  });

  it("ignores a narration request with no edition", async () => {
    editions = [];
    const { app } = renderWorkspace();
    await screen.findByText("Choose your first edition");
    app.requestWorkspace({ kind: "narration" });
    await waitFor(() => expect(app.workspaceRequest).toBeNull());
    expect(screen.queryByText("Narrator's manuscript")).toBeNull();
  });

  it("runs Export all and Update manuscript when the menu or a drop asks", async () => {
    const { app } = renderWorkspace();
    await screen.findByRole("tab", { name: /KDP Paperback/ });
    overrides.export_all_editions = (a) => allReport(a.folder as string);
    vi.mocked(open).mockResolvedValueOnce("/out");
    app.requestWorkspace({ kind: "exportAll" });
    await screen.findByTestId("export-all");
    expect(app.workspaceRequest).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Done" }));

    overrides.preview_manuscript_update = () => Promise.reject("not read");
    app.requestWorkspace({ kind: "update", path: "/m/new.docx" });
    await screen.findByText("not read");
    expect(lastOf(called("preview_manuscript_update"))![1].sourcePath).toBe("/m/new.docx");
  });
});

describe("Workspace: cover builder", { timeout: 20000 }, () => {
  it("uses the manuscript's cover picture until another is chosen", async () => {
    const cover_picture = { name: "cover.png", width_px: 1024, height_px: 1536 };
    renderWorkspace({ cover_picture });
    await screen.findByRole("tab", { name: /KDP Paperback/ });
    await openSection(/^Cover/);
    expect((await screen.findByTestId("cover-manuscript-front")).textContent).toMatch(
      /cover\.png, 1024 × 1536/
    );
    cleanup();
    editions = [edition({ name: "Ebook", kind: "epub", trim_size: null, paper: null })];
    renderWorkspace({ cover_picture });
    await screen.findByRole("tab", { name: /Ebook/ });
    expect((await screen.findByTestId("ebook-manuscript-cover")).textContent).toMatch(
      /from the manuscript \(cover\.png/
    );
  });

  it("edits the cover art, back text, colours and spine", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await mount();
    const saved = () => lastOf(called("update_edition"))![1].edition as Edition;
    const flush = async () => {
      await vi.advanceTimersByTimeAsync(600);
    };
    await openSection(/^Cover/);
    expect(await screen.findByTestId("cover-preview")).toBeTruthy();
    expect(called("preview_cover")[0][1]).toEqual({ editionId: "ed-1", widthPx: 1600 });
    expect(screen.getByText("Choose the front cover art.")).toBeTruthy();
    expect(screen.getByText("Fix the cover error first.")).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: "Export cover" }) as HTMLButtonElement).disabled
    ).toBe(true);
    expect(screen.getByText(/^Full cover/)).toBeTruthy();

    vi.mocked(open).mockResolvedValueOnce("/art/front.png");
    await fireEvent.click(screen.getByRole("button", { name: "Choose front art…" }));
    await screen.findByText("front.png");
    await flush();
    expect(saved().settings.cover?.front_image_path).toBe("/art/front.png");
    vi.mocked(open).mockResolvedValueOnce("/art/me.jpg");
    await fireEvent.click(screen.getByRole("button", { name: "Choose photo…" }));
    await screen.findByText("me.jpg");
    await fireEvent.click(screen.getByRole("button", { name: "Remove author photo" }));
    await flush();
    expect(saved().settings.cover?.author_photo_path).toBeNull();
    expect(saved().settings.cover?.front_image_path).toBe("/art/front.png");

    vi.mocked(open).mockRejectedValueOnce("no dialog");
    await fireEvent.click(screen.getByRole("button", { name: "Choose logo…" }));
    await screen.findByText(/Couldn't choose the spine logo: no dialog/);
    vi.mocked(open).mockResolvedValueOnce(null);
    await fireEvent.click(screen.getByRole("button", { name: "Choose back art…" }));

    await fireEvent.input(screen.getByLabelText("Back cover text"), {
      target: { value: "A tagline.\n\nThe rest." },
    });
    await fireEvent.input(screen.getByLabelText("Background colour"), {
      target: { value: "#12" },
    });
    expect(screen.getByText("Use a colour like #22262e.")).toBeTruthy();
    await fireEvent.input(screen.getByLabelText("Text colour"), { target: { value: "red" } });
    expect(screen.getByText("Use a colour like #f5f1ea.")).toBeTruthy();
    await flush();
    expect(saved().settings.cover).toMatchObject({
      blurb: "A tagline.\n\nThe rest.",
      background: "#22262e",
      text_colour: "#f5f1ea",
    });
    await fireEvent.input(screen.getByLabelText("Background colour"), {
      target: { value: " #123456 " },
    });
    await fireEvent.input(screen.getByLabelText("Text colour"), { target: { value: "#fff" } });
    await fireEvent.input(screen.getByLabelText("Spine title"), { target: { value: "Ledger" } });
    await fireEvent.input(screen.getByLabelText("Spine author"), { target: { value: " " } });
    await flush();
    expect(saved().settings.cover).toMatchObject({
      background: "#123456",
      text_colour: "#fff",
      spine_title: "Ledger",
      spine_author: null,
    });
    await fireEvent.click(screen.getByLabelText("Put the title and author on the spine"));
    await flush();
    expect(saved().settings.cover?.spine_text).toBe(false);
    expect(screen.queryByLabelText("Spine title")).toBeNull();
    expect(called("preview_cover").length).toBeGreaterThan(1);
  });

  it("exports the cover and reveals it", async () => {
    overrides.preview_cover = () => ({
      dataUrl: "data:image/png;base64,AAAA",
      widthPx: 1600,
      heightPx: 1000,
      spec: coverSpec(),
      preflight: [],
    });
    vi.mocked(save).mockReset();
    vi.mocked(save)
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce("/books/wrap.pdf")
      .mockResolvedValueOnce("/books/again.pdf");
    await mount();
    await openSection(/^Cover/);
    await screen.findByTestId("cover-preview");
    const button = screen.getByRole("button", { name: "Export cover" }) as HTMLButtonElement;
    await waitFor(() => expect(button.disabled).toBe(false));
    await fireEvent.click(button);
    expect(called("export_cover")).toHaveLength(0);
    expect(vi.mocked(save).mock.calls[0][0]).toMatchObject({
      defaultPath: "The Lantern Ledger - KDP Paperback - Cover.pdf",
    });
    await fireEvent.click(button);
    await screen.findByText("/books/wrap.pdf");
    expect(called("export_cover")[0][1]).toEqual({ editionId: "ed-1", path: "/books/wrap.pdf" });
    vi.mocked(revealItemInDir).mockResolvedValueOnce(undefined);
    await fireEvent.click(screen.getByRole("button", { name: "Show file" }));
    expect(vi.mocked(revealItemInDir)).toHaveBeenLastCalledWith("/books/wrap.pdf");

    overrides.export_cover = () => {
      throw "the front art is gone";
    };
    await fireEvent.click(button);
    await screen.findByText(/Couldn't export the cover: the front art is gone/);
  });

  it("shows a cover preview error", async () => {
    overrides.preview_cover = () => {
      throw "no layout";
    };
    await mount();
    await openSection(/^Cover/);
    await screen.findByText("The cover preview couldn't load");
    expect(screen.getByText("Fix the preview error first.")).toBeTruthy();
    expect(screen.queryByTestId("preflight")).toBeNull();
  });
});

describe("Workspace: page review", { timeout: 20000 }, () => {
  const reviewIssues = () => [
    issue({
      severity: "error",
      code: "margin",
      message: "The top margin is too small.",
    }),
    issue({
      code: "break-at-page-edge",
      message: "A scene break falls between pages 1 and 2.",
      page: 2,
      at: 0.1,
      fix: { kind: "ornament", sceneId: "scene-7" },
    }),
    issue({ code: "short-last-page", message: "“One” ends with one line.", page: 3, at: 0.2 }),
  ];

  beforeEach(() => {
    overrides.preview_print_edition = ({ pages }) =>
      printPreview({
        preflight: reviewIssues(),
        pages: (pages as number[]).filter((n) => n <= 3).map(page),
      });
  });

  it("marks problems on their pages, steps through them and filters them", async () => {
    await mount();
    const review = await screen.findByTestId("page-review");
    expect(within(review).getByText(/2 pages with problems/)).toBeTruthy();
    expect(screen.getAllByRole("button", { name: /^Warning on page/ })).toHaveLength(2);

    await fireEvent.click(within(review).getByRole("button", { name: /Next problem/ }));
    expect(screen.getByTestId("page-issue").textContent).toContain("between pages 1 and 2");
    await fireEvent.click(within(review).getByRole("button", { name: /Next problem/ }));
    expect(screen.getByTestId("page-issue").textContent).toContain("ends with one line");
    await fireEvent.click(within(review).getByRole("button", { name: /Previous problem/ }));
    expect(screen.getByTestId("page-issue").textContent).toContain("between pages 1 and 2");
    await fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByTestId("page-issue")).toBeNull();

    await fireEvent.click(screen.getByRole("button", { name: /^Warning on page 3/ }));
    expect(screen.getByTestId("page-issue").textContent).toContain("ends with one line");
    // A short last page has no one-click fix.
    expect(screen.queryByRole("button", { name: /Use an ornament/ })).toBeNull();

    await fireEvent.click(within(review).getByRole("button", { name: "Errors" }));
    expect(screen.queryAllByRole("button", { name: /^Warning on page/ })).toHaveLength(0);
    expect(within(review).getByText(/0 pages with problems/)).toBeTruthy();
    expect(
      (within(review).getByRole("button", { name: /Next problem/ }) as HTMLButtonElement).disabled
    ).toBe(true);
    await fireEvent.click(within(review).getByRole("button", { name: "Off" }));
    // Choosing a page in the preflight list shows the markers again.
    await fireEvent.click(screen.getByRole("button", { name: "page 2" }));
    expect(screen.getAllByRole("button", { name: /^Warning on page/ })).toHaveLength(2);
    expect(screen.getByTestId("page-issue").textContent).toContain("between pages 1 and 2");
  });

  it("turns on the ornament for a scene break, and undoes it", async () => {
    overrides.get_print_flags = () => [
      {
        target: "scene",
        target_id: "scene-7",
        overrides: { start_on_recto: null, drop_cap: true, ornament: null },
      },
    ];
    await mount();
    await screen.findByTestId("page-review");
    await fireEvent.click(screen.getByRole("button", { name: "page 2" }));
    const before = called("preview_print_edition").length;
    await fireEvent.click(screen.getByRole("button", { name: "Use an ornament for this break" }));
    await screen.findByText("That scene break now uses the ornament.");
    expect(lastOf(called("set_print_flags"))![1]).toEqual({
      flags: {
        target: "scene",
        target_id: "scene-7",
        overrides: { start_on_recto: null, drop_cap: true, ornament: true },
      },
    });
    await waitFor(() => expect(called("preview_print_edition").length).toBeGreaterThan(before));

    await fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() =>
      expect(lastOf(called("set_print_flags"))![1]).toEqual({
        flags: {
          target: "scene",
          target_id: "scene-7",
          overrides: { start_on_recto: null, drop_cap: true, ornament: null },
        },
      })
    );
    expect(screen.queryByText("That scene break now uses the ornament.")).toBeNull();
  });

  it("clears a scene's flags on undo when it had none, and reports failures", async () => {
    await mount();
    await screen.findByTestId("page-review");
    await fireEvent.click(screen.getByRole("button", { name: /^Warning on page 2/ }));
    await fireEvent.click(screen.getByRole("button", { name: "Use an ornament for this break" }));
    await screen.findByText("That scene break now uses the ornament.");
    overrides.set_print_flags = () => {
      throw "locked";
    };
    await fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await screen.findByText(/Couldn't undo the change: locked/);
    expect(lastOf(called("set_print_flags"))![1]).toEqual({
      flags: {
        target: "scene",
        target_id: "scene-7",
        overrides: { start_on_recto: null, drop_cap: null, ornament: null },
      },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Use an ornament for this break" }));
    await screen.findByText(/Couldn't change the scene break: locked/);
    await fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
  });
});
