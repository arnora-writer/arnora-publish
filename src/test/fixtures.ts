// Fictional data for frontend tests. Never use real titles, imprints or pen names.
import type { BookInfo, ImportPreview, ManuscriptUpdate, RecentBook } from "$lib/api/types";

export function previewFixture(overrides: Partial<ImportPreview> = {}): ImportPreview {
  return {
    book_title: "The Lantern Ledger",
    part_count: 1,
    chapter_count: 2,
    scene_count: 3,
    word_count: 1234,
    levels: [
      { level: 1, label: "Heading 1", count: 1, role: "part", examples: ["Part One"] },
      { level: 2, label: "Heading 2", count: 2, role: "chapter", examples: ["The Lamp Room"] },
    ],
    headings_from_text: false,
    chapters: [
      { title: "Part One", is_part: true, scene_count: 0, word_count: 0 },
      { title: "The Lamp Room", is_part: false, scene_count: 2, word_count: 800 },
      { title: "Low Tide", is_part: false, scene_count: 1, word_count: 434 },
    ],
    sections: [
      {
        key: "Dedication",
        title: "Dedication",
        is_part: false,
        role: "dedication",
        detected: "dedication",
        scene_count: 1,
        word_count: 6,
      },
      {
        key: "Part One",
        title: "Part One",
        is_part: true,
        role: "chapter",
        detected: "chapter",
        scene_count: 0,
        word_count: 0,
      },
      {
        key: "Chapter 1: The Lamp Room",
        title: "The Lamp Room",
        is_part: false,
        role: "chapter",
        detected: "chapter",
        scene_count: 2,
        word_count: 800,
      },
      {
        key: "Low Tide",
        title: "Low Tide",
        is_part: false,
        role: "chapter",
        detected: "chapter",
        scene_count: 1,
        word_count: 434,
      },
    ],
    matter_count: 1,
    front_matter_paragraphs: 0,
    front_matter_words: 0,
    front_matter_kept: false,
    skipped_part_paragraphs: 0,
    single_blank_runs: 0,
    multi_blank_runs: 0,
    dropped: { tracked_changes: 0, comments: 0, notes: 0, images: 0, tables: 0 },
    skipped_documents: [],
    options: {
      heading_roles: { "1": "part", "2": "chapter" },
      blank_line_break: 0,
      keep_front_matter: false,
      section_roles: { Dedication: "dedication" },
    },
    ...overrides,
  };
}

export function bookFixture(overrides: Partial<BookInfo> = {}): BookInfo {
  return {
    path: "/books/The Lantern Ledger.arnorabook",
    book: {
      id: "b1",
      title: "The Lantern Ledger",
      subtitle: null,
      author: "Mara Quill",
      language: "en",
      created_at: "2026-12-10T10:00:00Z",
      modified_at: "2026-12-10T10:00:00Z",
    },
    source: {
      kind: "docx",
      path: "/books/ledger.docx",
      content_hash: "abc",
      options: "{}",
      imported_at: "2026-12-10T10:00:00Z",
    },
    outline: [
      { id: "p1", title: "Part One", is_part: true, scene_count: 0, word_count: 0 },
      { id: "c1", title: "The Lamp Room", is_part: false, scene_count: 2, word_count: 800 },
    ],
    ...overrides,
  };
}

export function recentFixture(overrides: Partial<RecentBook> = {}): RecentBook {
  return {
    path: "/books/The Lantern Ledger.arnorabook",
    title: "The Lantern Ledger",
    author: "Mara Quill",
    opened_at: "2026-12-10T10:00:00Z",
    exists: true,
    ...overrides,
  };
}

export function updateFixture(overrides: Partial<ManuscriptUpdate> = {}): ManuscriptUpdate {
  return {
    source_path: "/books/The Lantern Ledger.docx",
    source_changed: true,
    chapters: [
      {
        title: "Part One",
        is_part: true,
        kind: "unchanged",
        renamed_from: null,
        scenes_added: 0,
        scenes_removed: 0,
        scenes_changed: 0,
      },
      {
        title: "The Ferry",
        is_part: false,
        kind: "changed",
        renamed_from: "The Crossing",
        scenes_added: 1,
        scenes_removed: 1,
        scenes_changed: 2,
      },
      {
        title: "Low Tide",
        is_part: false,
        kind: "added",
        renamed_from: null,
        scenes_added: 2,
        scenes_removed: 0,
        scenes_changed: 0,
      },
      {
        title: "The Ledger",
        is_part: false,
        kind: "removed",
        renamed_from: null,
        scenes_added: 0,
        scenes_removed: 3,
        scenes_changed: 0,
      },
      {
        title: "Northlight",
        is_part: false,
        kind: "unchanged",
        renamed_from: "North Light",
        scenes_added: 0,
        scenes_removed: 0,
        scenes_changed: 0,
      },
    ],
    added: 1,
    removed: 1,
    changed: 1,
    renamed: 2,
    unchanged: 1,
    reordered: false,
    flags_dropped: 1,
    matter_added: [],
    ...overrides,
  };
}
