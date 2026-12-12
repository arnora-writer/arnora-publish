import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import {
  baseName,
  bookApi,
  dirName,
  droppedNotes,
  manuscriptKind,
  sectionRoleName,
  suggestBookPath,
  updateSummary,
} from "./book";
import { previewFixture, updateFixture } from "../../test/fixtures";

const mockedInvoke = vi.mocked(invoke);

describe("bookApi", () => {
  beforeEach(() => mockedInvoke.mockReset().mockResolvedValue(undefined));

  it("sends camelCase arguments to each command", async () => {
    const options = previewFixture().options;
    await bookApi.previewImport("/m.docx", options);
    expect(mockedInvoke).toHaveBeenLastCalledWith("preview_manuscript_import", {
      path: "/m.docx",
      options,
    });
    await bookApi.createFromManuscript("/m.docx", "/b.arnorabook", null);
    expect(mockedInvoke).toHaveBeenLastCalledWith("create_book_from_manuscript", {
      sourcePath: "/m.docx",
      bookPath: "/b.arnorabook",
      options: null,
    });
    await bookApi.open("/b.arnorabook");
    expect(mockedInvoke).toHaveBeenLastCalledWith("open_book", { path: "/b.arnorabook" });
    await bookApi.close();
    expect(mockedInvoke).toHaveBeenLastCalledWith("close_book");
    await bookApi.getOpen();
    expect(mockedInvoke).toHaveBeenLastCalledWith("get_open_book");
    await bookApi.listRecent();
    expect(mockedInvoke).toHaveBeenLastCalledWith("list_recent_books");
    await bookApi.forgetRecent("/b.arnorabook");
    expect(mockedInvoke).toHaveBeenLastCalledWith("forget_recent_book", { path: "/b.arnorabook" });
    const meta = { id: "b", title: "T" } as never;
    await bookApi.updateDetails(meta);
    expect(mockedInvoke).toHaveBeenLastCalledWith("update_book_details", { book: meta });
    await bookApi.previewUpdate(null);
    expect(mockedInvoke).toHaveBeenLastCalledWith("preview_manuscript_update", {
      sourcePath: null,
      options: null,
    });
    await bookApi.applyUpdate("/moved.docx");
    expect(mockedInvoke).toHaveBeenLastCalledWith("update_manuscript", {
      sourcePath: "/moved.docx",
      options: null,
    });
  });
});

describe("updateSummary", () => {
  it("counts each kind of change", () => {
    expect(updateSummary(updateFixture())).toBe(
      "1 chapter changed, 1 chapter added, 1 chapter removed, 2 chapters renamed."
    );
    expect(
      updateSummary(
        updateFixture({ added: 0, removed: 0, changed: 3, renamed: 0, reordered: true })
      )
    ).toBe("3 chapters changed, chapters reordered.");
  });

  it("counts matter pages an update adds", () => {
    const update = updateFixture({
      added: 0,
      removed: 0,
      changed: 0,
      renamed: 0,
      matter_added: [{ kind: "dedication", title: null }],
    });
    expect(updateSummary(update)).toBe("1 front and back page added.");
    expect(
      updateSummary({
        ...update,
        matter_added: [
          { kind: "dedication", title: null },
          { kind: "custom", title: "Map" },
        ],
      })
    ).toBe("2 front and back pages added.");
  });

  it("names section roles for sentences", () => {
    expect(sectionRoleName("title-page")).toBe("title page");
    expect(sectionRoleName("also-by")).toBe("also by");
    expect(sectionRoleName("bogus" as never)).toBe("bogus");
  });

  it("says when there is nothing to do", () => {
    expect(updateSummary(updateFixture({ added: 0, removed: 0, changed: 0, renamed: 0 }))).toBe(
      "Nothing to update: the book already matches the manuscript."
    );
  });
});

describe("paths", () => {
  it("tells manuscript kinds apart by extension", () => {
    expect(manuscriptKind("/a/Book.scriv")).toBe("scrivener");
    expect(manuscriptKind("/a/Book.scriv/")).toBe("scrivener");
    expect(manuscriptKind("C:\\a\\Book.scriv\\Book.SCRIVX")).toBe("scrivener");
    expect(manuscriptKind("/a/book.md")).toBe("markdown");
    expect(manuscriptKind("/a/book.TXT")).toBe("markdown");
    expect(manuscriptKind("/a/book.docx")).toBe("docx");
    expect(manuscriptKind("/a/book.EPUB")).toBe("epub");
    expect(manuscriptKind("/a/book.kepub.epub")).toBe("epub");
  });

  it("splits paths on either separator", () => {
    expect(baseName("/a/b/Book.docx")).toBe("Book.docx");
    expect(baseName("C:\\a\\Book.scriv\\")).toBe("Book.scriv");
    expect(baseName("Book.md")).toBe("Book.md");
    expect(dirName("/a/b/Book.docx")).toBe("/a/b");
    expect(dirName("C:\\a\\Book.docx")).toBe("C:\\a");
    expect(dirName("Book.md")).toBe("");
  });

  it("suggests a safe book file name beside the manuscript", () => {
    expect(suggestBookPath("/books/draft.docx", "The Lantern: Ledger?")).toBe(
      "/books/The Lantern Ledger.arnorabook"
    );
    expect(suggestBookPath("C:\\books\\draft.docx", "Ledger")).toBe("C:\\books\\Ledger.arnorabook");
    expect(suggestBookPath("/books/Ledger.scriv/Ledger.scrivx", "Ledger")).toBe(
      "/books/Ledger.arnorabook"
    );
    expect(suggestBookPath("draft.md", "  ")).toBe("Untitled.arnorabook");
  });
});

describe("droppedNotes", () => {
  it("counts the images and notes that came through", () => {
    expect(droppedNotes(previewFixture({ image_count: 2, note_count: 1 }))).toEqual([
      "2 images and 1 note came through. They're placed in print and the ebook.",
    ]);
    expect(droppedNotes(previewFixture({ image_count: 1 }))[0]).toMatch(/^1 image came/);
    expect(droppedNotes(previewFixture({ note_count: 3 }))[0]).toMatch(/^3 notes came/);
  });

  it("says nothing when nothing is dropped", () => {
    expect(droppedNotes(previewFixture())).toEqual([]);
  });

  it("explains each thing left out, in the right number", () => {
    const notes = droppedNotes(
      previewFixture({
        headings_from_text: true,
        dropped: { tracked_changes: 1, comments: 2, notes: 1, images: 3, tables: 1 },
        skipped_part_paragraphs: 2,
        skipped_documents: ["Notes to self", "Cut scenes"],
      })
    );
    expect(notes).toEqual([
      expect.stringContaining("no heading styles"),
      "1 tracked change was read as accepted.",
      "2 comments are left out.",
      "1 footnote or endnote is left out.",
      "3 images are left out. Only PNG and JPEG pictures are kept.",
      "1 table becomes plain paragraphs.",
      "2 paragraphs between a part heading and its first chapter are skipped.",
      "2 documents are left out because “Include in Compile” is off: Notes to self, Cut scenes.",
    ]);
    const single = droppedNotes(
      previewFixture({
        dropped: { tracked_changes: 2, comments: 1, notes: 2, images: 1, tables: 2 },
        skipped_part_paragraphs: 1,
        skipped_documents: ["Old opening"],
      })
    );
    expect(single).toContain(
      "1 paragraph between a part heading and its first chapter is skipped."
    );
    expect(single).toContain("2 footnotes and endnotes are left out.");
    expect(single).toContain(
      "1 document is left out because “Include in Compile” is off: Old opening."
    );
  });
});
