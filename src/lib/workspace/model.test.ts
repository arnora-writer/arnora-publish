import { afterEach, describe, expect, it, vi } from "vitest";
import {
  BUNDLED_FONTS,
  applyFix,
  coverSettings,
  fixLabel,
  isCoverColour,
  pageMarkers,
  problemPages,
  stepProblem,
  CUSTOM_TRIM,
  alsoByToText,
  newSeries,
  seriesBooksToText,
  textToSeriesBooks,
  coverSummary,
  debounce,
  ebookIssues,
  errorCount,
  issueSummary,
  sortIssues,
  defaultCustomMargins,
  deviceWidth,
  editionPreset,
  effectiveSettings,
  formatInches,
  htmlToParagraphs,
  inEdition,
  EDITION_KINDS,
  STORES,
  isPrint,
  storeInfo,
  kindInfo,
  matterIn,
  matterInfo,
  matterLabel,
  missingFonts,
  missingStandard,
  missingPages,
  moveId,
  optionalText,
  standardOrder,
  paragraphsToHtml,
  parseInches,
  parseTrim,
  presetLabel,
  spreads,
  textToAlsoBy,
  toggleEdition,
  trimChoice,
  uniqueEditionName,
  withOverride,
  withoutOverride,
} from "./model";
import {
  coverSpec,
  edition,
  issue,
  matterItem,
  preset,
  presetSettings,
} from "../../test/publishFixtures";

describe("editions", () => {
  it("describes each kind and knows print from ebook", () => {
    expect(kindInfo("ingram").label).toBe("IngramSpark");
    expect(kindInfo("d2d_paperback").defaultName).toBe("D2D Print");
    expect(kindInfo("lulu_hardcover").label).toBe("Lulu hardcover");
    expect(storeInfo("apple").label).toBe("Apple Books");
    expect(storeInfo(undefined).value).toBe("generic");
    expect(STORES.map((s) => s.value)).toEqual(["generic", "kindle", "apple", "kobo", "google"]);
    expect(kindInfo("nope" as never).kind).toBe("paperback");
    expect(isPrint("hardcover")).toBe(true);
    expect(isPrint("epub")).toBe(false);
  });

  it("names new editions without clashing", () => {
    expect(uniqueEditionName("epub", [])).toBe("Ebook");
    const taken = [edition({ name: "KDP Paperback" }), edition({ name: "kdp paperback 2" })];
    expect(uniqueEditionName("paperback", taken)).toBe("KDP Paperback 3");
  });
});

describe("trim sizes", () => {
  it("parses trims the way the backend does", () => {
    expect(parseTrim("6x9")).toEqual([6, 9]);
    expect(parseTrim("5.5 × 8.5")).toEqual([5.5, 8.5]);
    expect(parseTrim("5X8")).toEqual([5, 8]);
    for (const bad of [
      null,
      undefined,
      "",
      "6",
      "6x",
      "x9",
      "0x9",
      "-1x9",
      "axb",
      "6x9x2",
      "Infinityx9",
    ])
      expect(parseTrim(bad)).toBeNull();
  });

  it("matches a stored trim to an option, else custom", () => {
    expect(trimChoice("paperback", "6 x 9")).toBe("6x9");
    expect(trimChoice("hardcover", "5x8")).toBe(CUSTOM_TRIM);
    expect(trimChoice("paperback", null)).toBe(CUSTOM_TRIM);
    expect(trimChoice("epub", "6x9")).toBe(CUSTOM_TRIM);
    // Every print platform offers 6 x 9, and its own extra sizes.
    for (const kind of EDITION_KINDS.map((k) => k.kind).filter(isPrint)) {
      expect(trimChoice(kind, "6x9")).toBe("6x9");
    }
    expect(trimChoice("lulu_paperback", "5.83x8.27")).toBe("5.83x8.27");
    expect(trimChoice("d2d_paperback", "6.14x9.21")).toBe(CUSTOM_TRIM);
  });
});

describe("margins", () => {
  it("starts custom margins from the last automatic ones", () => {
    const auto = { top: 0.5, bottom: 0.5, inside: 0.625, outside: 0.5 };
    const copy = defaultCustomMargins(auto);
    expect(copy).toEqual(auto);
    expect(copy).not.toBe(auto);
    expect(defaultCustomMargins(null).inside).toBe(0.75);
  });

  it("reads and shows inches", () => {
    expect(parseInches(" 0.75 ")).toBe(0.75);
    for (const bad of ["", " ", "abc", "-1", "4"]) expect(parseInches(bad)).toBeNull();
    expect(formatInches(0.6251)).toBe("0.625″");
  });
});

describe("presets", () => {
  const sp = preset({ id: "sp", name: "Stargazer", imprint: "Northlight Books" });
  const custom = preset({ id: "mine", name: "Mine", imprint: null, builtin: false });

  it("labels presets with their imprint", () => {
    expect(presetLabel(sp)).toBe("Stargazer (Northlight Books)");
    expect(presetLabel(custom)).toBe("Mine");
    expect(presetLabel(preset({ name: "Moonfish", imprint: "Moonfish" }))).toBe("Moonfish");
  });

  it("finds fonts that aren't bundled", () => {
    expect(missingFonts(presetSettings())).toEqual([]);
    expect(
      missingFonts(presetSettings({ body_font: "Crimson Pro", heading_font: "Crimson Pro" }))
    ).toEqual(["Crimson Pro"]);
    expect(BUNDLED_FONTS).toEqual(
      expect.arrayContaining(["EB Garamond", "Spectral", "Libre Baskerville", "Literata"])
    );
  });

  it("picks the edition's preset, else a built-in", () => {
    expect(editionPreset(edition({ preset_id: "mine" }), [sp, custom])).toBe(custom);
    expect(editionPreset(edition({ preset_id: null }), [custom, sp])).toBe(sp);
    expect(editionPreset(edition({ preset_id: "gone" }), [custom])).toBe(custom);
    expect(editionPreset(edition(), [])).toBeUndefined();
  });

  it("applies overrides on top of the preset", () => {
    const base = presetSettings();
    const merged = effectiveSettings(base, {
      drop_cap: true,
      body_size_pt: 12,
      nonsense: 1,
      justify: null,
    } as never);
    expect(merged.drop_cap).toBe(true);
    expect(merged.body_size_pt).toBe(12);
    expect(merged.justify).toBe(base.justify);
    expect("nonsense" in merged).toBe(false);
  });

  it("drops an override that matches the preset", () => {
    const base = presetSettings({ drop_cap: false });
    const on = withOverride({}, base, "drop_cap", true);
    expect(on).toEqual({ drop_cap: true });
    expect(withOverride(on, base, "drop_cap", false)).toEqual({});
    expect(withoutOverride({ drop_cap: true, justify: false }, "drop_cap")).toEqual({
      justify: false,
    });
  });
});

describe("matter", () => {
  it("labels items by heading or kind", () => {
    expect(matterLabel(matterItem({ kind: "dedication" }))).toBe("Dedication");
    expect(matterLabel(matterItem({ kind: "custom", title: "  Map  " }))).toBe("Map");
    expect(matterInfo("bogus" as never).kind).toBe("custom");
    expect(matterInfo("title").generated).toBe(true);
  });

  it("lists one placement in order", () => {
    const items = [
      matterItem({ id: "b", placement: "front", position: 1 }),
      matterItem({ id: "c", placement: "back", position: 0 }),
      matterItem({ id: "a", placement: "front", position: 0 }),
    ];
    expect(matterIn(items, "front").map((m) => m.id)).toEqual(["a", "b"]);
  });

  it("finds the missing standard pages and sorts pages into reading order", () => {
    const items = [
      matterItem({ id: "ded", kind: "dedication", position: 0 }),
      matterItem({ id: "map", kind: "custom", position: 1 }),
      matterItem({ id: "title", kind: "title", position: 2 }),
      matterItem({ id: "half", kind: "half-title", position: 3 }),
      matterItem({ id: "about", kind: "about-author", placement: "back", position: 0 }),
      matterItem({ id: "ack", kind: "acknowledgments", placement: "back", position: 1 }),
    ];
    expect(missingStandard(items).map((m) => m.kind)).toEqual([
      "also-by",
      "copyright",
      "contents",
      "newsletter",
    ]);
    // The custom page stays after the dedication it followed.
    expect(standardOrder(items, "front")).toEqual(["half", "title", "ded", "map"]);
    expect(standardOrder(items, "back")).toEqual(["ack", "about"]);
    const lead = [matterItem({ id: "x", kind: "custom", position: 0 })];
    expect(standardOrder(lead, "front")).toEqual(["x"]);
  });

  it("moves an id within a list", () => {
    expect(moveId(["a", "b", "c"], "a", 2)).toEqual(["b", "c", "a"]);
    expect(moveId(["a", "b", "c"], "c", -5)).toEqual(["c", "a", "b"]);
    expect(moveId(["a"], "z", 0)).toEqual(["a"]);
  });

  it("toggles an item per edition", () => {
    const all = ["e1", "e2"];
    const everywhere = matterItem({ all_editions: true });
    expect(inEdition(everywhere, "e2")).toBe(true);
    const off = toggleEdition(everywhere, "e2", all);
    expect(off).toEqual({ all_editions: false, edition_ids: ["e1"] });
    const back = toggleEdition(matterItem({ ...off }), "e2", all);
    expect(back).toEqual({ all_editions: true, edition_ids: [] });
    expect(inEdition(matterItem({ ...off }), "e2")).toBe(false);
    expect(toggleEdition(matterItem({ all_editions: false }), "x", [])).toEqual({
      all_editions: false,
      edition_ids: [],
    });
  });
});

describe("preview helpers", () => {
  it("pairs pages into facing spreads", () => {
    expect(spreads(0)).toEqual([]);
    expect(spreads(1)).toEqual([[null, 1]]);
    expect(spreads(4)).toEqual([
      [null, 1],
      [2, 3],
      [4, null],
    ]);
  });

  it("lists missing pages", () => {
    expect(missingPages([3, 1, 1, 0, 2], new Map([[2, true]]))).toEqual([1, 3]);
  });

  it("knows device widths", () => {
    expect(deviceWidth("phone")).toBe(375);
    expect(deviceWidth("unknown")).toBe(600);
  });

  it("stores empty text as null", () => {
    expect(optionalText("  ")).toBeNull();
    expect(optionalText(" A ")).toBe(" A ");
  });
});

describe("profile text", () => {
  it("round-trips bios between HTML and paragraphs", () => {
    expect(htmlToParagraphs(null)).toBe("");
    const text = htmlToParagraphs(
      "<p>Mara &amp; the <em>sea</em></p><p>Line one<br>two &lt;3 &quot;q&quot; &#39;s&#39;&nbsp;</p><p> </p>"
    );
    expect(text).toBe("Mara & the sea\n\nLine one\ntwo <3 \"q\" 's'");
    expect(paragraphsToHtml(text)).toBe(
      "<p>Mara &amp; the sea</p><p>Line one<br>two &lt;3 &quot;q&quot; 's'</p>"
    );
    expect(paragraphsToHtml(" \n\n ")).toBeNull();
  });

  it("round-trips Also by lines and keeps links", () => {
    const entries = [
      { title: "A Lamp Left Burning", series: "Orchard", url: "https://example.com/a" },
      { title: "Solo", series: null, url: null },
    ];
    const text = alsoByToText(entries);
    expect(text).toBe("A Lamp Left Burning | Orchard\nSolo");
    expect(textToAlsoBy(`${text}\n\n | orphan\nTitle | a | b`, entries)).toEqual([
      ...entries,
      { title: "Title", series: "a | b", url: null },
    ]);
  });
});

describe("debounce", () => {
  afterEach(() => vi.useRealTimers());

  it("runs once with the last arguments, and can flush or cancel", () => {
    vi.useFakeTimers();
    const fn = vi.fn();
    const call = debounce(fn, 100);
    call(1);
    call(2);
    vi.advanceTimersByTime(99);
    expect(fn).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(fn).toHaveBeenCalledExactlyOnceWith(2);

    call(3);
    call.flush();
    expect(fn).toHaveBeenLastCalledWith(3);
    call.flush();
    expect(fn).toHaveBeenCalledTimes(2);

    call(4);
    call.cancel();
    vi.advanceTimersByTime(200);
    expect(fn).toHaveBeenCalledTimes(2);
    call.cancel();
  });
});

describe("preflight", () => {
  const err = (page: number | null) => issue({ severity: "error", code: "e", page });
  const warn = (page: number | null) => issue({ severity: "warning", code: "w", page });

  it("sorts errors first, then by page", () => {
    const sorted = sortIssues([warn(5), err(9), warn(null), err(2)]);
    expect(sorted.map((i) => [i.severity, i.page])).toEqual([
      ["error", 2],
      ["error", 9],
      ["warning", null],
      ["warning", 5],
    ]);
    expect(errorCount(sorted)).toBe(2);
  });

  it("summarizes counts in words", () => {
    expect(issueSummary([])).toBe("");
    expect(issueSummary([err(1)])).toBe("1 error");
    expect(issueSummary([warn(1), warn(2)])).toBe("2 warnings");
    expect(issueSummary([err(1), err(2), warn(3)])).toBe("2 errors and 1 warning");
  });

  it("adds EPUBCheck errors to an ebook's issues after export", () => {
    const live = [warn(null)];
    expect(ebookIssues(live, null)).toBe(live);
    const report = {
      path: "/x.epub",
      documentCount: 1,
      warnings: ["No cover."],
      epubcheck: { version: "5.4.0", fatal: 1, errors: 1, warnings: 0, messages: [] },
      epubcheckHint: null,
    };
    const issues = ebookIssues(live, report);
    expect(issues[0]).toMatchObject({ severity: "error", code: "epubcheck" });
    expect(issues[0].message).toContain("found 2 errors");
    expect(issues[1]).toMatchObject({ severity: "warning", message: "No cover." });
    const one = ebookIssues(live, {
      ...report,
      epubcheck: { ...report.epubcheck, fatal: 0 },
    });
    expect(one[0].message).toContain("found 1 error.");
    expect(ebookIssues(live, { ...report, epubcheck: null })).toHaveLength(1);
  });

  it("sums up the cover", () => {
    expect(coverSummary(coverSpec())).toBe("Full cover 12.926 × 9.25 in, spine 0.676 in");
    expect(coverSummary(coverSpec({ spineExact: false, spineWidthIn: 0.1 }))).toBe(
      "Full cover 12.926 × 9.25 in, spine 0.1 in (estimate)"
    );
  });
});

describe("page review", () => {
  const w = (page: number | null, extra = {}) => ({
    severity: "warning" as const,
    code: "x",
    message: `w${page}`,
    page,
    ...extra,
  });
  const e = (page: number) => ({
    severity: "error" as const,
    code: "y",
    message: `e${page}`,
    page,
  });

  it("groups issues by page for each filter", () => {
    const issues = [w(4), e(2), w(2), w(null)];
    const all = pageMarkers(issues, "all");
    expect(problemPages(all)).toEqual([2, 4]);
    expect(all.get(2)!.map((i) => i.message)).toEqual(["e2", "w2"]);
    expect(problemPages(pageMarkers(issues, "errors"))).toEqual([2]);
    expect(pageMarkers(issues, "off").size).toBe(0);
  });

  it("steps through problem pages and wraps round", () => {
    expect(stepProblem([], 3, 1)).toBeNull();
    expect(stepProblem([2, 5, 9], null, 1)).toBe(2);
    expect(stepProblem([2, 5, 9], null, -1)).toBe(9);
    expect(stepProblem([2, 5, 9], 5, 1)).toBe(9);
    expect(stepProblem([2, 5, 9], 9, 1)).toBe(2);
    expect(stepProblem([2, 5, 9], 5, -1)).toBe(2);
    expect(stepProblem([2, 5, 9], 2, -1)).toBe(9);
  });

  it("applies the ornament fix over the scene's own flags", () => {
    const fix = { kind: "ornament" as const, sceneId: "s-1" };
    expect(fixLabel(fix)).toBe("Use an ornament for this break");
    expect(applyFix(fix, [])).toEqual({
      target: "scene",
      target_id: "s-1",
      overrides: { start_on_recto: null, drop_cap: null, ornament: true },
    });
    const flags = [
      {
        target: "chapter" as const,
        target_id: "s-1",
        overrides: { start_on_recto: true, drop_cap: null, ornament: null },
      },
      {
        target: "scene" as const,
        target_id: "s-1",
        overrides: { start_on_recto: null, drop_cap: false, ornament: false },
      },
    ];
    expect(applyFix(fix, flags).overrides).toEqual({
      start_on_recto: null,
      drop_cap: false,
      ornament: true,
    });
  });
});

describe("cover settings", () => {
  it("fills defaults and checks colours", () => {
    expect(isCoverColour("#abc")).toBe(true);
    expect(isCoverColour(" #A1B2C3 ")).toBe(true);
    expect(isCoverColour("abc")).toBe(false);
    expect(isCoverColour("#abcd")).toBe(false);
    const cover = coverSettings({ settings: { cover: { blurb: "Hi" } } } as never);
    expect(cover.blurb).toBe("Hi");
    expect(cover.background).toBe("#22262e");
    expect(coverSettings({ settings: {} } as never).spine_text).toBe(true);
  });
});

describe("preset switches added later", () => {
  it("treat a missing switch as off", () => {
    const older = { body_font: "EB Garamond" } as never;
    expect(effectiveSettings(older, { verse: true }).verse).toBe(true);
    expect(effectiveSettings(older, {}).large_print).toBe(false);
    expect(effectiveSettings(older, {}).notes).toBe("footnotes");
    expect(withOverride({}, older, "compact_margins", false)).toEqual({});
    expect(withOverride({}, older, "run_on_chapters", true)).toEqual({ run_on_chapters: true });
  });
});

describe("series books as text", () => {
  it("round-trips titles, numbers and links, keeping book ids", () => {
    const books = [
      { book_id: "b-1", title: "Harbour Lamps", number: "1", url: null },
      { book_id: null, title: "Second Light", number: "2", url: "https://store.example/2" },
      { book_id: null, title: "Gull Road", number: null, url: null },
    ];
    const text = seriesBooksToText(books);
    expect(text).toBe("Harbour Lamps | 1\nSecond Light | 2 | https://store.example/2\nGull Road");
    expect(textToSeriesBooks(`${text.replace("Harbour", "harbour")}\n | 4`, books)).toEqual([
      { book_id: "b-1", title: "harbour Lamps", number: "1", url: null },
      books[1],
      books[2],
    ]);
    expect(textToSeriesBooks("Gull Road")[0].book_id).toBeNull();
  });

  it("makes a new series with a fresh id", () => {
    const a = newSeries("The Lantern Ledger", "pn-1");
    expect(a).toMatchObject({ name: "The Lantern Ledger", pen_name_profile_id: "pn-1", books: [] });
    expect(newSeries("x", null).id).not.toBe(a.id);
  });
});
