import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { open as openFile } from "@tauri-apps/plugin-dialog";
import UpdateManuscriptDialog from "./UpdateManuscriptDialog.svelte";
import { bookFixture, updateFixture } from "../../test/fixtures";

const mockedInvoke = vi.mocked(invoke);
const mockedOpen = vi.mocked(openFile);

function show(onUpdated = vi.fn()) {
  render(UpdateManuscriptDialog, { open: true, info: bookFixture(), onUpdated });
  return onUpdated;
}

describe("UpdateManuscriptDialog", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedOpen.mockReset();
  });

  it("previews the changes and applies them", async () => {
    const book = bookFixture();
    mockedInvoke.mockImplementation(async (cmd) =>
      cmd === "update_manuscript" ? { update: updateFixture(), book } : updateFixture()
    );
    const onUpdated = show();
    await screen.findByTestId("update-summary");
    expect(screen.getByText(/Re-read ledger.docx/)).toBeTruthy();
    expect(screen.getByText("Text changed")).toBeTruthy();
    expect(screen.getByText("New")).toBeTruthy();
    expect(screen.getByText("Removed")).toBeTruthy();
    expect(screen.getByText("Renamed")).toBeTruthy();
    expect(screen.getByText(/was “The Crossing”, 2 scenes changed, 1 scene added/)).toBeTruthy();
    expect(screen.getByText(/1 per-chapter or per-scene setting belong/)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Update the book" }));
    await screen.findByText("Book updated");
    expect(onUpdated).toHaveBeenCalledWith(book);
    expect(mockedInvoke).toHaveBeenLastCalledWith("update_manuscript", {
      sourcePath: null,
      options: null,
    });
    expect(screen.getAllByRole("button", { name: "Close" })).toHaveLength(2);
  });

  it("says when the manuscript has not changed", async () => {
    mockedInvoke.mockResolvedValue(
      updateFixture({
        source_changed: false,
        added: 0,
        removed: 0,
        changed: 0,
        renamed: 0,
        flags_dropped: 2,
      })
    );
    show();
    await screen.findByText(/hasn't changed since the last import/);
    expect(screen.getByText(/2 per-chapter or per-scene settings/)).toBeTruthy();
    expect(screen.queryByRole("list", { name: "Changes" })).toBeNull();
    const apply = screen.getByRole("button", { name: "Update the book" }) as HTMLButtonElement;
    expect(apply.disabled).toBe(true);
    await fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  });

  it("finds a moved manuscript", async () => {
    mockedInvoke
      .mockRejectedValueOnce("Couldn't find the manuscript at /old.docx")
      .mockResolvedValueOnce(updateFixture({ reordered: true }));
    mockedOpen.mockResolvedValueOnce(null).mockResolvedValueOnce("/new.docx");
    show();
    const find = await screen.findByRole("button", { name: "Find the manuscript…" });
    await fireEvent.click(find);
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
    await fireEvent.click(find);
    await screen.findByTestId("update-summary");
    expect(mockedInvoke).toHaveBeenLastCalledWith("preview_manuscript_update", {
      sourcePath: "/new.docx",
      options: null,
    });
  });

  it("lists the matter pages an update adds", async () => {
    mockedInvoke.mockResolvedValue(
      updateFixture({
        chapters: [],
        added: 0,
        removed: 0,
        changed: 0,
        renamed: 0,
        flags_dropped: 0,
        matter_added: [
          { kind: "dedication", title: null },
          { kind: "custom", title: "Author's Note" },
        ],
      })
    );
    show();
    const text = await screen.findByTestId("update-matter");
    expect(text.textContent).toContain("Dedication, Author's Note");
    expect(
      (screen.getByRole("button", { name: "Update the book" }) as HTMLButtonElement).disabled
    ).toBe(false);
  });

  it("reports failures", async () => {
    mockedInvoke.mockImplementation(async (cmd) => {
      if (cmd === "update_manuscript") throw "disk full";
      return updateFixture();
    });
    mockedOpen.mockRejectedValue("no picker");
    show();
    await screen.findByTestId("update-summary");
    await fireEvent.click(screen.getByRole("button", { name: "Update the book" }));
    await screen.findByText("Couldn't update the book: disk full");
    expect(screen.queryByRole("button", { name: "Find the manuscript…" })).toBeNull();
  });

  it("explains a missing picker", async () => {
    mockedInvoke.mockRejectedValue("Couldn't find the manuscript at /old.docx");
    mockedOpen.mockRejectedValue("no picker");
    show();
    await fireEvent.click(await screen.findByRole("button", { name: "Find the manuscript…" }));
    await screen.findByText("Couldn't open the file picker: no picker");
  });
});
