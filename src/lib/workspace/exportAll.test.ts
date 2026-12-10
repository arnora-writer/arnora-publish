import { describe, it, expect } from "vitest";
import { editionOutcome, editionTone, exportAllSummary } from "./exportAll";
import type { EditionExport } from "./types";

const ed = (over: Partial<EditionExport> = {}): EditionExport => ({
  editionId: "e",
  name: "Paperback",
  kind: "paperback",
  files: ["/out/a.pdf", "/out/a - Cover spec.pdf", "/out/a - Cover spec.md"],
  error: null,
  warnings: 0,
  epubcheckPassed: null,
  ...over,
});

const report = (editions: EditionExport[]) => ({ folder: "/out", editions, epubcheckHint: null });

describe("export all wording", () => {
  it("sums up the run", () => {
    expect(exportAllSummary(report([]))).toBe("This book has no editions yet.");
    expect(exportAllSummary(report([ed()]))).toBe("The edition was exported.");
    expect(exportAllSummary(report([ed(), ed()]))).toBe("All 2 editions exported.");
    const failed = ed({ files: [], error: "Preflight found 1 problem" });
    expect(exportAllSummary(report([failed]))).toBe("None of the 1 edition could be exported.");
    expect(exportAllSummary(report([ed(), failed, ed()]))).toBe("2 of 3 editions exported.");
  });

  it("describes each edition and picks a tone", () => {
    expect(editionOutcome(ed())).toBe("3 files");
    expect(editionTone(ed())).toBe("success");

    const blocked = ed({ files: [], error: "Needs an ISBN." });
    expect(editionOutcome(blocked)).toBe("Needs an ISBN.");
    expect(editionTone(blocked)).toBe("error");

    const partial = ed({ files: ["/out/a.pdf"], error: "The cover spec wasn't written." });
    expect(editionOutcome(partial)).toBe("1 file. The cover spec wasn't written.");
    expect(editionTone(partial)).toBe("warning");

    const epub = ed({ kind: "epub", files: ["/out/a.epub"], warnings: 1, epubcheckPassed: true });
    expect(editionOutcome(epub)).toBe("1 file, 1 warning, EPUBCheck passed");
    expect(editionTone(epub)).toBe("warning");
    const bad = ed({ kind: "epub", files: ["/out/a.epub"], warnings: 2, epubcheckPassed: false });
    expect(editionOutcome(bad)).toBe("1 file, 2 warnings, EPUBCheck found problems");
    expect(editionTone(ed({ epubcheckPassed: false }))).toBe("warning");
  });
});
