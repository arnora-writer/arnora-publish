use super::*;
use crate::commands::publish::create_edition_in;
use crate::commands::publish::print_layout::{self, PrintBlock, PrintSection};
use crate::db::publish::{
    insert_matter_item, insert_pen_name_profile, set_print_flags, update_edition, AlsoByEntry,
    EditionKind, FlagTarget, MatterItem, MatterKind, PenNameProfile, PrintFlags, PrintOverrides,
};
use crate::db::{initialize_schema, insert_chapter, insert_scene};
use crate::db::{Chapter, Scene};
use rusqlite::params;
use typst::layout::Frame;
use typst::layout::FrameItem;

// ----------------------------------------------------------------------------
// Fixture: a small novel with parts, scene breaks, italics and matter
// ----------------------------------------------------------------------------

const PROSE: &[&str] = &[
    "The lamp in the bakery window had been lit before dawn, as it was every morning, and Wren watched the flour drift through its light like snow that had forgotten which way was down.",
    "She had not meant to stay. She had meant to buy one loaf, ask one question, and be gone before the bell over the door had finished ringing. But the baker had looked at her the way people look at a letter they have been expecting for years, and now the tea was poured and the question had grown teeth.",
    "\"You came about the lanterns,\" he said. It was not a question. He set a plate between them, a heel of dark bread and a knob of butter going soft at the edges. \"Everyone does, sooner or later.\"",
    "\"I came about my grandmother,\" Wren said. \"The lanterns were her idea.\"",
    "Outside, the first cart rattled over the cobbles toward the market square. A dog barked twice and thought better of a third. The baker turned his cup a quarter-turn on its saucer, then another, as if he could wind the morning back to a place where he had not yet opened the door.",
    "\"Your grandmother,\" he said at last, \"owed the river a favour. Rivers keep better accounts than banks, and they never forgive a debt. They only wait.\"",
    "Wren thought of the ledger in the attic, its pages swollen with damp, every entry written in the same careful brown ink: <em>one feather, one song, one promise kept</em>. She had taken it for a list of birds. She had taken a great many things for something simpler than they were.",
    "The kettle began to mutter again on the stove. Somewhere above them a floorboard settled, and the whole house seemed to lean in to listen.",
];

fn prose_for(chapter: usize, scene: usize, paragraphs: usize) -> String {
    (0..paragraphs)
        .map(|i| {
            let p = PROSE[(chapter * 3 + scene * 2 + i) % PROSE.len()];
            format!("<p>{p}</p>")
        })
        .collect()
}

fn setup() -> (Connection, Uuid) {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    initialize_schema(&conn).unwrap();
    let book_id = Uuid::new_v4();
    crate::db::insert_test_book(&conn, book_id, "The Lantern Ledger", Some("Mara Quill"));
    (conn, book_id)
}

fn add_chapter(conn: &Connection, book_id: Uuid, title: &str, pos: i32, part: bool) -> Uuid {
    let chapter = Chapter::new(book_id, title, pos).with_is_part(part);
    insert_chapter(conn, &chapter).unwrap();
    chapter.id
}

fn add_scene(conn: &Connection, chapter_id: Uuid, pos: i32, prose: &str) -> Uuid {
    let scene = Scene::new(chapter_id, format!("Scene {pos}"), pos).with_html(prose);
    insert_scene(conn, &scene).unwrap();
    scene.id
}

fn add_matter(conn: &Connection, book_id: Uuid, kind: MatterKind, pos: i32, html: &str) {
    let mut item = MatterItem::new(book_id, kind, kind.default_placement(), pos);
    item.content_html = html.into();
    insert_matter_item(conn, &item).unwrap();
}

/// A book with `chapters` chapters of `scenes` scenes, `paragraphs` each.
fn seed_book(conn: &Connection, book_id: Uuid, chapters: usize, scenes: usize, paragraphs: usize) {
    let mut pos = 0;
    add_chapter(conn, book_id, "Part One: The River", pos, true);
    for c in 0..chapters {
        pos += 1;
        if c == chapters / 2 && chapters > 2 {
            add_chapter(conn, book_id, "Part Two: The Sea", pos, true);
            pos += 1;
        }
        let title = if c % 2 == 0 {
            format!("Chapter {}", c + 1)
        } else {
            "The Baker's Question".to_string()
        };
        let ch = add_chapter(conn, book_id, &title, pos, false);
        for s in 0..scenes {
            add_scene(conn, ch, s as i32, &prose_for(c, s, paragraphs));
        }
    }
}

fn seed_matter(conn: &Connection, book_id: Uuid) {
    add_matter(conn, book_id, MatterKind::HalfTitle, 0, "");
    add_matter(conn, book_id, MatterKind::AlsoBy, 1, "");
    add_matter(conn, book_id, MatterKind::Title, 2, "");
    add_matter(conn, book_id, MatterKind::Copyright, 3, "");
    add_matter(
        conn,
        book_id,
        MatterKind::Dedication,
        4,
        "<p>For my grandmother,</p><p>who kept better accounts than any river.</p>",
    );
    add_matter(conn, book_id, MatterKind::Contents, 5, "");
    add_matter(
        conn,
        book_id,
        MatterKind::Acknowledgments,
        0,
        "<p>Thanks to everyone who read the early drafts, and to the lanterns, who were patient.</p>",
    );
    add_matter(conn, book_id, MatterKind::AboutAuthor, 1, "");
}

fn seed_profile(conn: &Connection) -> Uuid {
    let mut profile = PenNameProfile::new("Mara Quill".into());
    profile.imprint = Some("Northlight Books".into());
    profile.also_by = vec![
        AlsoByEntry {
            title: "The Glass Orchard".into(),
            series: Some("Orchard, Book One".into()),
            url: None,
        },
        AlsoByEntry {
            title: "A Lamp Left Burning".into(),
            series: None,
            url: None,
        },
    ];
    profile.bio_html =
        Some("<p>Mara Quill writes cozy fantasy from a house with too many windows.</p>".into());
    insert_pen_name_profile(conn, &profile).unwrap();
    profile.id
}

/// A paperback edition, optionally adjusted before saving.
fn edition(
    conn: &Connection,
    book_id: Uuid,
    kind: EditionKind,
    adjust: impl FnOnce(&mut crate::db::publish::Edition),
) -> Uuid {
    let mut e = create_edition_in(conn, &book_id, "Print", kind).unwrap();
    e.trim_size = Some("6x9".into());
    adjust(&mut e);
    update_edition(conn, &e).unwrap();
    e.id
}

const YEAR: i32 = 2026;

fn fixed_time() -> Datetime {
    Datetime::from_ymd_hms(2026, 12, 8, 12, 0, 0).unwrap()
}

/// The sample: front matter, two parts, eight chapters, back matter.
fn sample(kind: EditionKind, adjust: impl FnOnce(&mut crate::db::publish::Edition)) -> PrintInputs {
    let (conn, book_id) = setup();
    seed_book(&conn, book_id, 8, 3, 6);
    seed_matter(&conn, book_id);
    let profile = seed_profile(&conn);
    let id = edition(&conn, book_id, kind, |e| {
        e.pen_name_profile_id = Some(profile);
        e.subtitle = Some("A Northlight Tale".into());
        e.isbn = Some("978-1-23456-789-7".into());
        adjust(e);
    });
    gather_inputs(&conn, &id, YEAR).unwrap()
}

// ----------------------------------------------------------------------------
// PDF inspection helpers
// ----------------------------------------------------------------------------

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

fn page_boxes(pdf: &[u8], name: &str) -> Vec<Vec<f32>> {
    let text = String::from_utf8_lossy(pdf);
    let key = format!("/{name}[");
    text.match_indices(&key)
        .map(|(i, _)| {
            let rest = &text[i + key.len()..];
            let end = rest.find(']').unwrap();
            rest[..end]
                .split_whitespace()
                .map(|n| n.parse::<f32>().unwrap())
                .collect()
        })
        .collect()
}

fn frame_text(frame: &Frame, out: &mut String) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => frame_text(&group.frame, out),
            FrameItem::Text(text) => {
                out.push_str(&text.text);
                out.push(' ');
            }
            _ => {}
        }
    }
}

fn page_text(document: &PagedDocument, page: usize) -> String {
    let mut out = String::new();
    frame_text(&document.pages()[page].frame, &mut out);
    out
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join("")
}

// ----------------------------------------------------------------------------
// Golden tests on the sample book
// ----------------------------------------------------------------------------

#[test]
fn paperback_sample_lays_out_and_exports() {
    let inputs = sample(EditionKind::Paperback, |_| {});
    let layout = lay_out_inputs(&inputs).unwrap();
    assert!(
        layout.warnings.iter().all(|w| !w.contains("font")),
        "{:?}",
        layout.warnings
    );
    assert_eq!(layout.page_count % 2, 0, "page count is even");
    assert!(layout.page_count >= 24, "{} pages", layout.page_count);

    // 6x9in = 432x648pt on every page.
    for page in layout.document.pages() {
        assert!((page.frame.width().to_pt() - 432.0).abs() < 0.01);
        assert!((page.frame.height().to_pt() - 648.0).abs() < 0.01);
    }

    let pdf = export_pdf(&layout, fixed_time()).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    // PDF/A-1b identification in the XMP metadata.
    assert!(count(&pdf, b"pdfaid:part") > 0);
    // Every font is embedded, as subsets of the bundled families.
    assert!(count(&pdf, b"EBGaramond-Regular") > 0);
    assert!(count(&pdf, b"EBGaramond-Italic") > 0);
    assert!(count(&pdf, b"CormorantGaramond") > 0);
    assert!(count(&pdf, b"/FontFile2") > 0);
    assert_eq!(
        count(&pdf, b"/FontFile2"),
        count(&pdf, b"/Type/FontDescriptor")
    );
    // No bleed: no TrimBox needed, MediaBox is the trim.
    assert!(page_boxes(&pdf, "TrimBox").is_empty());
    let media = page_boxes(&pdf, "MediaBox");
    assert_eq!(media.len(), layout.page_count);
    assert!(media
        .iter()
        .all(|b| (b[2] - 432.0).abs() < 0.01 && (b[3] - 648.0).abs() < 0.01));
}

#[test]
fn sample_pages_follow_book_conventions() {
    let inputs = sample(EditionKind::Paperback, |_| {});
    let layout = lay_out_inputs(&inputs).unwrap();
    let doc = &layout.document;
    let texts: Vec<String> = (0..layout.page_count).map(|p| page_text(doc, p)).collect();

    // Page 1 is the half-title, page 2 the also-by list, page 3 the title.
    assert!(squash(&texts[0]).contains("TheLanternLedger"));
    assert!(texts[1].contains("Also by"));
    assert!(squash(&texts[1]).contains("LampLeftBurning"));
    assert!(squash(&texts[2]).contains("NorthlightTale"));
    // Copyright on the back of the title page, filled from the profile.
    assert!(texts[3].contains("2026"));
    assert!(texts[3].contains("978-1-23456-789-7"));
    assert!(squash(&texts[3]).contains("PublishedbyNorthlightBooks"));

    // The contents page lists chapters with arabic page numbers.
    let contents = texts.iter().position(|t| t.contains("Contents")).unwrap();
    assert!(squash(&texts[contents]).contains("TheBaker"));

    // Part pages are recto (odd page numbers, so even 0-based indexes).
    let part_one = texts.iter().position(|t| t.contains("Part One")).unwrap();
    assert_eq!(part_one % 2, 0, "part page is a recto");
    // The page after a part page is blank, and the first chapter is recto.
    assert!(
        squash(&texts[part_one + 1]).is_empty(),
        "{:?}",
        texts[part_one + 1]
    );
    assert!(
        squash(&texts[part_one + 2]).contains("CHAPTER") || texts[part_one + 2].contains("Chapter")
    );

    // Folios: the first chapter's second page shows arabic 2... somewhere at
    // the bottom. Running heads: author on versos, title on rectos.
    let second = part_one + 3;
    let t = squash(&texts[second]);
    assert!(
        t.contains("MaraQuill") || t.contains("TheLanternLedger"),
        "running head on page {}: {t}",
        second + 1
    );
    // Chapter openers carry no running head.
    assert!(!squash(&texts[part_one + 2]).contains("MaraQuill"));
}

#[test]
fn bleed_widens_the_media_box_and_writes_a_trim_box() {
    let inputs = sample(EditionKind::Paperback, |e| e.settings.bleed = true);
    let layout = lay_out_inputs(&inputs).unwrap();
    let pdf = export_pdf(&layout, fixed_time()).unwrap();
    let media = page_boxes(&pdf, "MediaBox");
    let trim = page_boxes(&pdf, "TrimBox");
    assert_eq!(trim.len(), layout.page_count);
    for (m, t) in media.iter().zip(&trim) {
        // 6.125 x 9.25in media, 6 x 9in trim.
        assert!((m[2] - m[0] - 441.0).abs() < 0.01, "{m:?}");
        assert!((m[3] - m[1] - 666.0).abs() < 0.01, "{m:?}");
        assert!((t[2] - t[0] - 432.0).abs() < 0.01, "{t:?}");
        assert!((t[3] - t[1] - 648.0).abs() < 0.01, "{t:?}");
    }
    // Recto bleed is on the right (trim starts at 0); verso on the left.
    assert!(trim[0][0].abs() < 0.01);
    assert!((trim[1][0] - 9.0).abs() < 0.01);
}

#[test]
fn ingram_editions_end_on_a_blank_page() {
    let inputs = sample(EditionKind::Ingram, |_| {});
    let layout = lay_out_inputs(&inputs).unwrap();
    assert_eq!(layout.page_count % 2, 0);
    let last = page_text(&layout.document, layout.page_count - 1);
    assert!(squash(&last).is_empty(), "{last:?}");
    // IngramSpark keeps 0.5in on every side.
    let m = layout.doc.settings.margins_in;
    assert!(m.top >= 0.5 && m.bottom >= 0.5 && m.outside >= 0.5 && m.inside >= 0.5);
}

#[test]
fn long_books_get_a_wider_gutter_in_a_second_pass() {
    let (conn, book_id) = setup();
    seed_book(&conn, book_id, 40, 4, 10);
    let id = edition(&conn, book_id, EditionKind::Paperback, |_| {});
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let layout = lay_out_inputs(&inputs).unwrap();
    assert!(layout.page_count > 150, "{} pages", layout.page_count);
    assert!(layout.passes >= 2);
    let platform = platform_for(EditionKind::Paperback).unwrap();
    let expected = platform.default_margins(layout.page_count, false);
    assert_eq!(layout.doc.settings.margins_in.inside, expected.inside);
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
}

#[test]
fn custom_margins_compile_once_and_warn_below_the_minimum() {
    let inputs = sample(EditionKind::Paperback, |e| {
        e.settings.custom_margins_in = Some(MarginsIn {
            top: 0.2,
            bottom: 0.6,
            inside: 0.3,
            outside: 0.5,
        })
    });
    let layout = lay_out_inputs(&inputs).unwrap();
    assert_eq!(layout.passes, 1);
    assert_eq!(layout.doc.settings.margins_in.top, 0.2);
    let issues = preflight_for(&layout, &inputs).unwrap();
    let margins: Vec<_> = issues.iter().filter(|i| i.code == "margin").collect();
    assert!(margins.iter().any(|i| i.message.contains("top margin")));
    assert!(margins
        .iter()
        .any(|i| i.message.contains("inside (gutter)")));
    assert!(margins
        .iter()
        .all(|i| i.severity == preflight::Severity::Error));
    // Errors stop the export before a file is written.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.pdf");
    let err = write_print_pdf(&inputs, path.to_str().unwrap(), fixed_time()).unwrap_err();
    assert!(err.starts_with("Preflight found"), "{err}");
    assert!(!path.exists());
}

#[test]
fn short_books_warn_about_the_page_minimum() {
    let (conn, book_id) = setup();
    seed_book(&conn, book_id, 1, 1, 2);
    let id = edition(&conn, book_id, EditionKind::Hardcover, |_| {});
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let layout = lay_out_inputs(&inputs).unwrap();
    let issues = preflight_for(&layout, &inputs).unwrap();
    assert!(
        issues
            .iter()
            .any(|i| i.code == "page-count" && i.message.contains("at least 75 pages")),
        "{issues:?}"
    );
}

#[test]
fn print_flags_reach_the_layout() {
    let (conn, book_id) = setup();
    let ch = add_chapter(&conn, book_id, "Opening", 0, false);
    add_scene(&conn, ch, 0, &prose_for(0, 0, 3));
    let second = add_scene(&conn, ch, 1, &prose_for(0, 1, 3));
    set_print_flags(
        &conn,
        &PrintFlags {
            target: FlagTarget::Chapter,
            target_id: ch,
            overrides: PrintOverrides {
                start_on_recto: Some(true),
                drop_cap: Some(false),
                ornament: None,
            },
        },
    )
    .unwrap();
    set_print_flags(
        &conn,
        &PrintFlags {
            target: FlagTarget::Scene,
            target_id: second,
            overrides: PrintOverrides {
                start_on_recto: None,
                drop_cap: Some(true),
                ornament: Some(false),
            },
        },
    )
    .unwrap();
    let id = edition(&conn, book_id, EditionKind::Paperback, |_| {});
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let layout = lay_out_inputs(&inputs).unwrap();
    let PrintSection::Chapter { recto, blocks, .. } = &layout.doc.sections[0] else {
        panic!("expected a chapter");
    };
    assert!(recto);
    // Chapter drop cap turned off: the opener has a lead-in but no initial.
    assert!(matches!(&blocks[0], PrintBlock::P { drop: None, runs, .. } if runs[0].sc));
    // The scene break is blank (no ornament) and the next scene opens with a
    // drop cap.
    let brk = blocks
        .iter()
        .position(|b| matches!(b, PrintBlock::Break { .. }))
        .unwrap();
    assert!(matches!(
        blocks[brk],
        PrintBlock::Break {
            ornament: false,
            scene: Some(_)
        }
    ));
    assert!(matches!(
        &blocks[brk + 1],
        PrintBlock::P { drop: Some(_), .. }
    ));
}

// ----------------------------------------------------------------------------
// Text safety: book text never reaches Typst as markup
// ----------------------------------------------------------------------------

/// Deterministic xorshift so the "random" strings are the same every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Characters that are syntax in Typst markup or code, plus letters.
const NASTY: &[char] = &[
    '#', '*', '_', '$', '@', '<', '>', '\\', '[', ']', '{', '}', '(', ')', '`', '~', '=', '-', '+',
    '/', '\'', '"', ';', ':', '.', ',', '%', '&', '|', '!', '?', '^', 'a', 'b', 'Z', '1', '0', 'é',
    '\u{2014}', '\u{2019}',
];

fn random_text(rng: &mut Rng) -> String {
    let len = 1 + (rng.next() % 24) as usize;
    let mut s = String::new();
    for _ in 0..len {
        let c = NASTY[(rng.next() % NASTY.len() as u64) as usize];
        s.push(c);
        if rng.next().is_multiple_of(5) {
            s.push(' ');
        }
    }
    s
}

#[test]
fn any_text_passes_through_typst_unchanged() {
    let inputs = sample(EditionKind::Paperback, |_| {});
    let mut doc = build_print_doc(&inputs, false);
    let mut rng = Rng(0x5eed_1234_abcd_9876);
    let cases: Vec<String> = (0..300).map(|_| random_text(&mut rng)).collect();
    // One matter page per case, so each case's text can be read back from
    // its own page.
    doc.sections = cases
        .iter()
        .map(|text| PrintSection::Matter {
            kind: crate::db::publish::MatterKind::Custom,
            layout: print_layout::MatterLayout::Flow,
            start: print_layout::Start::Next,
            heads: false,
            folio: false,
            folios: "1".into(),
            reset_folio: false,
            title: String::new(),
            heading: None,
            subtitle: None,
            imprint: None,
            series_line: None,
            blocks: vec![PrintBlock::P {
                runs: vec![print_layout::PrintRun::plain(text.clone())],
                indent: false,
                align: print_layout::Align::Start,
                drop: None,
                words: Vec::new(),
            }],
        })
        .collect();
    doc.settings.hyphenate = false;
    doc.settings.justify = false;
    let platform = platform_for(EditionKind::Paperback).unwrap();
    let layout = lay_out(doc, platform, None).unwrap();
    for (i, text) in cases.iter().enumerate() {
        assert_eq!(
            squash(&page_text(&layout.document, i)),
            squash(text),
            "case {i}: {text:?}"
        );
    }
}

// ----------------------------------------------------------------------------
// Inputs and errors
// ----------------------------------------------------------------------------

#[test]
fn gather_inputs_rejects_what_cant_be_printed() {
    let (conn, book_id) = setup();
    assert!(gather_inputs(&conn, &Uuid::new_v4(), YEAR)
        .unwrap_err()
        .contains("Edition not found"));
    let epub = create_edition_in(&conn, &book_id, "Ebook", EditionKind::Epub).unwrap();
    assert!(gather_inputs(&conn, &epub.id, YEAR)
        .unwrap_err()
        .contains("ebook"));
    let no_trim = create_edition_in(&conn, &book_id, "Paper", EditionKind::Paperback).unwrap();
    conn.execute(
        "UPDATE editions SET trim_size = NULL WHERE id = ?1",
        params![no_trim.id.to_string()],
    )
    .unwrap();
    assert!(gather_inputs(&conn, &no_trim.id, YEAR)
        .unwrap_err()
        .contains("trim size"));
    conn.execute(
        "UPDATE editions SET trim_size = 'big' WHERE id = ?1",
        params![no_trim.id.to_string()],
    )
    .unwrap();
    assert!(gather_inputs(&conn, &no_trim.id, YEAR)
        .unwrap_err()
        .contains("should look like"));
    // No preset chosen: Stargazer.
    let default_preset = edition(&conn, book_id, EditionKind::Paperback, |e| {
        e.preset_id = None
    });
    let inputs = gather_inputs(&conn, &default_preset, YEAR).unwrap();
    assert_eq!(inputs.preset.heading_font, "Cormorant Garamond");
}

#[test]
fn every_builtin_preset_lays_out_with_bundled_fonts() {
    let (conn, book_id) = setup();
    seed_book(&conn, book_id, 1, 2, 3);
    for (preset_id, name, _) in crate::db::publish::builtin_presets() {
        let id = edition(&conn, book_id, EditionKind::Paperback, |e| {
            e.preset_id = Some(Uuid::parse_str(preset_id).unwrap())
        });
        let layout = lay_out_inputs(&gather_inputs(&conn, &id, YEAR).unwrap())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(layout.warnings.is_empty(), "{name}: {:?}", layout.warnings);
        assert!(layout.page_count > 0, "{name}");
        let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
        let issues = preflight_for(&layout, &inputs).unwrap();
        assert!(
            issues
                .iter()
                .all(|i| i.code == "page-count" || i.severity == preflight::Severity::Warning),
            "{name}: {issues:?}"
        );
        assert!(
            !issues
                .iter()
                .any(|i| i.code.starts_with("font") || i.code == "missing-glyph"),
            "{name}: {issues:?}"
        );
    }
}

#[test]
fn fonts_that_are_not_bundled_say_so() {
    let (conn, book_id) = setup();
    seed_book(&conn, book_id, 1, 1, 2);
    let moonfish = Uuid::parse_str(crate::db::publish::MOONFISH_PRESET_ID).unwrap();
    let id = edition(&conn, book_id, EditionKind::Paperback, |e| {
        e.preset_id = Some(moonfish);
        e.settings
            .preset_overrides
            .insert("body_font".into(), serde_json::json!("Crimson Pro"));
    });
    let err = lay_out_inputs(&gather_inputs(&conn, &id, YEAR).unwrap())
        .err()
        .unwrap();
    assert!(err.contains("Crimson Pro"), "{err}");
}

#[test]
fn edition_title_and_profile_override_the_project() {
    let inputs = sample(EditionKind::Paperback, |e| {
        e.title = Some("  The Ledger  ".into())
    });
    assert_eq!(inputs.title(), "The Ledger");
    assert_eq!(inputs.author(), "Mara Quill");
    let mut bare = inputs.clone();
    bare.edition.title = Some("   ".into());
    bare.profile = None;
    assert_eq!(bare.title(), "The Lantern Ledger");
    assert_eq!(bare.author(), "Mara Quill");
    bare.book.author = None;
    assert_eq!(bare.author(), "");
}

// ----------------------------------------------------------------------------
// Preview and file output
// ----------------------------------------------------------------------------

#[test]
fn previews_render_requested_pages_as_png() {
    let inputs = sample(EditionKind::Paperback, |_| {});
    let layout = lay_out_inputs(&inputs).unwrap();
    let pages = render_pngs(&layout.document, &[3, 999, 0], 0.5).unwrap();
    assert_eq!(pages.len(), 1, "out-of-range pages are skipped");
    assert_eq!(pages[0].page, 3);
    assert_eq!((pages[0].width_px, pages[0].height_px), (216, 324));
    assert!(pages[0].data_url.starts_with("data:image/png;base64,iVBOR"));
    let all = render_pngs(&layout.document, &[], 0.1).unwrap();
    assert_eq!(all.len(), layout.page_count);
}

/// Snapshot of the first chapter opener at 0.5 px/pt. Typst's renderer is
/// pure Rust, so the image is the same on every machine; a small tolerance
/// absorbs anti-aliasing differences. Regenerate with
/// `UPDATE_PRINT_SNAPSHOTS=1 cargo test print_tests::chapter_opener`.
#[test]
fn chapter_opener_matches_its_snapshot() {
    let inputs = sample(EditionKind::Paperback, |_| {});
    let layout = lay_out_inputs(&inputs).unwrap();
    let opener = (0..layout.page_count)
        .find(|&p| page_text(&layout.document, p).contains("Chapter"))
        .unwrap();
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(0.5),
        ..Default::default()
    };
    let pixmap = typst_render::render(&layout.document.pages()[opener], &options);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/publish/chapter-opener.png");
    if std::env::var_os("UPDATE_PRINT_SNAPSHOTS").is_some() || !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        pixmap.save_png(&path).unwrap();
    }
    let expected = tiny_skia_load(&path);
    assert_eq!(
        (expected.width(), expected.height()),
        (pixmap.width(), pixmap.height())
    );
    let differing = expected
        .data()
        .chunks(4)
        .zip(pixmap.data().chunks(4))
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 48))
        .count();
    let total = (pixmap.width() * pixmap.height()) as usize;
    assert!(
        differing * 200 < total,
        "{differing} of {total} pixels differ from {}",
        path.display()
    );
}

fn tiny_skia_load(path: &std::path::Path) -> tiny_skia::Pixmap {
    tiny_skia::Pixmap::load_png(path).unwrap()
}

#[test]
fn write_print_pdf_writes_the_file_and_reports() {
    let inputs = sample(EditionKind::Paperback, |_| {});
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.pdf");
    let report = write_print_pdf(&inputs, path.to_str().unwrap(), fixed_time()).unwrap();
    assert_eq!(report.trim_width_in, 6.0);
    assert!(!report.bleed);
    assert!(std::fs::read(&path).unwrap().len() > 1000);
    assert!(report.page_count > 0 && report.passes >= 1);
    let bad = write_print_pdf(&inputs, "/nonexistent-dir/x/book.pdf", fixed_time()).unwrap_err();
    assert!(bad.contains("Couldn't write"));
    assert!(now_datetime().year().is_some());
}

/// Writes sample PDFs for review: `ARNORA_SAMPLE_DIR=/some/dir cargo test
/// print_tests::write_samples -- --ignored`.
#[test]
#[ignore]
fn write_samples() {
    let dir = std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let mut runs = vec![];
    for (id, preset, _) in crate::db::publish::builtin_presets() {
        let slug = preset.to_lowercase();
        runs.push((
            format!("{slug}-kdp-paperback-6x9.pdf"),
            id,
            EditionKind::Paperback,
            false,
        ));
    }
    runs.push((
        "stargazer-ingram-6x9-bleed.pdf".to_string(),
        crate::db::publish::STARGAZER_PRESET_ID,
        EditionKind::Ingram,
        true,
    ));
    // The sample is too short for KDP hardcover (75 pages minimum), which
    // preflight blocks, so the second bleed run is IngramSpark.
    runs.push((
        "moonfish-ingram-6x9-bleed.pdf".to_string(),
        crate::db::publish::MOONFISH_PRESET_ID,
        EditionKind::Ingram,
        true,
    ));
    for (name, kind) in [
        (
            "stargazer-lulu-paperback-6x9.pdf",
            EditionKind::LuluPaperback,
        ),
        (
            "stargazer-lulu-hardcover-6x9.pdf",
            EditionKind::LuluHardcover,
        ),
        ("moonfish-bn-paperback-6x9.pdf", EditionKind::BnPaperback),
        ("moonfish-bn-hardcover-6x9.pdf", EditionKind::BnHardcover),
        ("bitterling-d2d-print-6x9.pdf", EditionKind::D2dPaperback),
    ] {
        let preset = match name.split('-').next() {
            Some("stargazer") => crate::db::publish::STARGAZER_PRESET_ID,
            Some("moonfish") => crate::db::publish::MOONFISH_PRESET_ID,
            _ => crate::db::publish::BITTERLING_PRESET_ID,
        };
        runs.push((name.to_string(), preset, kind, false));
    }
    runs.push((
        "bitterling-kdp-paperback-6x9-bleed.pdf".to_string(),
        crate::db::publish::BITTERLING_PRESET_ID,
        EditionKind::Paperback,
        true,
    ));
    for (name, preset_id, kind, bleed) in runs {
        let name = name.as_str();
        let inputs = sample(kind, |e| {
            e.settings.bleed = bleed;
            e.preset_id = Some(Uuid::parse_str(preset_id).unwrap());
        });
        let cover = crate::commands::publish::write_cover_spec(
            &inputs,
            dir.join(name.replace(".pdf", "-cover-spec.pdf"))
                .to_str()
                .unwrap(),
            now_datetime(),
        )
        .unwrap();
        println!("{}", cover.pdf_path);
        let report =
            write_print_pdf(&inputs, dir.join(name).to_str().unwrap(), now_datetime()).unwrap();
        println!("{name}: {report:?}");
        let layout = lay_out_inputs(&inputs).unwrap();
        for page in render_pngs(&layout.document, &[], 1.5).unwrap() {
            if page.page > 16 {
                break;
            }
            let b64 = page.data_url.trim_start_matches("data:image/png;base64,");
            let png = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap();
            std::fs::write(dir.join(format!("{name}-p{:02}.png", page.page)), png).unwrap();
        }
    }
}

// ----------------------------------------------------------------------------
// Preflight on real layouts
// ----------------------------------------------------------------------------

fn codes(inputs: &PrintInputs) -> Vec<&'static str> {
    let layout = lay_out_inputs(inputs).unwrap();
    preflight_for(&layout, inputs)
        .unwrap()
        .into_iter()
        .map(|i| i.code)
        .collect()
}

#[test]
fn black_and_white_platforms_pass_a_black_text_book() {
    // D2D Print prints grey only; the sample's design has no colour in it.
    let inputs = sample(EditionKind::D2dPaperback, |_| {});
    let layout = lay_out_inputs(&inputs).unwrap();
    let issues = preflight_for(&layout, &inputs).unwrap();
    assert!(!issues.iter().any(|i| i.code == "colour"), "{issues:?}");
}

#[test]
fn the_sample_passes_preflight_in_every_print_kind() {
    for kind in [EditionKind::Paperback, EditionKind::Ingram] {
        let inputs = sample(kind, |e| e.settings.bleed = kind == EditionKind::Ingram);
        let layout = lay_out_inputs(&inputs).unwrap();
        let issues = preflight_for(&layout, &inputs).unwrap();
        assert_eq!(preflight::error_count(&issues), 0, "{kind:?}: {issues:?}");
        // The report carries the warnings along.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.pdf");
        let report = write_print_pdf(&inputs, path.to_str().unwrap(), fixed_time()).unwrap();
        assert_eq!(report.preflight, issues);
    }
    // IngramSpark pads to a blank last page, and says so.
    assert!(codes(&sample(EditionKind::Ingram, |_| {})).contains(&"padded"));
}

#[test]
fn a_glyph_the_font_lacks_is_an_error() {
    let inputs = sample(EditionKind::Paperback, |e| {
        e.preset_id = Some(Uuid::parse_str(crate::db::publish::BITTERLING_PRESET_ID).unwrap());
        e.settings
            .preset_overrides
            .insert("scene_break_glyph".into(), serde_json::json!("\u{273F}"));
    });
    let layout = lay_out_inputs(&inputs).unwrap();
    let issues = preflight_for(&layout, &inputs).unwrap();
    let missing = issues
        .iter()
        .find(|i| i.code == "missing-glyph")
        .unwrap_or_else(|| panic!("{issues:?}"));
    assert_eq!(missing.severity, preflight::Severity::Error);
    assert!(missing.message.contains("\u{273F}") && missing.message.contains("Literata"));
    assert!(missing.page.is_some());
}

#[test]
fn scene_break_markers_name_the_scene_that_follows() {
    // The page review offers that scene's ornament flag as the fix.
    let inputs = sample(EditionKind::Paperback, |_| {});
    let layout = lay_out_inputs(&inputs).unwrap();
    let breaks: Vec<_> = preflight::markers(&layout)
        .into_iter()
        .filter(|m| m.kind() == "break")
        .collect();
    assert!(!breaks.is_empty());
    assert!(
        breaks.iter().any(|m| m.uuid("scene").is_some()),
        "no break names its scene"
    );
}

#[test]
fn a_chapter_heading_pushed_away_from_its_text_is_a_warning() {
    // A sink this deep leaves room for the heading but not its first line.
    let inputs = sample(EditionKind::Paperback, |e| {
        e.settings
            .preset_overrides
            .insert("chapter_sink_in".into(), serde_json::json!(6.6));
    });
    assert!(
        codes(&inputs).contains(&"heading-split"),
        "{:?}",
        codes(&inputs)
    );
}

#[test]
fn platform_rules_are_errors_and_settings_are_warnings() {
    // KDP hardcovers don't come in 5x8; IngramSpark needs an ISBN.
    let hc = codes(&sample(EditionKind::Hardcover, |e| {
        e.trim_size = Some("5x8".into())
    }));
    assert!(hc.contains(&"trim"), "{hc:?}");
    let ingram = codes(&sample(EditionKind::Ingram, |e| e.isbn = None));
    assert!(ingram.contains(&"isbn-missing"), "{ingram:?}");
    let typo = codes(&sample(EditionKind::Paperback, |e| {
        e.isbn = Some("978-1-23456-789-0".into())
    }));
    assert!(typo.contains(&"isbn-invalid"), "{typo:?}");
    let small = sample(EditionKind::Paperback, |e| {
        e.settings
            .preset_overrides
            .insert("body_size_pt".into(), serde_json::json!(9.0));
    });
    let layout = lay_out_inputs(&small).unwrap();
    let issues = preflight_for(&layout, &small).unwrap();
    let warn = issues.iter().find(|i| i.code == "small-body").unwrap();
    assert_eq!(warn.severity, preflight::Severity::Warning);
    assert!(!issues.iter().any(|i| i.code == "page-size"), "{issues:?}");
}

#[test]
fn the_cover_spec_follows_the_laid_out_page_count() {
    let inputs = sample(EditionKind::Paperback, |e| {
        e.paper = Some(crate::db::publish::Paper::Cream)
    });
    let layout = lay_out_inputs(&inputs).unwrap();
    let spec = super::super::cover_spec::for_layout(&layout, &inputs).unwrap();
    assert_eq!(spec.page_count, layout.page_count);
    assert_eq!(spec.paper, "cream");
    assert_eq!(spec.title, "The Lantern Ledger");
    assert_eq!(spec.isbn.as_deref(), Some("978-1-23456-789-7"));
    assert!((spec.spine_width_in - layout.page_count as f32 * 0.0025).abs() < 0.001);
}

#[test]
fn the_cover_spec_export_writes_both_files_and_flags_open_errors() {
    let dir = tempfile::tempdir().unwrap();
    let ok = sample(EditionKind::Paperback, |_| {});
    let report = crate::commands::publish::write_cover_spec(
        &ok,
        dir.path().join("ok.pdf").to_str().unwrap(),
        fixed_time(),
    )
    .unwrap();
    assert!(std::path::Path::new(&report.pdf_path).exists());
    let md = std::fs::read_to_string(&report.markdown_path).unwrap();
    assert!(!md.contains("Not final"), "{md}");
    // An IngramSpark edition without an ISBN still gets a sheet, marked.
    let open = sample(EditionKind::Ingram, |e| e.isbn = None);
    let report = crate::commands::publish::write_cover_spec(
        &open,
        dir.path().join("open").to_str().unwrap(),
        fixed_time(),
    )
    .unwrap();
    let md = std::fs::read_to_string(&report.markdown_path).unwrap();
    assert!(md.contains("1 preflight error"), "{md}");
}

// ----------------------------------------------------------------------------
// Large print, compact and poetry designs
// ----------------------------------------------------------------------------

/// Four short poems (fictional), typed the ways poets type them: soft line
/// breaks, one paragraph per line with an empty paragraph between stanzas,
/// soft-wrapped Markdown lines (U+2028), and a line long enough to wrap.
const POEMS: [(&str, &str); 4] = [
    (
        "Heron at Dusk",
        "<p>The heron stands where the river bends,<br>one grey thought on a stalk,<br>and waits.</p><p>The water keeps its counsel.<br>The reeds lean in to listen.</p>",
    ),
    (
        "Lantern Weather",
        "<p>Rain on the slate roof,</p><p>rain on the lantern glass,</p><p></p><p>and under it all</p><p>the kettle's small insistence.</p>",
    ),
    (
        "The Ferryman's Ledger",
        "<p>Each crossing a line in the book,\u{2028}each coin a full stop,\u{2028}each fog a page left blank.</p>",
    ),
    (
        "Long Field",
        "<p>We walked the long field until the hedges ran out of names and the evening came down to meet us like an old dog that has waited all afternoon by the gate,<br>and then we turned for home.</p>",
    ),
];

fn poetry_sample(preset_id: &str, adjust: impl FnOnce(&mut PresetSettings)) -> PrintInputs {
    poetry_book(preset_id, 1, adjust)
}

/// `rounds` copies of the poems (the later ones numbered), so a sample can
/// reach a platform's minimum page count.
fn poetry_book(
    preset_id: &str,
    rounds: usize,
    adjust: impl FnOnce(&mut PresetSettings),
) -> PrintInputs {
    let (conn, book_id) = setup();
    let mut pos = 0;
    for round in 0..rounds {
        for (title, html) in POEMS.iter() {
            let title = if round == 0 {
                title.to_string()
            } else {
                format!("{title} {}", round + 1)
            };
            let ch = add_chapter(&conn, book_id, &title, pos, false);
            add_scene(&conn, ch, 0, html);
            pos += 1;
        }
    }
    add_matter(&conn, book_id, MatterKind::Title, 0, "");
    add_matter(&conn, book_id, MatterKind::Contents, 1, "");
    let id = edition(&conn, book_id, EditionKind::Paperback, |e| {
        e.preset_id = Some(Uuid::parse_str(preset_id).unwrap());
    });
    let mut inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    adjust(&mut inputs.preset);
    inputs
}

fn verse_blocks(doc: &print_layout::PrintDoc) -> Vec<(usize, bool)> {
    doc.sections
        .iter()
        .flat_map(|s| match s {
            PrintSection::Chapter { blocks, .. } => blocks.clone(),
            _ => Vec::new(),
        })
        .filter_map(|b| match b {
            PrintBlock::Verse { lines, stanza } => Some((lines.len(), stanza)),
            _ => None,
        })
        .collect()
}

#[test]
fn poems_keep_their_lines_and_stanzas() {
    let inputs = poetry_sample(crate::db::publish::LYRETAIL_PRESET_ID, |_| {});
    let doc = print_layout::build_print_doc(&inputs, false);
    assert_eq!(
        verse_blocks(&doc),
        [
            // Soft line breaks: one paragraph per stanza.
            (3, false),
            (2, true),
            // One paragraph per line; the empty paragraph starts stanza two.
            (1, false),
            (1, false),
            (1, true),
            (1, false),
            // Soft-wrapped Markdown lines stay lines.
            (3, false),
            (2, false),
        ]
    );
    let layout = lay_out_inputs(&inputs).unwrap();
    let issues = preflight_for(&layout, &inputs).unwrap();
    // Four poems are far too few pages for KDP; that's the only error.
    assert!(
        issues
            .iter()
            .all(|i| i.severity == preflight::Severity::Warning || i.code == "page-count"),
        "{issues:?}"
    );
    let texts: Vec<String> = (0..layout.page_count)
        .map(|p| page_text(&layout.document, p))
        .collect();
    // One poem per page, and the contents list them by title.
    let heron = texts
        .iter()
        .position(|t| squash(t).contains("HeronatDusk") && !t.contains("Contents"))
        .unwrap();
    assert!(squash(&texts[heron]).contains("onegreythought"));
    assert!(texts
        .iter()
        .any(|t| t.contains("Contents") && squash(t).contains("LongField")));
    let pages_each = layout.page_count;

    // Prose presets still join the soft-wrapped lines into one paragraph.
    let prose = poetry_sample(crate::db::publish::STARGAZER_PRESET_ID, |_| {});
    let prose_doc = print_layout::build_print_doc(&prose, false);
    assert!(verse_blocks(&prose_doc).is_empty());
    assert!(print_layout::body_text(&prose_doc).contains("book, each coin"));

    // Run on: the poems share pages.
    let run_on = poetry_sample(crate::db::publish::LYRETAIL_PRESET_ID, |p| {
        p.run_on_chapters = true
    });
    let doc = print_layout::build_print_doc(&run_on, false);
    let flags: Vec<bool> = doc
        .sections
        .iter()
        .filter_map(|s| match s {
            PrintSection::Chapter { run_on, .. } => Some(*run_on),
            _ => None,
        })
        .collect();
    assert_eq!(flags, [false, true, true, true]);
    let layout = lay_out_inputs(&run_on).unwrap();
    assert!(
        layout.page_count < pages_each,
        "{} pages",
        layout.page_count
    );
}

#[test]
fn large_print_checks_its_type_size_and_compact_uses_tighter_margins() {
    use crate::db::publish::{MINNOW_PRESET_ID, SUNFISH_PRESET_ID};
    let large = sample(EditionKind::Paperback, |e| {
        e.preset_id = Some(Uuid::parse_str(SUNFISH_PRESET_ID).unwrap());
    });
    assert!(!codes(&large).contains(&"large-print-size"));
    let small = sample(EditionKind::Paperback, |e| {
        e.preset_id = Some(Uuid::parse_str(SUNFISH_PRESET_ID).unwrap());
        e.settings
            .preset_overrides
            .insert("body_size_pt".into(), serde_json::json!(14.0));
    });
    let layout = lay_out_inputs(&small).unwrap();
    let issues = preflight_for(&layout, &small).unwrap();
    let warn = issues
        .iter()
        .find(|i| i.code == "large-print-size")
        .unwrap_or_else(|| panic!("{issues:?}"));
    assert!(warn.message.contains("14pt") && warn.message.contains("16pt"));
    assert!(!issues.iter().any(|i| i.code == "small-body"));

    let compact = sample(EditionKind::Paperback, |e| {
        e.preset_id = Some(Uuid::parse_str(MINNOW_PRESET_ID).unwrap());
        e.trim_size = Some("5x8".into());
    });
    let layout = lay_out_inputs(&compact).unwrap();
    let platform =
        crate::commands::publish::platform::platform_for(EditionKind::Paperback).unwrap();
    let m = layout.doc.settings.margins_in;
    let roomy = platform.default_margins(layout.page_count, false);
    assert!(m.top < roomy.top && m.outside < roomy.outside && m.inside <= roomy.inside);
    assert!(platform
        .margin_warnings(&m, layout.page_count, false)
        .is_empty());
    let issues = preflight_for(&layout, &compact).unwrap();
    assert_eq!(preflight::error_count(&issues), 0, "{issues:?}");
}

#[test]
#[ignore = "writes sample PDFs and EPUBs; set ARNORA_SAMPLE_DIR"]
fn write_design_samples() {
    use crate::db::publish::{LYRETAIL_PRESET_ID, MINNOW_PRESET_ID, SUNFISH_PRESET_ID};
    let dir = std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let mut runs: Vec<(String, PrintInputs)> = vec![
        (
            "sunfish-large-print-6x9".into(),
            sample(EditionKind::Paperback, |e| {
                e.preset_id = Some(Uuid::parse_str(SUNFISH_PRESET_ID).unwrap());
            }),
        ),
        (
            "minnow-compact-5x8".into(),
            sample(EditionKind::Paperback, |e| {
                e.preset_id = Some(Uuid::parse_str(MINNOW_PRESET_ID).unwrap());
                e.trim_size = Some("5x8".into());
            }),
        ),
        (
            "lyretail-poetry-6x9".into(),
            poetry_book(LYRETAIL_PRESET_ID, 6, |_| {}),
        ),
        (
            "lyretail-poetry-run-on-6x9".into(),
            poetry_book(LYRETAIL_PRESET_ID, 18, |p| p.run_on_chapters = true),
        ),
    ];
    for (name, inputs) in runs.drain(..) {
        let report = write_print_pdf(
            &inputs,
            dir.join(format!("{name}.pdf")).to_str().unwrap(),
            now_datetime(),
        )
        .unwrap();
        println!(
            "{name}: {} pages, {:?}",
            report.page_count, report.preflight
        );
        let layout = lay_out_inputs(&inputs).unwrap();
        for page in render_pngs(&layout.document, &[], 1.5).unwrap() {
            if page.page > 12 {
                break;
            }
            let b64 = page.data_url.trim_start_matches("data:image/png;base64,");
            let png = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap();
            std::fs::write(dir.join(format!("{name}-p{:02}.png", page.page)), png).unwrap();
        }
        // The same book as an EPUB.
        let mut ebook = inputs.clone();
        ebook.edition.kind = EditionKind::Epub;
        let pkg = crate::commands::publish::epub::build_package(
            &ebook,
            crate::commands::publish::epub::Extras::default(),
            "2026-12-11T12:00:00Z",
        )
        .unwrap();
        crate::commands::publish::epub::write_epub(
            &pkg,
            dir.join(format!("{name}.epub")).to_str().unwrap(),
        )
        .unwrap();
    }
}

// ----------------------------------------------------------------------------
// Nonfiction: images, notes, subheadings, lists and quotes
// ----------------------------------------------------------------------------

/// A nonfiction chapter's HTML, with an image (`asset`) and two notes.
fn nonfiction_html(chapter: usize, asset: Uuid) -> String {
    format!(
        "<p>{p0}<arnora-note>Harbour records, volume {chapter}, page 12.</arnora-note> {p1}</p>\
<h3>What the ledgers show</h3><p>{p2}</p><p>{p3}<arnora-note>The figures are rounded.<arnora-np/>A second paragraph explains the rounding.</arnora-note></p>\
<figure><img src=\"asset:{asset}\" alt=\"A chart of tonnage by year\"/><figcaption>Figure {chapter}. Tonnage landed at the harbour, by year.</figcaption></figure>\
<h4>A closer look</h4><ul><li><p>Salt, by the barrel.</p></li><li><p>Timber, by the load.</p></li></ul>\
<ol><li><p>First, count the barrels.</p></li><li><p>Then weigh a sample.</p></li></ol>\
<blockquote><p>{p4}</p></blockquote><p>{p5}</p><p>{p6}</p><p>{p7}</p>",
        p0 = PROSE[0],
        p1 = PROSE[1],
        p2 = PROSE[4],
        p3 = PROSE[5],
        p4 = PROSE[3],
        p5 = PROSE[6],
        p6 = PROSE[7],
        p7 = PROSE[2],
    )
}

/// A nonfiction book of `chapters` chapters, each with one image of
/// `image_px` (width, height) in `rgb`.
fn nonfiction_book(
    kind: EditionKind,
    chapters: usize,
    image_px: (u32, u32),
    rgb: (u8, u8, u8),
    adjust: impl FnOnce(&mut PresetSettings),
) -> PrintInputs {
    let (conn, book_id) = setup();
    let image = crate::db::ImportedImage::new(
        "chart.png",
        crate::test_images::png(image_px.0, image_px.1, rgb),
    )
    .unwrap();
    crate::db::sync_assets(&conn, &book_id, std::slice::from_ref(&image)).unwrap();
    for c in 0..chapters {
        let ch = add_chapter(
            &conn,
            book_id,
            &format!("The Harbour Trade {}", c + 1),
            c as i32,
            false,
        );
        add_scene(&conn, ch, 0, &nonfiction_html(c + 1, image.id));
    }
    add_matter(&conn, book_id, MatterKind::Title, 0, "");
    add_matter(&conn, book_id, MatterKind::Contents, 1, "");
    let id = edition(&conn, book_id, kind, |e| {
        e.preset_id = Some(Uuid::parse_str(crate::db::publish::GRAYLING_PRESET_ID).unwrap());
    });
    let mut inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    adjust(&mut inputs.preset);
    inputs
}

fn chapter_blocks(doc: &print_layout::PrintDoc, n: usize) -> Vec<PrintBlock> {
    doc.sections
        .iter()
        .filter_map(|s| match s {
            PrintSection::Chapter { blocks, .. } => Some(blocks.clone()),
            _ => None,
        })
        .nth(n)
        .unwrap()
}

fn note_numbers(blocks: &[PrintBlock]) -> Vec<u32> {
    let mut out = Vec::new();
    for b in blocks {
        if let PrintBlock::P { runs, words, .. } = b {
            for r in runs.iter().chain(words.iter().flatten()) {
                if let Some(note) = &r.note {
                    out.push(note.n);
                }
            }
        }
    }
    out
}

#[test]
fn nonfiction_lays_out_with_images_footnotes_and_subheadings() {
    let inputs = nonfiction_book(
        EditionKind::Paperback,
        12,
        (1600, 900),
        (60, 60, 60),
        |_| {},
    );
    let doc = print_layout::build_print_doc(&inputs, false);
    // Notes restart in each chapter, and footnotes leave no Notes block.
    for n in 0..2 {
        let blocks = chapter_blocks(&doc, n);
        assert_eq!(note_numbers(&blocks), [1, 2]);
        assert!(!blocks.iter().any(|b| matches!(b, PrintBlock::Notes { .. })));
        assert!(blocks
            .iter()
            .any(|b| matches!(b, PrintBlock::H { level: 3, .. })));
        assert!(blocks
            .iter()
            .any(|b| matches!(b, PrintBlock::H { level: 4, .. })));
        assert!(blocks.iter().any(
            |b| matches!(b, PrintBlock::Image { caption, alt, .. } if !caption.is_empty() && alt.contains("tonnage"))
        ));
    }
    assert_eq!(doc.files.len(), 1, "one image file, used in every chapter");
    assert!(print_layout::body_text(&doc).contains("Tonnage landed at the harbour"));

    let layout = lay_out_inputs(&inputs).unwrap();
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
    let issues = preflight_for(&layout, &inputs).unwrap();
    assert_eq!(preflight::error_count(&issues), 0, "{issues:?}");
    assert!(
        !issues
            .iter()
            .any(|i| i.code.starts_with("image") || i.code == "colour-image"),
        "{issues:?}"
    );
    let images = preflight::placed_images(&layout);
    assert_eq!(images.len(), 12);
    assert!(
        images.iter().all(|i| i.ppi >= 300.0 && !i.colour),
        "{images:?}"
    );
    // The footnote text is on the page with its reference.
    let texts: Vec<String> = (0..layout.page_count)
        .map(|p| squash(&page_text(&layout.document, p)))
        .collect();
    let page = texts
        .iter()
        .position(|t| t.contains("Harbourrecords,volume1,page12."))
        .unwrap_or_else(|| panic!("footnote not found"));
    assert!(
        texts[page].contains("Thelampinthebakery"),
        "{}",
        texts[page]
    );
}

#[test]
fn endnotes_gather_after_each_chapter() {
    let inputs = nonfiction_book(EditionKind::Paperback, 8, (1600, 900), (60, 60, 60), |p| {
        p.notes = crate::db::publish::NoteStyle::Endnotes
    });
    let doc = print_layout::build_print_doc(&inputs, false);
    let blocks = chapter_blocks(&doc, 0);
    let Some(PrintBlock::Notes { notes }) = blocks.last() else {
        panic!("expected the chapter's notes last");
    };
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[1].paragraphs.len(), 2);
    let layout = lay_out_inputs(&inputs).unwrap();
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
    let all: String = (0..layout.page_count)
        .map(|p| squash(&page_text(&layout.document, p)))
        .collect();
    assert!(
        all.contains("Notes1.Harbourrecords,volume1,page12."),
        "endnotes are printed"
    );
}

#[test]
fn image_checks_find_low_resolution_and_colour() {
    // A small image stretched across the measure.
    let soft = nonfiction_book(EditionKind::Paperback, 8, (400, 240), (60, 60, 60), |_| {});
    let issues = preflight_for(&lay_out_inputs(&soft).unwrap(), &soft).unwrap();
    let warning = issues
        .iter()
        .find(|i| i.code == "image-resolution")
        .unwrap_or_else(|| panic!("{issues:?}"));
    assert!(warning.page.is_some() && warning.at.is_some());
    assert!(warning.message.contains("ppi"));

    // Colour in a black-and-white edition, but not in a colour one.
    let colour_bw = nonfiction_book(
        EditionKind::D2dPaperback,
        8,
        (1600, 900),
        (200, 40, 40),
        |_| {},
    );
    let issues = preflight_for(&lay_out_inputs(&colour_bw).unwrap(), &colour_bw).unwrap();
    assert!(
        issues.iter().any(|i| i.code == "colour-image"),
        "{issues:?}"
    );
    let colour = nonfiction_book(
        EditionKind::Paperback,
        8,
        (1600, 900),
        (200, 40, 40),
        |_| {},
    );
    let issues = preflight_for(&lay_out_inputs(&colour).unwrap(), &colour).unwrap();
    assert!(
        !issues.iter().any(|i| i.code == "colour-image"),
        "{issues:?}"
    );
}

#[test]
fn the_ebook_links_notes_and_carries_the_images() {
    let mut inputs = nonfiction_book(EditionKind::Paperback, 2, (1600, 900), (60, 60, 60), |_| {});
    inputs.edition.kind = EditionKind::Epub;
    let pkg = crate::commands::publish::epub::build_package(
        &inputs,
        crate::commands::publish::epub::Extras::default(),
        "2026-12-11T12:00:00Z",
    )
    .unwrap();
    let chapter = pkg.docs.iter().find(|d| d.id == "chapter-001").unwrap();
    let body = &chapter.body;
    assert!(body.contains("<sup><a class=\"noteref\" epub:type=\"noteref\" role=\"doc-noteref\" id=\"r1\" href=\"#n1\">1</a></sup>"), "{body}");
    assert!(
        body.contains("<section class=\"endnotes\" epub:type=\"endnotes\" role=\"doc-endnotes\">")
    );
    assert!(body.contains("<li id=\"n2\" epub:type=\"endnote\"><p>The figures are rounded.</p><p>A second paragraph explains the rounding. <a class=\"backlink\" href=\"#r2\""), "{body}");
    assert!(
        body.contains("<h2>What the ledgers show</h2>") && body.contains("<h3>A closer look</h3>")
    );
    let image = pkg.assets.iter().find(|a| a.id == "img-1").unwrap();
    assert_eq!(image.media_type, "image/png");
    assert!(body.contains(&format!(
        "<img src=\"{}\" alt=\"A chart of tonnage by year\"/>",
        image.href
    )));
    assert!(
        body.contains("<figcaption>Figure 1. Tonnage landed at the harbour, by year.</figcaption>")
    );
    assert!(pkg
        .opf
        .contains(&format!("href=\"{}\" media-type=\"image/png\"", image.href)));
    assert_eq!(
        pkg.assets
            .iter()
            .filter(|a| a.id.starts_with("img-"))
            .count(),
        1
    );
}

#[test]
#[ignore = "writes sample PDFs and EPUBs; set ARNORA_SAMPLE_DIR"]
fn write_nonfiction_samples() {
    let dir = std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let runs = [
        (
            "grayling-footnotes-6x9",
            nonfiction_book(
                EditionKind::Paperback,
                12,
                (1600, 900),
                (60, 60, 60),
                |_| {},
            ),
        ),
        (
            "grayling-endnotes-6x9",
            nonfiction_book(EditionKind::Paperback, 12, (1600, 900), (60, 60, 60), |p| {
                p.notes = crate::db::publish::NoteStyle::Endnotes
            }),
        ),
    ];
    for (name, inputs) in runs {
        let report = write_print_pdf(
            &inputs,
            dir.join(format!("{name}.pdf")).to_str().unwrap(),
            now_datetime(),
        )
        .unwrap();
        println!(
            "{name}: {} pages, {:?}",
            report.page_count, report.preflight
        );
        let layout = lay_out_inputs(&inputs).unwrap();
        for page in render_pngs(&layout.document, &[], 1.5).unwrap() {
            if page.page > 10 {
                break;
            }
            let b64 = page.data_url.trim_start_matches("data:image/png;base64,");
            let png = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap();
            std::fs::write(dir.join(format!("{name}-p{:02}.png", page.page)), png).unwrap();
        }
        let mut ebook = inputs.clone();
        ebook.edition.kind = EditionKind::Epub;
        let pkg = crate::commands::publish::epub::build_package(
            &ebook,
            crate::commands::publish::epub::Extras::default(),
            "2026-12-11T12:00:00Z",
        )
        .unwrap();
        crate::commands::publish::epub::write_epub(
            &pkg,
            dir.join(format!("{name}.epub")).to_str().unwrap(),
        )
        .unwrap();
    }
}

#[test]
#[ignore = "writes sample files; run with ARNORA_SAMPLE_DIR=dir"]
fn write_series_samples() {
    use crate::commands::publish::series::{save_series_in, set_book_series_in};
    use crate::db::publish::{AlsoByEntry, BookSeries, Series, SeriesBook};
    let dir = std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let (conn, book_id) = setup();
    seed_book(&conn, book_id, 8, 2, 6);
    let pen = seed_profile(&conn);
    let mut profile = crate::db::publish::get_pen_name_profile(&conn, &pen)
        .unwrap()
        .unwrap();
    profile.also_by = vec![AlsoByEntry {
        title: "The Quiet Orchard".into(),
        ..Default::default()
    }];
    crate::db::publish::update_pen_name_profile(&conn, &profile).unwrap();
    let mut series = Series::new("The Lantern Ledger".into());
    series.pen_name_profile_id = Some(pen);
    series.newsletter_html =
        Some("<p>Ledger readers hear first when the next book is ready.</p>".into());
    let entry = |title: &str, n: &str| SeriesBook {
        title: title.into(),
        number: Some(n.into()),
        url: Some(format!("https://store.example/{n}")),
        ..Default::default()
    };
    series.books = vec![
        entry("Harbour Lamps", "1"),
        entry("Second Light", "3"),
        entry("A Lamp Between", "1.5"),
    ];
    save_series_in(&conn, series.clone()).unwrap();
    set_book_series_in(
        &conn,
        &BookSeries {
            series_id: Some(series.id),
            series_number: Some("2".into()),
        },
    )
    .unwrap();
    add_matter(&conn, book_id, MatterKind::AlsoBy, 0, "");
    add_matter(&conn, book_id, MatterKind::Title, 1, "");
    add_matter(&conn, book_id, MatterKind::AlsoInSeries, 2, "");
    add_matter(&conn, book_id, MatterKind::Newsletter, 3, "");
    let id = edition(&conn, book_id, EditionKind::Paperback, |e| {
        e.pen_name_profile_id = Some(pen);
    });
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let report = write_print_pdf(
        &inputs,
        dir.join("series-6x9.pdf").to_str().unwrap(),
        now_datetime(),
    )
    .unwrap();
    println!("series-6x9: {} pages", report.page_count);
    let layout = lay_out_inputs(&inputs).unwrap();
    let pages = render_pngs(&layout.document, &[], 1.5).unwrap();
    let total = pages.len();
    for page in pages {
        if page.page > 4 && page.page + 4 <= total {
            continue;
        }
        let b64 = page.data_url.trim_start_matches("data:image/png;base64,");
        let png = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        std::fs::write(dir.join(format!("series-6x9-p{:02}.png", page.page)), png).unwrap();
    }
    let mut ebook = inputs.clone();
    ebook.edition.kind = EditionKind::Epub;
    let pkg = crate::commands::publish::epub::build_package(
        &ebook,
        crate::commands::publish::epub::Extras::default(),
        "2026-12-11T12:00:00Z",
    )
    .unwrap();
    crate::commands::publish::epub::write_epub(&pkg, dir.join("series.epub").to_str().unwrap())
        .unwrap();
}

/// Each text run on a page with its baseline (y, in pt from the top).
fn text_lines(frame: &Frame, dy: f64, out: &mut Vec<(f64, String)>) {
    for (pos, item) in frame.items() {
        match item {
            FrameItem::Group(group) => text_lines(
                &group.frame,
                dy + pos.y.to_pt() + group.transform.ty.to_pt(),
                out,
            ),
            FrameItem::Text(text) => out.push((dy + pos.y.to_pt(), text.text.to_string())),
            _ => {}
        }
    }
}

fn baseline_of(lines: &[(f64, String)], needle: &str) -> f64 {
    lines
        .iter()
        .find(|(_, t)| t.contains(needle))
        .unwrap_or_else(|| panic!("no {needle:?} in {lines:?}"))
        .0
}

#[test]
fn a_short_opening_paragraph_leaves_no_gap_under_the_drop_cap() {
    let (conn, book_id) = setup();
    let one = "<p>The river was the problem.</p><p>Or, more precisely, the river was where the problem was.</p>";
    let two = "<p>The hay barn was dark and warm and smelled of straw, which is a smell made of other smells.</p><p>Plainly the best room she had been in.</p>";
    let long = format!("<p>{}</p><p>Afterwards the kettle sang.</p>", PROSE[1]);
    for (pos, (title, html)) in [("One", one), ("Two", two), ("Three", long.as_str())]
        .into_iter()
        .enumerate()
    {
        let ch = add_chapter(&conn, book_id, title, pos as i32, false);
        add_scene(&conn, ch, 0, html);
    }
    let id = edition(&conn, book_id, EditionKind::Paperback, |e| {
        e.preset_id = Some(Uuid::parse_str(crate::db::publish::STARGAZER_PRESET_ID).unwrap());
    });
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let pitch = inputs.preset.leading_pt.max(inputs.preset.body_size_pt) as f64;
    let layout = lay_out_inputs(&inputs).unwrap();
    let doc = &layout.document;
    let page_with = |needle: &str| {
        (0..layout.page_count)
            .find(|&p| squash(&page_text(doc, p)).contains(needle))
            .unwrap()
    };
    let lines_on = |page: usize| {
        let mut lines = vec![];
        text_lines(&doc.pages()[page].frame, 0.0, &mut lines);
        lines
    };
    // One line: the next paragraph starts on the very next line, beside the
    // two-line initial, so the cap never leaves a blank line under the opener.
    let lines = lines_on(page_with("problem."));
    let gap = baseline_of(&lines, "Or,") - baseline_of(&lines, "problem.");
    assert!(
        gap < pitch * 1.5,
        "one-line opener: {gap}pt for a {pitch}pt line"
    );
    // Two lines: the opener fills the cap's two lines and the next paragraph follows.
    let lines = lines_on(page_with("Plainly"));
    let gap = baseline_of(&lines, "Plainly") - baseline_of(&lines, "barn");
    assert!(
        gap < pitch * 2.5,
        "two-line opener: {gap}pt for a {pitch}pt line"
    );
    // A long paragraph runs on past the cap as usual.
    let lines = lines_on(page_with("Afterwards"));
    let gap = baseline_of(&lines, "Afterwards") - baseline_of(&lines, "meant");
    assert!(
        gap > pitch * 3.5,
        "long opener: {gap}pt for a {pitch}pt line"
    );
}
