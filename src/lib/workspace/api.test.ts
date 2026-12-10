import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { publishApi } from "./api";
import { edition, matterItem, profile } from "../../test/publishFixtures";

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(undefined);
});

it("calls each publish command with camelCase arguments", async () => {
  const e = edition();
  const m = matterItem();
  const p = profile();
  await publishApi.listEditions("p");
  await publishApi.createEdition("p", "Ebook", "epub");
  await publishApi.updateEdition(e);
  await publishApi.deleteEdition("e");
  await publishApi.listMatterItems("p");
  await publishApi.createMatterItem("p", "title");
  await publishApi.createMatterItem("p", "title", "back");
  await publishApi.updateMatterItem(m);
  await publishApi.deleteMatterItem("m");
  await publishApi.reorderMatterItems("p", "front", ["a", "b"]);
  await publishApi.listPresets();
  await publishApi.listPenNameProfiles();
  await publishApi.createPenNameProfile("Mara");
  await publishApi.updatePenNameProfile(p);
  await publishApi.deletePenNameProfile("pn");
  await publishApi.getBookIr("p");
  await publishApi.previewPrintEdition("e", [1, 2], 1.5);
  await publishApi.exportPrintPdf("e", "/tmp/b.pdf");
  await publishApi.previewEpubEdition("e");
  await publishApi.exportEpub("e", "/tmp/b.epub");
  await publishApi.epubcheckStatus();
  expect(vi.mocked(invoke).mock.calls).toEqual([
    ["list_editions", { bookId: "p" }],
    ["create_edition", { bookId: "p", name: "Ebook", kind: "epub" }],
    ["update_edition", { edition: e }],
    ["delete_edition", { editionId: "e" }],
    ["list_matter_items", { bookId: "p" }],
    ["create_matter_item", { bookId: "p", kind: "title", placement: null }],
    ["create_matter_item", { bookId: "p", kind: "title", placement: "back" }],
    ["update_matter_item", { item: m }],
    ["delete_matter_item", { matterItemId: "m" }],
    ["reorder_matter_items", { bookId: "p", placement: "front", matterItemIds: ["a", "b"] }],
    ["list_presets"],
    ["list_pen_name_profiles"],
    ["create_pen_name_profile", { penName: "Mara" }],
    ["update_pen_name_profile", { profile: p }],
    ["delete_pen_name_profile", { profileId: "pn" }],
    ["get_book_ir", { bookId: "p" }],
    ["preview_print_edition", { editionId: "e", pages: [1, 2], pixelsPerPt: 1.5 }],
    ["export_print_pdf", { editionId: "e", path: "/tmp/b.pdf" }],
    ["preview_epub_edition", { editionId: "e" }],
    ["export_epub", { editionId: "e", path: "/tmp/b.epub" }],
    ["epubcheck_status"],
  ]);
});
