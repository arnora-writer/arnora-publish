/** Test data for the Publish workspace. */
import type {
  CoverSpec,
  Edition,
  IrBook,
  MatterItem,
  PenNameProfile,
  PreflightIssue,
  Preset,
  PresetSettings,
  PrintPreview,
} from "../lib/workspace/types";

export const BOOK_ID = "book-1";

export function presetSettings(over: Partial<PresetSettings> = {}): PresetSettings {
  return {
    body_font: "EB Garamond",
    heading_font: "Cormorant Garamond",
    body_size_pt: 11,
    leading_pt: 14.5,
    justify: true,
    hyphenation: true,
    chapter_sink_in: 2,
    chapter_number_style: "word",
    heading_align: "center",
    drop_cap: false,
    small_caps_lead_in: true,
    scene_break_glyph: "* * *",
    running_heads: "author_title",
    small_caps_running_heads: false,
    chapters_start_recto: false,
    ...over,
  };
}

export function preset(over: Partial<Preset> = {}): Preset {
  return {
    id: "preset-sp",
    name: "Stargazer",
    imprint: "Northlight Books",
    builtin: true,
    based_on: null,
    settings: presetSettings(),
    created_at: "",
    modified_at: "",
    ...over,
  };
}

export function edition(over: Partial<Edition> = {}): Edition {
  return {
    id: "ed-1",
    book_id: BOOK_ID,
    name: "KDP Paperback",
    kind: "paperback",
    trim_size: "6x9",
    paper: "cream",
    preset_id: null,
    pen_name_profile_id: null,
    title: null,
    subtitle: null,
    series_name: null,
    series_number: null,
    isbn: null,
    settings: {
      custom_margins_in: null,
      bleed: false,
      front_matter_folios: "roman",
      strict_widows: false,
      hyphenation: null,
      preset_overrides: {},
    },
    position: 0,
    created_at: "",
    modified_at: "",
    ...over,
  };
}

export function matterItem(over: Partial<MatterItem> = {}): MatterItem {
  return {
    id: "m-1",
    book_id: BOOK_ID,
    kind: "dedication",
    placement: "front",
    position: 0,
    title: null,
    content_html: "",
    all_editions: true,
    edition_ids: [],
    created_at: "",
    modified_at: "",
    ...over,
  };
}

export function profile(over: Partial<PenNameProfile> = {}): PenNameProfile {
  return {
    id: "pn-1",
    pen_name: "Mara Quill",
    imprint: "Northlight Books",
    logo_path: null,
    copyright_template: null,
    also_by: [],
    bio_html: null,
    website: null,
    newsletter_url: null,
    created_at: "",
    modified_at: "",
    ...over,
  };
}

export function coverSpec(over: Partial<CoverSpec> = {}): CoverSpec {
  const box = (x: number, width: number) => ({ x, y: 0.125, width, height: 9 });
  return {
    platform: "KDP paperback",
    caseLaminate: false,
    title: "The Lantern Ledger",
    author: "Mara Quill",
    isbn: null,
    trimWidthIn: 6,
    trimHeightIn: 9,
    pageCount: 300,
    paper: "white",
    spineWidthIn: 0.676,
    spineExact: true,
    spineTextAllowed: true,
    spineTextMinPages: 80,
    spineTextClearanceIn: 0.0625,
    bleedIn: 0.125,
    hingeIn: 0,
    safeIn: 0.125,
    fullWidthIn: 12.926,
    fullHeightIn: 9.25,
    fullWidthPx: 3878,
    fullHeightPx: 2775,
    back: box(0.125, 6),
    spine: box(6.125, 0.676),
    front: box(6.801, 6),
    barcode: { x: 3.875, y: 7.675, width: 2, height: 1.2 },
    source: "KDP Help",
    templateNote: "Check against KDP's template.",
    ...over,
  };
}

export function issue(over: Partial<PreflightIssue> = {}): PreflightIssue {
  return { severity: "warning", code: "padded", message: "A note.", page: null, ...over };
}

export function printPreview(over: Partial<PrintPreview> = {}): PrintPreview {
  return {
    pageCount: 3,
    trimWidthIn: 6,
    trimHeightIn: 9,
    bleed: false,
    marginsIn: { top: 0.75, bottom: 0.75, inside: 0.5, outside: 0.5 },
    passes: 1,
    preflight: [],
    cover: coverSpec(),
    pages: [],
    ...over,
  };
}

export function page(n: number) {
  return { page: n, widthPx: 432, heightPx: 648, dataUrl: `data:image/png;base64,${n}` };
}

export const book: IrBook = {
  book_id: BOOK_ID,
  title: "The Lantern Ledger",
  author: "Mara Quill",
  sections: [
    { type: "part", id: "p1", title: "Part One" },
    {
      type: "chapter",
      id: "c1",
      number: 1,
      title: "The Bakery",
      blocks: [
        {
          type: "paragraph",
          indent: "none",
          inlines: [
            {
              type: "text",
              text: "Flour & <light>",
              italic: true,
              bold: true,
              underline: true,
              strikethrough: true,
              small_caps: true,
            },
            { type: "line_break" },
          ],
        },
        { type: "scene_break" },
        {
          type: "paragraph",
          indent: "first_line",
          inlines: [
            {
              type: "text",
              text: "Plain",
              italic: false,
              bold: false,
              underline: false,
              strikethrough: false,
              small_caps: false,
            },
          ],
        },
        { type: "heading", level: 1, inlines: [] },
        { type: "heading", level: 9, inlines: [] },
        { type: "blockquote", blocks: [{ type: "scene_break" }] },
        { type: "list", ordered: true, items: [[{ type: "scene_break" }]] },
        { type: "list", ordered: false, items: [] },
      ],
    },
  ],
};
