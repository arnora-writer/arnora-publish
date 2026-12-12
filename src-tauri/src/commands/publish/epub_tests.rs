use super::*;
use crate::commands::publish::{build_epub_package, create_edition_in, epub_preflight};
use crate::db::publish::{
    insert_matter_item, insert_pen_name_profile, update_edition, AlsoByEntry, Edition, EditionKind,
    MatterItem, PenNameProfile, MOONFISH_PRESET_ID,
};
use crate::db::{initialize_schema, insert_chapter, insert_scene};
use crate::db::{Chapter, Scene};
use rusqlite::{params, Connection};
use std::io::Read;
use uuid::Uuid;

// ----------------------------------------------------------------------------
// Fixture
// ----------------------------------------------------------------------------

const MODIFIED: &str = "2026-12-08T12:00:00Z";
const YEAR: i32 = 2026;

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

fn add_scene(conn: &Connection, chapter_id: Uuid, pos: i32, prose: &str) {
    let scene = Scene::new(chapter_id, format!("Scene {pos}"), pos).with_html(prose);
    insert_scene(conn, &scene).unwrap();
}

fn add_matter(conn: &Connection, book_id: Uuid, kind: MatterKind, pos: i32, html: &str) {
    let mut item = MatterItem::new(book_id, kind, kind.default_placement(), pos);
    item.content_html = html.into();
    insert_matter_item(conn, &item).unwrap();
}

const PROSE: &str = "<p>\"The lamp had been lit before dawn,\" she said, and Wren watched the flour drift through its light.</p><p>She had not meant to stay & <em>certainly</em> not to <strong>ask</strong> <u>twice</u>.</p><p>***</p><p>Outside, the first cart rattled <s>over</s> the cobbles.</p><blockquote><p>One feather, one song.</p></blockquote><ul><li><p>bread</p></li><li><p>butter</p></li></ul><h2>Later</h2><p>The kettle muttered<br>on the stove.</p>";

fn seed(conn: &Connection, book_id: Uuid) {
    add_chapter(conn, book_id, "Part One: The River", 0, true);
    let c1 = add_chapter(conn, book_id, "Chapter 1", 1, false);
    add_scene(conn, c1, 0, PROSE);
    add_scene(conn, c1, 1, "<p>A second scene <em>begins</em> here.</p>");
    let c2 = add_chapter(conn, book_id, "The Baker's Question", 2, false);
    add_scene(conn, c2, 0, PROSE);
    add_chapter(conn, book_id, "Part Two: The Sea", 3, true);
    let c3 = add_chapter(conn, book_id, "Chapter 3", 4, false);
    add_scene(conn, c3, 0, "<p>The sea was <em>loud</em> & grey.</p>");

    add_matter(conn, book_id, MatterKind::HalfTitle, 0, "");
    add_matter(conn, book_id, MatterKind::Title, 1, "");
    add_matter(conn, book_id, MatterKind::Copyright, 2, "");
    add_matter(
        conn,
        book_id,
        MatterKind::Dedication,
        3,
        "<p>For my grandmother.</p>",
    );
    add_matter(
        conn,
        book_id,
        MatterKind::Epigraph,
        4,
        "<p>Rivers keep better accounts than banks.</p>",
    );
    add_matter(conn, book_id, MatterKind::Contents, 5, "");
    add_matter(
        conn,
        book_id,
        MatterKind::Acknowledgments,
        0,
        "<p>Thanks to the lanterns.</p>",
    );
    add_matter(conn, book_id, MatterKind::AboutAuthor, 1, "");
    add_matter(conn, book_id, MatterKind::Newsletter, 2, "");
    let mut also = MatterItem::new(book_id, MatterKind::AlsoBy, Placement::Back, 3);
    also.content_html = String::new();
    insert_matter_item(conn, &also).unwrap();
}

fn profile(conn: &Connection) -> Uuid {
    let mut p = PenNameProfile::new("Mara Quill".into());
    p.imprint = Some("Northlight Books".into());
    p.newsletter_url = Some("mara.example/news".into());
    p.also_by = vec![
        AlsoByEntry {
            title: "The Glass Orchard".into(),
            series: Some("Orchard, Book One".into()),
            url: Some("https://books.example/sword".into()),
        },
        AlsoByEntry {
            title: "A Lamp Left Burning".into(),
            series: None,
            url: Some("javascript:alert(1)".into()),
        },
    ];
    p.bio_html = Some("<p>Mara writes cozy fantasy.</p>".into());
    insert_pen_name_profile(conn, &p).unwrap();
    p.id
}

fn epub_edition(conn: &Connection, book_id: Uuid, adjust: impl FnOnce(&mut Edition)) -> Uuid {
    let mut e = create_edition_in(conn, &book_id, "Ebook", EditionKind::Epub).unwrap();
    adjust(&mut e);
    update_edition(conn, &e).unwrap();
    e.id
}

fn sample_inputs(adjust: impl FnOnce(&mut Edition)) -> PrintInputs {
    let (conn, book_id) = setup();
    seed(&conn, book_id);
    let profile = profile(&conn);
    let id = epub_edition(&conn, book_id, |e| {
        e.pen_name_profile_id = Some(profile);
        e.subtitle = Some("A Northlight Tale".into());
        e.isbn = Some("978-1-23456-789-7".into());
        e.series_name = Some("The Ledger".into());
        e.series_number = Some("2".into());
        e.settings.ebook.description = Some("A baker, a river & a debt.".into());
        e.settings.ebook.subjects = vec!["FICTION / Fantasy / Cozy".into(), " ".into()];
        adjust(e);
    });
    gather_inputs(&conn, &id, YEAR).unwrap()
}

fn sample(adjust: impl FnOnce(&mut Edition)) -> EpubPackage {
    build_epub_package(&sample_inputs(adjust), MODIFIED).unwrap()
}

fn doc<'a>(pkg: &'a EpubPackage, id: &str) -> &'a Doc {
    pkg.docs
        .iter()
        .find(|d| d.id == id)
        .unwrap_or_else(|| panic!("no {id} in {:?}", ids(pkg)))
}

fn ids(pkg: &EpubPackage) -> Vec<&str> {
    pkg.docs.iter().map(|d| d.id.as_str()).collect()
}

/// Parse XML to the end; fails on any well-formedness error.
fn assert_well_formed(name: &str, xml: &str) {
    let mut reader = quick_xml::Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(e) => panic!("{name} is not well-formed: {e}\n{xml}"),
        }
    }
}

fn unzip(bytes: &[u8]) -> Vec<(String, Vec<u8>, zip::CompressionMethod)> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|i| {
            let mut f = archive.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            (f.name().unwrap().to_string(), data, f.compression())
        })
        .collect()
}

fn tiny_png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0]);
    b
}

fn tiny_jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8];
    // APP0 segment, 16 bytes long
    b.extend([0xFF, 0xE0, 0x00, 0x10]);
    b.extend(b"JFIF\0\x01\x01\x00\x00\x01\x00\x01\x00\x00");
    // Fill byte before the marker, as some encoders write
    b.push(0xFF);
    // SOF0
    b.extend([0xFF, 0xC0, 0x00, 0x11, 0x08]);
    b.extend(h.to_be_bytes());
    b.extend(w.to_be_bytes());
    b.extend([0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01]);
    b
}

// ----------------------------------------------------------------------------
// Structure
// ----------------------------------------------------------------------------

#[test]
fn documents_follow_reading_order_without_a_half_title() {
    let pkg = sample(|_| {});
    assert_eq!(
        ids(&pkg),
        [
            "front-01",
            "front-02",
            "front-03",
            "front-04",
            "front-05",
            "part-01",
            "chapter-001",
            "chapter-002",
            "part-02",
            "chapter-003",
            "back-01",
            "back-02",
            "back-03",
            "back-04"
        ]
    );
    let titles: Vec<&str> = pkg.docs.iter().map(|d| d.title.as_str()).collect();
    assert_eq!(
        &titles[..5],
        [
            "Title Page",
            "Copyright",
            "Dedication",
            "Epigraph",
            "Contents"
        ]
    );
    assert_eq!(doc(&pkg, "chapter-001").title, "Chapter One");
    assert_eq!(
        doc(&pkg, "chapter-002").title,
        "Chapter Two: The Baker\u{2019}s Question"
    );
    assert!(pkg
        .docs
        .iter()
        .all(|d| ["frontmatter", "bodymatter", "backmatter"].contains(&d.matter)));
    assert_eq!(doc(&pkg, "back-01").matter, "backmatter");
}

#[test]
fn matter_and_chapters_carry_epub_semantics() {
    let pkg = sample(|_| {});
    let body = |id: &str| doc(&pkg, id).body.clone();
    assert!(body("front-01").contains("epub:type=\"titlepage\""));
    assert!(body("front-01").contains("A Northlight Tale"));
    assert!(body("front-01").contains("<p class=\"imprint\">Northlight Books</p>"));
    assert!(body("front-02").contains("epub:type=\"copyright-page\""));
    assert!(body("front-02").contains("ISBN 978-1-23456-789-7"));
    assert!(body("front-03").contains("epub:type=\"dedication\" role=\"doc-dedication\""));
    assert!(body("front-04").contains("epub:type=\"epigraph\""));
    assert!(body("front-05").contains("epub:type=\"toc\""));
    assert!(body("part-01").contains("epub:type=\"part\""));
    assert!(body("chapter-001").contains("epub:type=\"chapter\" role=\"doc-chapter\""));
    assert!(body("back-01").contains("epub:type=\"acknowledgments\""));
    assert!(body("back-02").contains("Mara writes cozy fantasy."));
}

#[test]
fn the_inline_contents_page_links_every_heading() {
    let pkg = sample(|_| {});
    let contents = &doc(&pkg, "front-05").body;
    assert!(!contents.contains(CONTENTS_SLOT));
    for href in ["part-01.xhtml", "chapter-001.xhtml", "chapter-003.xhtml"] {
        assert!(contents.contains(&format!("href=\"{href}\"")), "{href}");
    }
    assert!(contents.contains("<li class=\"part\">"));
    // Title page, copyright, dedication and epigraph stay out of the TOC.
    assert!(!contents.contains("front-02.xhtml"));
    assert!(contents.contains("back-01.xhtml"));
}

#[test]
fn chapters_nest_under_parts_in_nav_and_ncx() {
    let pkg = sample(|_| {});
    assert!(pkg.nav.contains("epub:type=\"toc\""));
    let part = pkg.nav.find("part-01.xhtml").unwrap();
    let nested = pkg.nav[part..].find("<ol>").unwrap() + part;
    let ch = pkg.nav.find("chapter-001.xhtml").unwrap();
    assert!(nested < ch, "chapter one sits in part one's list");
    // Two parts, three chapters, and the three back-matter pages with
    // headings (the newsletter page has none).
    assert_eq!(pkg.ncx.matches("<navPoint ").count(), 8);
    assert_eq!(pkg.ncx.matches("</navPoint>").count(), 8);
    assert!(pkg.ncx.contains("urn:isbn:9781234567897"));
}

#[test]
fn landmarks_point_at_contents_and_the_first_body_page() {
    let pkg = sample(|_| {});
    let kinds: Vec<(&str, &str)> = pkg
        .landmarks
        .iter()
        .map(|l| (l.kind, l.href.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [("toc", "front-05.xhtml"), ("bodymatter", "part-01.xhtml")]
    );
    assert!(pkg.nav.contains("epub:type=\"landmarks\""));
    assert!(pkg.nav.contains("hidden=\"\""));
    // With an inline contents page, the nav stays out of the spine.
    assert!(!pkg.opf.contains("<itemref idref=\"nav\"/>"));
}

#[test]
fn without_a_contents_page_the_nav_document_stands_in() {
    let (conn, book_id) = setup();
    let c = add_chapter(&conn, book_id, "Chapter 1", 0, false);
    add_scene(&conn, c, 0, "<p>Only text.</p>");
    let id = epub_edition(&conn, book_id, |_| {});
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let pkg = build_epub_package(&inputs, MODIFIED).unwrap();
    assert_eq!(ids(&pkg), ["chapter-001"]);
    assert_eq!(pkg.landmarks[0].href, "nav.xhtml#toc");
    let nav = pkg.opf.find("<itemref idref=\"nav\"/>").unwrap();
    let first = pkg.opf.find("<itemref idref=\"chapter-001\"/>").unwrap();
    assert!(nav < first);
    // No profile: the author comes from the book.
    assert!(pkg
        .opf
        .contains("<dc:creator id=\"creator\">Mara Quill</dc:creator>"));
    assert!(pkg.opf.contains(&format!(
        "<dc:identifier id=\"pub-id\">urn:uuid:{id}</dc:identifier>"
    )));
}

#[test]
fn a_book_with_no_chapters_has_nothing_to_export() {
    let (conn, book_id) = setup();
    let id = epub_edition(&conn, book_id, |_| {});
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let err = build_epub_package(&inputs, MODIFIED).unwrap_err();
    assert!(err.contains("no chapters"), "{err}");
}

#[test]
fn print_editions_are_refused() {
    let (conn, book_id) = setup();
    let e = create_edition_in(&conn, &book_id, "Paperback", EditionKind::Paperback).unwrap();
    let err = gather_inputs(&conn, &e.id, YEAR).unwrap_err();
    assert!(err.contains("print edition"), "{err}");
    let err = gather_inputs(&conn, &Uuid::new_v4(), YEAR).unwrap_err();
    assert!(err.contains("Edition not found"), "{err}");
}

// ----------------------------------------------------------------------------
// Text
// ----------------------------------------------------------------------------

#[test]
fn prose_becomes_escaped_xhtml_with_styles() {
    let pkg = sample(|_| {});
    let body = &doc(&pkg, "chapter-001").body;
    assert!(body.contains("&amp; <em>certainly</em>"), "{body}");
    assert!(body.contains("<strong>ask</strong>"));
    assert!(body.contains("<span class=\"u\">twice</span>"));
    // The word space before a struck word stays outside the tag.
    assert!(body.contains("rattled <s>over</s>"));
    assert!(body.contains("<blockquote>"));
    assert!(body.contains("<ul>\n<li><p class=\"noindent\">bread</p>"));
    assert!(body.contains("<h2>Later</h2>"));
    assert!(body.contains("muttered<br/>on the stove"));
    // Smart quotes from the IR.
    assert!(body.contains("\u{201C}"));
    assert!(!body.contains("&quot;The"));
}

#[test]
fn openers_get_small_caps_and_drop_caps_degrade_to_text() {
    let pkg = sample(|e| {
        e.settings
            .preset_overrides
            .insert("drop_cap".into(), serde_json::Value::Bool(true));
    });
    let body = &doc(&pkg, "chapter-001").body;
    assert!(
        body.contains("<p class=\"noindent opener\"><span class=\"dropcap\">\u{201C}T</span>"),
        "{body}"
    );
    assert!(
        body.contains("<span class=\"sc\">he lamp had been</span> lit"),
        "{body}"
    );
    assert!(pkg.css.contains(".dropcap {\n  float: left;"));
}

#[test]
fn scene_breaks_use_an_ornament_image_with_alt_text() {
    let pkg = sample(|_| {});
    let ornament = pkg.assets.iter().find(|a| a.id == "ornament").unwrap();
    assert_eq!(
        sniff_image(&ornament.bytes).unwrap().media_type,
        "image/png"
    );
    let body = &doc(&pkg, "chapter-001").body;
    assert!(body.contains(
        "<div class=\"scene-break\"><img class=\"ornament\" src=\"images/ornament.png\" alt=\"Scene break\"/></div>"
    ));
    assert!(pkg.opf.contains("alternativeText"));
    assert!(pkg
        .opf
        .contains("<meta property=\"schema:accessMode\">visual</meta>"));
}

#[test]
fn ascii_glyphs_stay_text() {
    let pkg = sample(|e| {
        e.preset_id = Some(Uuid::parse_str(MOONFISH_PRESET_ID).unwrap());
        e.settings.preset_overrides.insert(
            "scene_break_glyph".into(),
            serde_json::Value::String("* * *".into()),
        );
    });
    assert!(pkg.assets.iter().all(|a| a.id != "ornament"));
    let body = &doc(&pkg, "chapter-001").body;
    assert!(body.contains(
        "<p class=\"scene-break\" role=\"separator\" aria-label=\"Scene break\">* * *</p>"
    ));
    assert!(!pkg.opf.contains("alternativeText"));
}

#[test]
fn glyph_choice() {
    assert!(!glyph_needs_image("* * *"));
    assert!(!glyph_needs_image("\u{2014}"));
    assert!(!glyph_needs_image("#"));
    assert!(glyph_needs_image("\u{2766}"));
    assert!(glyph_needs_image("\u{273F}"));
    let mut warnings = Vec::new();
    let preset = PresetSettings {
        scene_break_glyph: "\u{1F600}".into(),
        ..PresetSettings::default()
    };
    // Not in any bundled font: still a PNG or a warning, never a failure.
    let png = ornament_for(&preset, &mut warnings);
    assert!(png.is_some() || !warnings.is_empty());
    let blank = PresetSettings {
        scene_break_glyph: " ".into(),
        ..PresetSettings::default()
    };
    assert!(ornament_for(&blank, &mut Vec::new()).is_none());
}

#[test]
fn ornament_breaks_off_and_blank_glyphs_leave_space() {
    let ctx = Ctx {
        glyph: "  ",
        ornament_image: false,
        page_breaks: None,
    };
    assert_eq!(ctx.scene_break(), "<hr class=\"scene-space\"/>");
    let mut out = String::new();
    blocks_html(
        &[PrintBlock::Break {
            ornament: false,
            scene: None,
        }],
        &ctx,
        &mut out,
    );
    assert_eq!(out, "<hr class=\"scene-space\"/>\n");
}

#[test]
fn chapter_headings_follow_the_number_style() {
    let word = chapter_heading("Chapter One", "Dawn", true, ChapterNumberStyle::Word, false);
    assert_eq!(
        word,
        "<h1><span class=\"chapter-number\">Chapter One</span><span class=\"chapter-title\">Dawn</span></h1>\n"
    );
    let generic = chapter_heading(
        "1",
        "Chapter One",
        false,
        ChapterNumberStyle::Numeral,
        false,
    );
    assert_eq!(
        generic,
        "<h1><span class=\"chapter-number\">1</span></h1>\n"
    );
    let ornament = chapter_heading("", "Dawn & Dusk", true, ChapterNumberStyle::Ornament, true);
    assert!(ornament.starts_with("<h1><img class=\"ornament\""));
    assert!(ornament.contains("alt=\"\""));
    assert!(ornament.contains("Dawn &amp; Dusk"));
}

#[test]
fn ebook_matter_links_to_stores_and_the_newsletter() {
    let pkg = sample(|_| {});
    let also = pkg
        .docs
        .iter()
        .find(|d| d.body.contains("<section class=\"list\">"))
        .unwrap();
    assert!(also
        .body
        .contains("<a href=\"https://books.example/sword\"><em>The Glass Orchard</em></a>"));
    // An unsafe link shows the title without a link.
    assert!(also.body.contains("<em>A Lamp Left Burning</em>"));
    assert!(!also.body.contains("javascript"));
    let news = pkg.docs.iter().find(|d| d.title == "Newsletter").unwrap();
    assert!(news
        .body
        .contains("<a href=\"https://mara.example/news\">sign up for the newsletter</a>"));
}

#[test]
fn print_matter_has_no_links() {
    let inputs = sample_inputs(|_| {});
    let doc = build_doc(&inputs, false, Target::Print);
    let json = serde_json::to_string(&doc).unwrap();
    assert!(!json.contains("\"link\""));
    assert!(json.contains("mara.example/news"));
}

#[test]
fn escaping_and_urls() {
    assert_eq!(escape("a<b>&\"'\u{0007}"), "a&lt;b&gt;&amp;&quot;&#39;");
    assert_eq!(
        safe_url(" https://x.example "),
        Some("https://x.example".into())
    );
    assert_eq!(
        safe_url("mailto:me@x.example"),
        Some("mailto:me@x.example".into())
    );
    assert_eq!(safe_url("x.example/a"), Some("https://x.example/a".into()));
    assert_eq!(safe_url("javascript:alert(1)"), None);
    assert_eq!(safe_url("file:///etc/passwd"), None);
    assert_eq!(safe_url("two words.example"), None);
    assert_eq!(safe_url("nodot"), None);
    assert_eq!(safe_url(""), None);
}

// ----------------------------------------------------------------------------
// Metadata
// ----------------------------------------------------------------------------

#[test]
fn opf_carries_retail_and_accessibility_metadata() {
    let pkg = sample(|e| {
        e.settings.language = Some("en-GB".into());
    });
    let opf = &pkg.opf;
    for needle in [
        "<dc:identifier id=\"pub-id\">urn:isbn:9781234567897</dc:identifier>",
        "<dc:title id=\"title\">The Lantern Ledger</dc:title>",
        "<meta refines=\"#subtitle\" property=\"title-type\">subtitle</meta>",
        "<meta refines=\"#creator\" property=\"role\" scheme=\"marc:relators\">aut</meta>",
        "<dc:language>en-GB</dc:language>",
        "xml:lang=\"en-GB\"",
        "<dc:publisher>Northlight Books</dc:publisher>",
        "<dc:rights>Copyright \u{00A9} 2026 Mara Quill. All rights reserved.</dc:rights>",
        "<dc:description>A baker, a river &amp; a debt.</dc:description>",
        "<dc:subject>FICTION / Fantasy / Cozy</dc:subject>",
        "<meta property=\"belongs-to-collection\" id=\"series\">The Ledger</meta>",
        "<meta refines=\"#series\" property=\"collection-type\">series</meta>",
        "<meta refines=\"#series\" property=\"group-position\">2</meta>",
        "<meta property=\"dcterms:modified\">2026-12-08T12:00:00Z</meta>",
        "<meta property=\"schema:accessModeSufficient\">textual</meta>",
        "<meta property=\"schema:accessibilityFeature\">structuralNavigation</meta>",
        "<meta property=\"schema:accessibilityHazard\">none</meta>",
        "<meta property=\"schema:accessibilitySummary\">",
        "properties=\"nav\"",
        "<spine toc=\"ncx\">",
    ] {
        assert!(opf.contains(needle), "missing {needle}\n{opf}");
    }
    assert_eq!(opf.matches("<dc:subject>").count(), 1);
    assert!(doc(&pkg, "chapter-001").id == "chapter-001");
}

#[test]
fn metadata_overrides_and_odd_series_numbers() {
    let pkg = sample(|e| {
        e.series_number = Some("two".into());
        e.settings.ebook.rights = Some("CC BY-NC 4.0".into());
        e.settings.ebook.accessibility_summary = Some("Custom summary.".into());
        e.isbn = Some("12345".into());
    });
    assert!(!pkg.opf.contains("group-position"));
    assert!(pkg.opf.contains("<dc:rights>CC BY-NC 4.0</dc:rights>"));
    assert!(pkg
        .opf
        .contains("<meta property=\"schema:accessibilitySummary\">Custom summary.</meta>"));
    assert!(pkg.opf.contains("urn:uuid:"));
}

// ----------------------------------------------------------------------------
// Cover and fonts
// ----------------------------------------------------------------------------

#[test]
fn image_headers_are_read() {
    let png = sniff_image(&tiny_png(1600, 2560)).unwrap();
    assert_eq!((png.width, png.height, png.extension), (1600, 2560, "png"));
    let jpg = sniff_image(&tiny_jpeg(1600, 2560)).unwrap();
    assert_eq!(
        (jpg.width, jpg.height, jpg.media_type),
        (1600, 2560, "image/jpeg")
    );
    assert!(sniff_image(b"GIF89a....").is_none());
    assert!(sniff_image(&[0xFF, 0xD8, 0x00, 0x00, 0x00]).is_none());
    assert!(sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]).is_none());
}

#[test]
fn cover_limits_come_from_the_store_file() {
    let rules = store_profile(Store::Generic);
    assert_eq!(rules.name, "Retail EPUB");
    let ok = sniff_image(&tiny_png(1600, 2560)).unwrap();
    assert!(cover_warnings(&ok, 1_000_000, rules).is_empty());
    let small = sniff_image(&tiny_png(500, 800)).unwrap();
    assert!(cover_warnings(&small, 10, rules)[0].contains("KDP needs at least"));
    let apple = sniff_image(&tiny_png(1000, 1600)).unwrap();
    assert!(cover_warnings(&apple, 10, rules)[0].contains("Apple Books"));
    let huge = sniff_image(&tiny_png(12000, 11000)).unwrap();
    let w = cover_warnings(&huge, 60_000_000, rules);
    assert!(w.iter().any(|w| w.contains("at most 10000")));
    assert!(w.iter().any(|w| w.contains("wider than it is tall")));
    assert!(w.iter().any(|w| w.contains("60.0 MB")));
}

fn png_with_colour_type(w: u32, h: u32, colour_type: u8) -> Vec<u8> {
    let mut b = tiny_png(w, h);
    b[25] = colour_type;
    b
}

fn jpeg_with_components(w: u16, h: u16, components: u8) -> Vec<u8> {
    let mut b = tiny_jpeg(w, h);
    // SOF0 starts after SOI (2), APP0 (18) and the fill byte (1).
    b[21 + 9] = components;
    b
}

#[test]
fn every_store_profile_parses_and_differs_where_it_should() {
    for store in Store::ALL {
        let p = store_profile(store);
        assert!(!p.name.is_empty());
        assert!(p.cover_ideal_height_px > 0);
    }
    let kindle = store_profile(Store::Kindle);
    assert!(!kindle.cover_expected && !kindle.cover_in_reading_order);
    assert!(store_profile(Store::Apple).specified_fonts);
    assert_eq!(store_profile(Store::Kobo).doc_max_bytes, Some(10_000_000));
    assert!(store_profile(Store::Google)
        .image_types
        .contains(&"image/svg+xml".to_string()));
    assert!(store_profile(Store::Generic).cover_in_reading_order);
}

#[test]
fn image_colour_is_read_from_the_header() {
    let grey = sniff_image(&png_with_colour_type(10, 10, 0)).unwrap();
    assert_eq!(grey.colour, ColourMode::Grey);
    let rgba = sniff_image(&png_with_colour_type(10, 10, 6)).unwrap();
    assert_eq!(rgba.colour, ColourMode::Rgb);
    assert_eq!(
        sniff_image(&tiny_jpeg(10, 10)).unwrap().colour,
        ColourMode::Rgb
    );
    let cmyk = sniff_image(&jpeg_with_components(10, 10, 4)).unwrap();
    assert_eq!((cmyk.width, cmyk.colour), (10, ColourMode::Cmyk));
    let mono = sniff_image(&jpeg_with_components(10, 10, 1)).unwrap();
    assert_eq!(mono.colour, ColourMode::Grey);
}

#[test]
fn each_store_checks_the_cover_its_own_way() {
    let apple = store_profile(Store::Apple);
    let grey = sniff_image(&png_with_colour_type(1600, 2560, 0)).unwrap();
    let w = cover_warnings(&grey, 10, apple);
    assert!(
        w[0].contains("greyscale") && w[0].contains("Apple Books"),
        "{w:?}"
    );
    let small = sniff_image(&tiny_png(1000, 1600)).unwrap();
    assert!(cover_warnings(&small, 10, apple)[0].contains("Apple Books wants at least 1400"));

    // Any store warns about CMYK; only Apple about greyscale.
    let cmyk = sniff_image(&jpeg_with_components(1600, 2560, 4)).unwrap();
    let kindle = store_profile(Store::Kindle);
    assert!(cover_warnings(&cmyk, 10, kindle)[0].contains("CMYK"));
    assert!(cover_warnings(&grey, 10, kindle).is_empty());
    // Kindle has no 1400 px short-side rule.
    assert!(cover_warnings(&small, 10, kindle).is_empty());
    let tiny = sniff_image(&tiny_png(500, 800)).unwrap();
    assert!(cover_warnings(&tiny, 10, kindle)[0].contains("Kindle needs at least 625"));

    let kobo = store_profile(Store::Kobo);
    let square_ish = sniff_image(&tiny_png(1500, 1600)).unwrap();
    assert!(cover_warnings(&square_ish, 10, kobo)[0].contains("3:4"));
    assert!(cover_warnings(&sniff_image(&tiny_png(1200, 1600)).unwrap(), 10, kobo).is_empty());
    let tall = sniff_image(&tiny_png(1000, 2000)).unwrap();
    assert!(cover_warnings(&tall, 10, kobo)[0].contains("2.00 times taller"));
    // No limits set, no size warnings.
    let huge = sniff_image(&tiny_png(12000, 16000)).unwrap();
    assert!(cover_warnings(&huge, 90_000_000, store_profile(Store::Google)).is_empty());
}

#[test]
fn store_checks_cover_images_and_documents() {
    let image = |href: &str, media_type: &str, bytes: Vec<u8>| Asset {
        id: href.into(),
        href: href.into(),
        media_type: media_type.into(),
        properties: None,
        bytes,
    };
    let mut big = tiny_png(3000, 2000);
    big.resize(6_000_000, 0);
    let assets = vec![
        image("images/map.png", "image/png", big),
        image("images/x.webp", "image/webp", vec![0; 10]),
    ];
    let doc = Doc {
        id: "c1".into(),
        href: "c1.xhtml".into(),
        title: "One".into(),
        toc_level: 1,
        body: "x".repeat(11_000_000),
        matter: "bodymatter",
    };
    let apple = package_warnings(store_profile(Store::Apple), &assets, &[]);
    assert!(
        apple.iter().any(|w| w.contains("6.0 million pixels")),
        "{apple:?}"
    );
    let generic = package_warnings(store_profile(Store::Generic), &assets, &[]);
    assert!(
        generic.iter().any(|w| w.contains("over 5 MB")),
        "{generic:?}"
    );
    let google = package_warnings(store_profile(Store::Google), &assets, &[]);
    assert!(
        google.iter().any(|w| w.contains("image/webp")),
        "{google:?}"
    );
    let kobo = package_warnings(store_profile(Store::Kobo), &[], std::slice::from_ref(&doc));
    assert!(kobo[0].contains("“One” is 11.0 MB"), "{kobo:?}");
    assert!(package_warnings(store_profile(Store::Kindle), &[], &[doc]).is_empty());
}

#[test]
fn kindle_keeps_the_cover_out_of_the_reading_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cover.jpg");
    std::fs::write(&path, tiny_jpeg(1600, 2560)).unwrap();
    let with_store = |store: Store| {
        let path = path.display().to_string();
        sample(move |e| {
            e.settings.ebook.cover_image_path = Some(path);
            e.settings.ebook.store = store;
        })
    };
    assert!(with_store(Store::Kindle)
        .opf
        .contains("<itemref idref=\"cover\" linear=\"no\"/>"));
    assert!(with_store(Store::Kobo)
        .opf
        .contains("<itemref idref=\"cover\"/>"));
    // Kindle doesn't ask for a cover inside the EPUB; Kobo does.
    let bare = |store: Store| sample(move |e| e.settings.ebook.store = store).warnings;
    assert!(!bare(Store::Kindle).iter().any(|w| w.contains("No cover")));
    assert!(bare(Store::Kobo)
        .iter()
        .any(|w| w == "No cover image. Kobo expects one inside the EPUB."));
}

#[test]
fn apple_books_is_told_to_use_embedded_fonts() {
    let apple = |embed: bool| {
        sample(move |e| {
            e.settings.ebook.store = Store::Apple;
            e.settings.ebook.embed_fonts = embed;
        })
        .opf
    };
    let opf = apple(true);
    assert!(opf.contains("<meta property=\"ibooks:specified-fonts\">true</meta>"));
    assert!(opf.contains("prefix=\"ibooks: http://vocabulary.itunes.apple.com/rdf/ibooks/vocabulary-extensions-1.0/\""));
    assert_well_formed("content.opf", &opf);
    assert!(!apple(false).contains("ibooks:"));
    let kobo = sample(|e| {
        e.settings.ebook.store = Store::Kobo;
        e.settings.ebook.embed_fonts = true;
    });
    assert!(!kobo.opf.contains("ibooks:"));
}

#[test]
fn a_cover_becomes_the_first_page_and_the_cover_image() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cover.jpg");
    std::fs::write(&path, tiny_jpeg(1600, 2560)).unwrap();
    let pkg = sample(|e| {
        e.settings.ebook.cover_image_path = Some(path.display().to_string());
    });
    assert_eq!(pkg.docs[0].id, "cover");
    assert!(pkg.docs[0]
        .body
        .contains("alt=\"Cover of The Lantern Ledger\""));
    assert!(pkg.opf.contains(
        "<item id=\"cover-image\" href=\"images/cover.jpg\" media-type=\"image/jpeg\" properties=\"cover-image\"/>"
    ));
    assert!(pkg
        .opf
        .contains("<meta name=\"cover\" content=\"cover-image\"/>"));
    assert_eq!(pkg.landmarks[0].kind, "cover");
    assert!(!pkg.warnings.iter().any(|w| w.contains("cover")));
}

#[test]
fn cover_problems_are_warnings() {
    let pkg = sample(|_| {});
    assert!(pkg.warnings.iter().any(|w| w.contains("No cover image")));

    let pkg = sample(|e| {
        e.settings.ebook.cover_image_path = Some("/definitely/not/here.jpg".into());
    });
    assert!(pkg.warnings.iter().any(|w| w.contains("couldn't be read")));
    assert!(!pkg.warnings.iter().any(|w| w.contains("No cover image")));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cover.gif");
    std::fs::write(&path, b"GIF89a").unwrap();
    let pkg = sample(|e| {
        e.settings.ebook.cover_image_path = Some(path.display().to_string());
    });
    assert!(pkg
        .warnings
        .iter()
        .any(|w| w.contains("isn't a JPEG or PNG")));
    assert_ne!(pkg.docs[0].id, "cover");
}

#[test]
fn fonts_are_embedded_only_when_asked() {
    let plain = sample(|_| {});
    assert!(!plain.css.contains("@font-face"));
    assert!(!plain.css.contains("font-family"));
    assert!(plain.assets.iter().all(|a| !a.href.starts_with("fonts/")));

    let embedded = sample(|e| e.settings.ebook.embed_fonts = true);
    assert!(embedded.css.contains("@font-face"));
    assert!(embedded
        .css
        .contains("font-family: \"EB Garamond\", serif;"));
    assert!(embedded
        .css
        .contains("src: url(\"../fonts/EBGaramond-Italic.ttf\");\n"));
    let fonts: Vec<&str> = embedded
        .assets
        .iter()
        .filter(|a| a.media_type == "font/ttf")
        .map(|a| a.href.as_str())
        .collect();
    assert!(fonts.contains(&"fonts/EBGaramond-Regular.ttf"), "{fonts:?}");
    assert!(embedded.opf.contains("media-type=\"font/ttf\""));

    let unknown = sample(|e| {
        e.settings.ebook.embed_fonts = true;
        e.settings.preset_overrides.insert(
            "body_font".into(),
            serde_json::Value::String("Comic Sans".into()),
        );
    });
    assert!(unknown
        .warnings
        .iter()
        .any(|w| w.contains("Comic Sans isn't a bundled font")));
}

#[test]
fn font_faces_name_weight_and_style() {
    let face = font_face("CormorantGaramond-SemiBold.ttf", "Cormorant Garamond");
    assert!(face.contains("font-weight: 600"));
    assert!(face.contains("font-style: normal"));
    let face = font_face("EBGaramond-BoldItalic.ttf", "EB Garamond");
    assert!(face.contains("font-weight: 700"));
    assert!(face.contains("font-style: italic"));
}

#[test]
fn css_follows_the_preset() {
    let preset = PresetSettings {
        justify: false,
        heading_align: HeadingAlign::Left,
        chapter_sink_in: 10.0,
        ..PresetSettings::default()
    };
    let css = build_css(&preset, false, false);
    assert!(css.contains("text-align: left;\n  -webkit-hyphens: manual;"));
    assert!(
        css.contains("h1 {\n  font-size: 1.5em;\n  text-align: left;\n  margin: 4.0em 0 1.5em;")
    );
    let css = build_css(&PresetSettings::default(), true, false);
    assert!(css.contains("text-align: justify;\n  -webkit-hyphens: auto;"));
}

#[test]
fn an_author_less_book_is_flagged() {
    let (conn, book_id) = setup();
    conn.execute(
        "UPDATE book SET author = NULL WHERE id = ?1",
        params![book_id.to_string()],
    )
    .unwrap();
    let c = add_chapter(&conn, book_id, "Chapter 1", 0, false);
    add_scene(&conn, c, 0, "<p>Text.</p>");
    let id = epub_edition(&conn, book_id, |_| {});
    let pkg = build_epub_package(&gather_inputs(&conn, &id, YEAR).unwrap(), MODIFIED).unwrap();
    assert!(pkg.warnings.iter().any(|w| w.contains("No author name")));
    assert!(!pkg.opf.contains("dc:creator"));
    assert!(pkg
        .opf
        .contains("<dc:rights>All rights reserved.</dc:rights>"));
}

#[test]
fn large_inline_images_are_flagged() {
    let inputs = sample_inputs(|_| {});
    let extras = Extras {
        cover: None,
        ornament_png: Some(vec![0; 6_000_000]),
        ..Default::default()
    };
    let pkg = build_package(&inputs, extras, MODIFIED).unwrap();
    assert!(pkg
        .warnings
        .iter()
        .any(|w| w.contains("images/ornament.png is over 5 MB")));
}

// ----------------------------------------------------------------------------
// The .epub file
// ----------------------------------------------------------------------------

#[test]
fn every_xml_file_is_well_formed() {
    let dir = tempfile::tempdir().unwrap();
    let cover = dir.path().join("cover.png");
    std::fs::write(&cover, tiny_png(1600, 2560)).unwrap();
    let pkg = sample(|e| {
        e.settings.ebook.cover_image_path = Some(cover.display().to_string());
        e.settings.ebook.embed_fonts = true;
    });
    let bytes = package_bytes(&pkg).unwrap();
    let files = unzip(&bytes);
    let names: Vec<&str> = files.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(names[0], "mimetype");
    assert_eq!(files[0].1, b"application/epub+zip");
    assert_eq!(files[0].2, zip::CompressionMethod::Stored);
    for (name, data, _) in &files {
        if name.ends_with(".xhtml")
            || name.ends_with(".opf")
            || name.ends_with(".ncx")
            || name.ends_with(".xml")
        {
            assert_well_formed(name, std::str::from_utf8(data).unwrap());
        }
    }
    // Every manifest item is in the zip, and every file is in the manifest.
    for (name, _, _) in &files {
        if let Some(href) = name.strip_prefix("OEBPS/") {
            if href != "content.opf" {
                assert!(
                    pkg.opf.contains(&format!("href=\"{href}\"")),
                    "{href} missing from manifest"
                );
            }
        }
    }
    assert!(names.contains(&"OEBPS/images/cover.png"));
    assert!(names.contains(&"OEBPS/fonts/EBGaramond-Regular.ttf"));
    let chapter = files
        .iter()
        .find(|(n, _, _)| n == "OEBPS/chapter-001.xhtml")
        .unwrap();
    let chapter = std::str::from_utf8(&chapter.1).unwrap();
    assert!(chapter.contains("<body epub:type=\"bodymatter\">"));
    assert!(chapter.contains("<title>Chapter One</title>"));
    assert!(chapter.contains("href=\"styles/book.css\""));
}

#[test]
fn write_epub_replaces_the_file_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    std::fs::write(&path, b"old").unwrap();
    let pkg = sample(|_| {});
    write_epub(&pkg, &path.display().to_string()).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"PK"));
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        1,
        "no temp file left behind"
    );
    let err = write_epub(&pkg, "/definitely/not/a/folder/book.epub").unwrap_err();
    assert!(!err.is_empty());
}

#[test]
fn the_preview_is_one_page_with_inline_images() {
    let pkg = sample(|e| e.settings.ebook.embed_fonts = true);
    let html = preview_html(&pkg);
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<article class=\"preview-doc bodymatter\" id=\"chapter-001\">"));
    assert!(html.contains("src=\"data:image/png;base64,"));
    assert!(!html.contains("src=\"images/"));
    assert!(html.contains("href=\"#chapter-001\""));
    assert!(!html.contains("../fonts/"));
    assert!(html.contains("<html lang=\"en\">"));
}

/// Run the real EPUBCheck on the sample when it's installed:
/// `cargo test --lib epub_tests -- --ignored`.
#[test]
#[ignore]
fn the_sample_passes_epubcheck() {
    use super::super::epubcheck;
    let tool = epubcheck::find(&epubcheck::SearchPaths::from_env())
        .expect("install EPUBCheck or set ARNORA_EPUBCHECK");
    let dir = tempfile::tempdir().unwrap();
    let pkg = sample(|e| e.settings.ebook.embed_fonts = true);
    let path = dir.path().join("sample.epub");
    write_epub(&pkg, &path.display().to_string()).unwrap();
    if let Ok(out) = std::env::var("ARNORA_SAMPLE_DIR") {
        std::fs::copy(&path, std::path::Path::new(&out).join("sample.epub")).unwrap();
    }
    let report = epubcheck::run(&tool, &path).unwrap();
    assert!(
        report.passed(),
        "{:#?}",
        epubcheck::describe_messages(&report)
    );
}

/// Write a sample EPUB for a look in a reader:
/// `ARNORA_SAMPLE_DIR=dir cargo test --lib epub::tests::write_sample -- --ignored`
/// (add `ARNORA_SAMPLE_COVER=cover.jpg` for a cover).
#[test]
#[ignore]
fn write_sample() {
    let dir = std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    for (id, preset, _) in crate::db::publish::builtin_presets() {
        let slug = preset.to_lowercase();
        let pkg = sample(|e| {
            e.preset_id = Some(Uuid::parse_str(id).unwrap());
            e.settings.ebook.cover_image_path = std::env::var("ARNORA_SAMPLE_COVER").ok();
        });
        write_epub(
            &pkg,
            &dir.join(format!("{slug}-sample.epub"))
                .display()
                .to_string(),
        )
        .unwrap();
        std::fs::write(dir.join(format!("{slug}-preview.html")), preview_html(&pkg)).unwrap();
        if let Some(o) = pkg.assets.iter().find(|a| a.id == "ornament") {
            std::fs::write(dir.join(format!("{slug}-ornament.png")), &o.bytes).unwrap();
        }
    }
}

#[test]
fn ebook_preflight_turns_warnings_into_issues_and_blocks_a_bad_isbn() {
    let inputs = sample_inputs(|e| e.isbn = Some("978-1-23456-789-0".into()));
    let pkg = build_epub_package(&inputs, MODIFIED).unwrap();
    let issues = epub_preflight(&inputs, &pkg);
    assert_eq!(issues[0].code, "isbn-invalid");
    assert!(crate::commands::publish::preflight::blocking_message(&issues).is_some());
    assert_eq!(issues.len(), pkg.warnings.len() + 1);
    assert!(issues[1..]
        .iter()
        .all(|i| i.severity == crate::commands::publish::preflight::Severity::Warning));
    // No ISBN is fine for an ebook: the stores assign their own ids.
    let inputs = sample_inputs(|e| e.isbn = None);
    let pkg = build_epub_package(&inputs, MODIFIED).unwrap();
    assert!(
        crate::commands::publish::preflight::blocking_message(&epub_preflight(&inputs, &pkg))
            .is_none()
    );
}

// ----------------------------------------------------------------------------
// Print page numbers, Kobo copy and the EPUB 2 guide
// ----------------------------------------------------------------------------

fn with_print_edition(isbn: Option<&str>) -> (Connection, Uuid, Uuid) {
    let (conn, book_id) = setup();
    seed(&conn, book_id);
    let mut print =
        create_edition_in(&conn, &book_id, "Paperback", EditionKind::Paperback).unwrap();
    print.trim_size = Some("5x8".into());
    print.isbn = isbn.map(String::from);
    update_edition(&conn, &print).unwrap();
    (conn, book_id, print.id)
}

#[test]
fn print_page_numbers_come_from_the_chosen_print_edition() {
    let (conn, book_id, print_id) = with_print_edition(Some("978-1-23456-789-7"));
    let id = epub_edition(&conn, book_id, |e| {
        e.settings.ebook.page_numbers_from = Some(print_id);
    });
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    assert!(inputs.page_source.is_some());

    // The preview leaves them out: they need a print layout.
    let preview = build_epub_package(&inputs, MODIFIED).unwrap();
    assert!(!preview.nav.contains("page-list"));

    let pkg = crate::commands::publish::build_epub_export(&inputs, MODIFIED).unwrap();
    assert!(pkg.warnings.iter().all(|w| !w.contains("page numbers")));
    assert!(pkg.nav.contains("<nav epub:type=\"page-list\""));
    // Page 1 is the first part page; chapter one starts on the next.
    assert!(doc(&pkg, "part-01").body.contains(
        "<span epub:type=\"pagebreak\" role=\"doc-pagebreak\" id=\"page-1\" aria-label=\"1\">"
    ));
    assert!(doc(&pkg, "chapter-001")
        .body
        .contains("id=\"page-2\" aria-label=\"2\""));
    // Every listed page points at a marker that exists.
    let page_list = &pkg.nav[pkg.nav.find("epub:type=\"page-list\"").unwrap()..];
    let listed = page_list.matches("<li><a href=").count();
    let markers: usize = pkg
        .docs
        .iter()
        .map(|d| d.body.matches("epub:type=\"pagebreak\"").count())
        .sum();
    assert_eq!(listed, markers);
    assert!(listed >= 3, "{listed} pages listed");
    assert!(pkg
        .opf
        .contains("<dc:source id=\"src-id\">urn:isbn:9781234567897</dc:source>"));
    assert!(pkg
        .opf
        .contains("<meta property=\"schema:accessibilityFeature\">printPageNumbers</meta>"));
}

#[test]
fn a_missing_print_edition_is_a_warning() {
    let (conn, book_id, print_id) = with_print_edition(None);
    let id = epub_edition(&conn, book_id, |e| {
        e.settings.ebook.page_numbers_from = Some(print_id);
    });
    crate::db::publish::delete_edition(&conn, &print_id).unwrap();
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    assert!(inputs.page_source.is_none());
    let pkg = crate::commands::publish::build_epub_export(&inputs, MODIFIED).unwrap();
    assert!(pkg
        .warnings
        .iter()
        .any(|w| w.starts_with("Print page numbers were left out")));
    assert!(!pkg.nav.contains("page-list"));
    assert!(!pkg.opf.contains("dc:source"));
}

#[test]
fn print_numbers_without_an_isbn_skip_dc_source() {
    let (conn, book_id, print_id) = with_print_edition(None);
    let id = epub_edition(&conn, book_id, |e| {
        e.settings.ebook.page_numbers_from = Some(print_id);
    });
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let pkg = crate::commands::publish::build_epub_export(&inputs, MODIFIED).unwrap();
    assert!(pkg.nav.contains("page-list"));
    assert!(!pkg.opf.contains("dc:source"));
}

#[test]
fn the_guide_repeats_the_landmarks_for_epub_2_readers() {
    let pkg = sample(|_| {});
    assert!(pkg.opf.contains("<guide>\n"));
    assert!(pkg
        .opf
        .contains("<reference type=\"text\" title=\"Start reading\" href=\"part-01.xhtml\"/>"));
    assert!(pkg
        .opf
        .contains("<reference type=\"toc\" title=\"Contents\""));
}

#[test]
fn a_kobo_copy_is_written_beside_the_epub() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = sample_inputs(|e| e.settings.ebook.kobo_copy = true);
    let path = dir.path().join("Ledger.epub").display().to_string();
    let report = crate::commands::publish::write_ebook(&inputs, MODIFIED, &path, None).unwrap();
    let kobo = report.kobo_path.clone().unwrap();
    assert!(kobo.ends_with("Ledger.kepub.epub"));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&kobo).unwrap()).unwrap();
    let mut chapter = String::new();
    zip.by_name("OEBPS/chapter-001.xhtml")
        .unwrap()
        .read_to_string(&mut chapter)
        .unwrap();
    assert!(chapter.contains("<div id=\"book-columns\"><div id=\"book-inner\">"));
    assert!(chapter.contains("<span class=\"koboSpan\" id=\"kobo.1.1\">"));
    // The store copy stays plain.
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut plain = String::new();
    zip.by_name("OEBPS/chapter-001.xhtml")
        .unwrap()
        .read_to_string(&mut plain)
        .unwrap();
    assert!(!plain.contains("koboSpan"));

    let none = sample_inputs(|_| {});
    let report = crate::commands::publish::write_ebook(&none, MODIFIED, &path, None).unwrap();
    assert!(report.kobo_path.is_none());
}

/// Writes an EPUB with print page numbers and its Kobo copy for a manual
/// check (EPUBCheck, Apple Books, a Kobo):
/// `ARNORA_SAMPLE_DIR=dir cargo test --lib write_page_list_sample -- --ignored`.
#[test]
#[ignore]
fn write_page_list_sample() {
    let dir = std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR");
    let (conn, book_id, print_id) = with_print_edition(Some("978-1-23456-789-7"));
    let id = epub_edition(&conn, book_id, |e| {
        e.settings.ebook.page_numbers_from = Some(print_id);
        e.settings.ebook.kobo_copy = true;
    });
    let inputs = gather_inputs(&conn, &id, YEAR).unwrap();
    let path = std::path::Path::new(&dir).join("page-list-sample.epub");
    crate::commands::publish::write_ebook(&inputs, MODIFIED, &path.display().to_string(), None)
        .unwrap();
}

#[test]
fn the_books_series_wins_and_lists_its_other_books() {
    use crate::commands::publish::series::{save_series_in, set_book_series_in};
    use crate::db::publish::{BookSeries, Series, SeriesBook};
    let (conn, book_id) = setup();
    seed(&conn, book_id);
    add_matter(&conn, book_id, MatterKind::AlsoInSeries, 20, "");
    let mut series = Series::new("Northlight Tales".into());
    series.books = vec![SeriesBook {
        title: "Gull Road".into(),
        number: Some("2".into()),
        url: Some("https://store.example/gull".into()),
        ..Default::default()
    }];
    let saved = save_series_in(&conn, series.clone()).unwrap();
    assert_eq!(saved.len(), 1);
    assert!(save_series_in(&conn, Series::new("  ".into())).is_err());
    assert!(set_book_series_in(
        &conn,
        &BookSeries {
            series_id: Some(uuid::Uuid::new_v4()),
            series_number: None
        }
    )
    .is_err());
    let changed = set_book_series_in(
        &conn,
        &BookSeries {
            series_id: Some(series.id),
            series_number: Some("1".into()),
        },
    )
    .unwrap();
    assert_eq!(changed[0].books.len(), 2, "the book added itself");

    let id = epub_edition(&conn, book_id, |e| {
        e.series_name = Some("The Ledger".into());
        e.series_number = Some("7".into());
    });
    let pkg = build_epub_package(&gather_inputs(&conn, &id, YEAR).unwrap(), MODIFIED).unwrap();
    assert!(pkg.opf.contains(
        "<meta property=\"belongs-to-collection\" id=\"series\">Northlight Tales</meta>"
    ));
    assert!(pkg
        .opf
        .contains("<meta refines=\"#series\" property=\"group-position\">1</meta>"));
    let all: String = pkg.docs.iter().map(|d| d.body.as_str()).collect();
    assert!(
        all.contains("<p class=\"series-line\">Book 1 of Northlight Tales</p>"),
        "{all}"
    );
    assert!(all.contains("Also in Northlight Tales"));
    assert!(all.contains("href=\"https://store.example/gull\""));
}

#[test]
fn a_title_page_picture_is_the_ebooks_title_page() {
    let (conn, book_id) = setup();
    seed(&conn, book_id);
    let image = crate::db::ImportedImage::new("title.png", tiny_png(20, 30)).unwrap();
    crate::db::sync_assets(&conn, &book_id, std::slice::from_ref(&image)).unwrap();
    let mut title = crate::db::publish::get_matter_items(&conn, &book_id)
        .unwrap()
        .into_iter()
        .find(|m| m.kind == MatterKind::Title)
        .unwrap();
    title.content_html = format!(
        "<figure><img src=\"asset:{}\" alt=\"The Lantern Ledger\"/></figure>",
        image.id
    );
    crate::db::publish::update_matter_item(&conn, &title).unwrap();
    let id = epub_edition(&conn, book_id, |_| {});
    let pkg = build_epub_package(&gather_inputs(&conn, &id, YEAR).unwrap(), MODIFIED).unwrap();
    let page = doc(&pkg, "front-01");
    assert_eq!(page.title, "Title Page");
    assert!(
        page.body.contains("class=\"titlepage picture\""),
        "{}",
        page.body
    );
    assert!(
        page.body.contains(&format!("images/{}.png", image.id)),
        "{}",
        page.body
    );
    assert!(!page.body.contains("<h1>"), "{}", page.body);
}
