import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { createAppState } from "$lib/app.svelte";
import ImportDialog from "./ImportDialog.svelte";
import Library from "./Library.svelte";
import { bookFixture, previewFixture, recentFixture } from "../../test/fixtures";
import type { ImportOptions } from "$lib/api/types";

const mockedInvoke = vi.mocked(invoke);
const mockedSave = vi.mocked(save);

describe("Library", () => {
  beforeEach(() => mockedInvoke.mockReset().mockResolvedValue([]));

  it("invites a first book when there are no recent ones", () => {
    const app = createAppState();
    render(Library, { app, version: "0.1.0" });
    expect(screen.getByRole("heading", { name: "Arnora Publish" })).toBeTruthy();
    expect(screen.getByText("Books you make or open appear here.")).toBeTruthy();
    expect(screen.getByTestId("version").textContent).toBe("Version 0.1.0");
  });

  it("lists recent books, flags missing ones, and opens or forgets them", async () => {
    const app = createAppState();
    app.recent = [
      recentFixture(),
      recentFixture({ path: "/gone/Northlight.arnorabook", title: "Northlight", exists: false }),
    ];
    const openAt = vi.spyOn(app, "openAt").mockResolvedValue();
    const forget = vi.spyOn(app, "forget").mockResolvedValue();
    render(Library, { app });

    expect(screen.getByText("Not found")).toBeTruthy();
    const missing = screen.getByTitle("/gone/Northlight.arnorabook");
    expect(missing.hasAttribute("disabled")).toBe(true);

    await fireEvent.click(screen.getByTitle("/books/The Lantern Ledger.arnorabook"));
    expect(openAt).toHaveBeenCalledWith("/books/The Lantern Ledger.arnorabook");
    await fireEvent.click(screen.getByLabelText("Remove Northlight from recent books"));
    expect(forget).toHaveBeenCalledWith("/gone/Northlight.arnorabook");
  });

  it("starts the two flows and shows errors", async () => {
    const app = createAppState();
    const choose = vi.spyOn(app, "chooseManuscript").mockResolvedValue();
    const chooseBook = vi.spyOn(app, "chooseBook").mockResolvedValue();
    app.error = "Not a book file";
    render(Library, { app });
    await fireEvent.click(screen.getByRole("button", { name: "New book from a manuscript…" }));
    await fireEvent.click(screen.getByRole("button", { name: "Open a book…" }));
    expect(choose).toHaveBeenCalled();
    expect(chooseBook).toHaveBeenCalled();
    expect(screen.getByRole("alert").textContent).toContain("Not a book file");
    await fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(app.error).toBe("");
  });
});

describe("ImportDialog", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedSave.mockReset();
  });

  it("previews a Word file, re-previews on a mapping change, and makes the book", async () => {
    mockedInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "preview_manuscript_import") return previewFixture();
      if (cmd === "create_book_from_manuscript") return bookFixture();
      return [];
    });
    const app = createAppState();
    render(ImportDialog, { app });
    app.importPath = "/books/ledger.docx";

    expect(await screen.findByTestId("import-summary")).toBeTruthy();
    expect(screen.getByText("New book from a Word document")).toBeTruthy();
    expect(screen.getByText(/will be called “The Lantern Ledger”/)).toBeTruthy();

    await fireEvent.change(screen.getByLabelText("Heading 2"), { target: { value: "scene" } });
    await waitFor(() =>
      expect(mockedInvoke).toHaveBeenLastCalledWith("preview_manuscript_import", {
        path: "/books/ledger.docx",
        options: expect.objectContaining({
          heading_roles: { "1": "part", "2": "scene" },
        }),
      })
    );
    await fireEvent.change(screen.getByLabelText("Do empty lines mark scene breaks?"), {
      target: { value: "2" },
    });
    await waitFor(() =>
      expect(mockedInvoke).toHaveBeenLastCalledWith(
        "preview_manuscript_import",
        expect.objectContaining({ options: expect.objectContaining({ blank_line_break: 2 }) })
      )
    );

    mockedSave.mockResolvedValueOnce("/books/Ledger.arnorabook");
    await fireEvent.click(screen.getByRole("button", { name: "Make the book…" }));
    await waitFor(() => expect(app.book).not.toBeNull());
    expect(app.importPath).toBeNull();
  });

  it("shows the matter it found and lets the writer change what a section becomes", async () => {
    mockedInvoke.mockImplementation(async () => previewFixture());
    const app = createAppState();
    render(ImportDialog, { app });
    app.importPath = "/books/ledger.md";
    const found = await screen.findByTestId("import-matter");
    expect(found.textContent).toContain("Found 1 front and back page (dedication)");
    const select = screen.getByLabelText("What “Dedication” becomes") as HTMLSelectElement;
    expect(select.value).toBe("dedication");
    expect(screen.queryByLabelText("What “Part One” becomes")).toBeNull();
    await fireEvent.change(select, { target: { value: "chapter" } });
    await waitFor(() =>
      expect(mockedInvoke).toHaveBeenLastCalledWith("preview_manuscript_import", {
        path: "/books/ledger.md",
        options: expect.objectContaining({ section_roles: { Dedication: "chapter" } }),
      })
    );
  });

  it("strikes out a section left out", async () => {
    const preview = previewFixture({ matter_count: 0 });
    preview.sections[0] = { ...preview.sections[0], role: "skip" };
    mockedInvoke.mockImplementation(async () => preview);
    const app = createAppState();
    render(ImportDialog, { app });
    app.importPath = "/books/ledger.md";
    await screen.findByTestId("import-summary");
    expect(screen.queryByTestId("import-matter")).toBeNull();
    expect(screen.getByText("Dedication", { selector: "span" }).className).toContain(
      "line-through"
    );
  });

  it("shows Scrivener notes and sends no options", async () => {
    mockedInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "preview_manuscript_import")
        return previewFixture({ levels: [], skipped_documents: ["Notes to self"] });
      if (cmd === "create_book_from_manuscript") return Promise.reject("Disk full");
      return [];
    });
    const app = createAppState();
    render(ImportDialog, { app });
    app.importPath = "/books/Ledger.scriv";

    expect(await screen.findByText(/Only the Draft folder is read/)).toBeTruthy();
    expect(screen.getByText(/Include in Compile/)).toBeTruthy();
    mockedSave.mockResolvedValueOnce("/books/Ledger.arnorabook");
    await fireEvent.click(screen.getByRole("button", { name: "Make the book…" }));
    expect(await screen.findByText("Couldn't make the book: Disk full")).toBeTruthy();
    expect(mockedInvoke).toHaveBeenCalledWith(
      "create_book_from_manuscript",
      expect.objectContaining({ options: null })
    );
  });

  it("titles an EPUB import and says how its scene breaks are found", async () => {
    mockedInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "preview_manuscript_import") return previewFixture();
      return [];
    });
    const app = createAppState();
    render(ImportDialog, { app });
    app.importPath = "/books/ledger.epub";
    expect(await screen.findByText("New book from an EPUB")).toBeTruthy();
    expect(screen.getByText(/ornaments and lines such as \*\*\*/)).toBeTruthy();
  });

  it("asks what the picture on the first page becomes", async () => {
    mockedInvoke.mockImplementation(async (_cmd: string, args?: unknown) => {
      const preview = previewFixture({
        cover_picture: { name: "cover.png", width_px: 1024, height_px: 1536 },
      });
      const options = (args as { options?: ImportOptions | null })?.options;
      return options ? { ...preview, options } : preview;
    });
    const app = createAppState();
    render(ImportDialog, { app });
    app.importPath = "/books/ledger.docx";
    const select = (await screen.findByLabelText(
      "The picture on the first page"
    )) as HTMLSelectElement;
    expect(select.value).toBe("title_page");
    expect(
      screen.getByText(/cover\.png, 1024 × 1536 px\. It takes the place of the text title page/)
    ).toBeTruthy();
    await fireEvent.change(select, { target: { value: "page" } });
    expect(await screen.findByText(/a page of its own/)).toBeTruthy();
    await waitFor(() =>
      expect(mockedInvoke).toHaveBeenLastCalledWith(
        "preview_manuscript_import",
        expect.objectContaining({ options: expect.objectContaining({ cover_picture: "page" }) })
      )
    );
  });

  it("offers to keep front matter in Markdown and reports a bad file", async () => {
    mockedInvoke.mockImplementation(async (_cmd: string, args?: unknown) => {
      const path = (args as { path?: string })?.path;
      if (path === "/books/broken.md") return Promise.reject("Couldn't read the file");
      return previewFixture({
        front_matter_paragraphs: 3,
        front_matter_words: 40,
        single_blank_runs: 2,
      });
    });
    const app = createAppState();
    render(ImportDialog, { app });
    app.importPath = "/books/ledger.md";
    expect(await screen.findByText("New book from Markdown")).toBeTruthy();
    expect(await screen.findByText(/found 2 extra empty lines/)).toBeTruthy();
    await fireEvent.click(screen.getByLabelText("Keep the text before the first chapter"));
    await waitFor(() =>
      expect(mockedInvoke).toHaveBeenLastCalledWith(
        "preview_manuscript_import",
        expect.objectContaining({ options: expect.objectContaining({ keep_front_matter: true }) })
      )
    );
    await fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(app.importPath).toBeNull();

    app.importPath = "/books/broken.md";
    expect(await screen.findByText("Couldn't read the file")).toBeTruthy();
  });
});
