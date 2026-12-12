use std::io::Write;
use std::path::PathBuf;

use super::super::*;
use super::*;
use crate::db::publish::MatterKind;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/epub")
        .join(name)
}

fn png() -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/publish/chapter-opener.png"),
    )
    .unwrap()
}

/// A package with `META-INF/container.xml` pointing at `OEBPS/content.opf`,
/// plus the files given (text or bytes).
fn epub_with(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("mimetype", opts).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
        )
        .unwrap();
        for (name, body) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
    }
    buf.into_inner()
}

fn epub(files: &[(&str, &str)]) -> Vec<u8> {
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_bytes())).collect();
    epub_with(&files)
}

fn xhtml(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>x</title></head><body>{body}</body></html>"#
    )
}

/// An OPF with these text files in the spine, an optional NCX, and extra
/// manifest items.
fn opf(spine: &[&str], ncx: bool, extra: &str) -> String {
    let items: String = spine
        .iter()
        .enumerate()
        .map(|(i, f)| format!(r#"<item id="s{i}" href="{f}" media-type="application/xhtml+xml"/>"#))
        .collect();
    let refs: String = (0..spine.len())
        .map(|i| format!(r#"<itemref idref="s{i}"/>"#))
        .collect();
    let (ncx_item, toc) = if ncx {
        (
            r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#,
            r#" toc="ncx""#,
        )
    } else {
        ("", "")
    };
    format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>The Harbour Light</dc:title><dc:creator>Mara Quill</dc:creator></metadata><manifest>{items}{ncx_item}{extra}</manifest><spine{toc}>{refs}</spine></package>"#
    )
}

fn parse(bytes: &[u8], options: Option<&DocxOptions>) -> ParsedDocx {
    parse_epub_bytes(bytes, "fallback", options).unwrap()
}

fn titles(parsed: &ParsedDocx) -> Vec<(String, bool)> {
    parsed
        .preview
        .chapters
        .iter()
        .map(|c| (c.title.clone(), c.is_part))
        .collect()
}

fn chapter_html(parsed: &ParsedDocx, title: &str) -> String {
    let chapter = parsed.chapters.iter().find(|c| c.title == title).unwrap();
    parsed
        .scenes
        .iter()
        .filter(|s| s.chapter_id == chapter.id)
        .map(|s| s.html.clone())
        .collect::<Vec<_>>()
        .join("|")
}

// ============================================================================
// A book laid out like a formatting app's export
// ============================================================================

#[test]
fn a_formatted_novel_keeps_its_story_and_leaves_out_the_matter() {
    let parsed = parse_manuscript(fixture("lantern-ledger.epub"), None).unwrap();
    assert_eq!(parsed.source_kind, SourceKind::Epub);
    assert_eq!(parsed.book.title, "The Lantern Ledger");
    assert_eq!(parsed.book.author.as_deref(), Some("Mara Quill"));
    assert_eq!(parsed.book.language, "en-GB");
    assert_eq!(
        titles(&parsed),
        vec![
            ("Part One: The Harbour".to_string(), true),
            ("The Lamp Room".to_string(), false),
            ("Low Tide".to_string(), false),
            ("Part Two: The Storm".to_string(), true),
            ("The Storm Comes".to_string(), false),
            ("Epilogue".to_string(), false),
        ]
    );
    let p = &parsed.preview;
    assert_eq!((p.part_count, p.chapter_count), (2, 4));
    // Title page, copyright, contents, dedication, notes, "Also by" and
    // "About the Author" stay out, and the dedication isn't front text.
    assert_eq!(p.front_matter_paragraphs, 0);
    // The cover picture and the contents page aren't read at all; the other
    // matter pages become the book's matter, keeping their text.
    let roles: Vec<(&str, SectionRole)> = p
        .sections
        .iter()
        .filter(|s| s.role != SectionRole::Chapter)
        .map(|s| (s.title.as_str(), s.role))
        .collect();
    assert_eq!(
        roles,
        [
            ("Title Page", SectionRole::TitlePage),
            ("Copyright", SectionRole::Copyright),
            ("Dedication", SectionRole::Dedication),
            ("Notes", SectionRole::Skip),
            ("Also by Mara Quill", SectionRole::AlsoBy),
            ("About the Author", SectionRole::AboutAuthor),
        ]
    );
    let kinds: Vec<MatterKind> = parsed.matter.iter().map(|m| m.kind).collect();
    assert_eq!(
        kinds,
        [
            MatterKind::Title,
            MatterKind::Copyright,
            MatterKind::Dedication,
            MatterKind::AlsoBy,
            MatterKind::AboutAuthor
        ]
    );
    assert!(parsed.matter[1].content_html.contains("Northlight Books"));
    assert_eq!(
        parsed.matter[2].content_html,
        "<p>For the keepers of small lights.</p>"
    );
    assert_eq!(p.levels[0].label, "Contents, top level");
    assert_eq!(p.levels[0].role, HeadingRole::Part);
    assert_eq!(p.levels[1].label, "Contents, second level");
    assert_eq!(p.levels[1].role, HeadingRole::Chapter);
    let all: String = parsed.scenes.iter().map(|s| s.html.as_str()).collect();
    for left_out in [
        "Copyright",
        "Northlight",
        "small lights",
        "Also by",
        "lives by",
    ] {
        assert!(!all.contains(left_out), "{left_out} came through");
    }
}

#[test]
fn chapter_title_lines_ornaments_and_scene_breaks_are_read() {
    let parsed = parse_manuscript(fixture("lantern-ledger.epub"), None).unwrap();
    let lamp = chapter_html(&parsed, "The Lamp Room");
    // "One" and "The Lamp Room" aren't printed twice, and the flourish under
    // them isn't a picture.
    assert!(!lamp.contains(">One<") && !lamp.contains("The Lamp Room"));
    assert_eq!(lamp.matches('|').count(), 2, "{lamp}");
    assert!(lamp.starts_with("<p>The lamp room smelled of <em>oil and salt</em>, and the <span style=\"font-variant: small-caps\">Harbour Board</span> had sent another letter.<arnora-note>The Board met on Tuesdays, when it met at all.</arnora-note></p>"));
    assert!(lamp.contains("twice\u{a0}before"));
    assert!(lamp.contains("\u{201c}They want the ledger,\u{201d}"));
    assert!(lamp.contains("<strong>thick</strong>"));
    assert!(lamp.contains(
        "alt=\"A map of the harbour\"/><figcaption>The harbour at low tide.</figcaption></figure>"
    ));
    // The footnote's aside isn't text of its own.
    assert_eq!(lamp.matches("Tuesdays").count(), 1);

    let tide = chapter_html(&parsed, "Low Tide");
    assert_eq!(
        tide,
        "<p>The tide went out further than anyone remembered.<arnora-note>Older keepers said it happened once a century.</arnora-note></p>|<p>Under the mud lay the old <em>harbour</em> wall.</p>"
    );
    // A chapter split over two files stays one chapter.
    assert_eq!(
        chapter_html(&parsed, "The Storm Comes"),
        "<p>The wind rose before noon.</p><p>By dusk the lamp was the only light on the coast.</p>"
    );
    assert_eq!(parsed.preview.note_count, 2);
    // The map only (the fixture's cover is the same picture), not the
    // ornament; the cover is the book's cover.
    assert_eq!(parsed.images.len(), 1);
    assert_eq!(parsed.preview.image_count, 1);
    let cover = parsed.cover.expect("the EPUB's cover is the book's cover");
    assert!(parsed.images.iter().any(|i| i.id == cover));
    // The cover isn't an opening picture to decide about.
    assert_eq!(parsed.preview.cover_picture, None);
    assert_eq!(parsed.preview.dropped.images, 0);
}

#[test]
fn the_writer_can_make_matter_a_chapter_and_leave_a_chapter_out() {
    let mut options = DocxOptions::default();
    options
        .section_roles
        .insert("Dedication".into(), SectionRole::Chapter);
    options
        .section_roles
        .insert("Epilogue".into(), SectionRole::Skip);
    let parsed = parse_manuscript(fixture("lantern-ledger.epub"), Some(&options)).unwrap();
    let names: Vec<String> = titles(&parsed).into_iter().map(|t| t.0).collect();
    assert_eq!(names[0], "Dedication");
    assert!(!names.contains(&"Epilogue".to_string()));
    assert!(!parsed
        .matter
        .iter()
        .any(|m| m.kind == MatterKind::Dedication));
}

#[test]
fn a_pandoc_book_reads_chapters_notes_and_quotes() {
    let parsed = parse_manuscript(fixture("pandoc.epub"), None).unwrap();
    assert_eq!(parsed.book.title, "The Tidewater Clock");
    assert_eq!(
        titles(&parsed),
        vec![
            ("The Clockmaker".to_string(), false),
            ("High Water".to_string(), false)
        ]
    );
    assert_eq!(parsed.preview.levels[0].role, HeadingRole::Chapter);
    let clock = chapter_html(&parsed, "The Clockmaker");
    assert_eq!(clock.matches('|').count(), 1);
    assert!(clock.contains("by autumn.<arnora-note>The town council had voted twice to replace it, and twice forgotten.</arnora-note></p>"));
    assert!(!clock.contains("fnref"));
    assert!(chapter_html(&parsed, "High Water")
        .contains("<blockquote><p>Mind the tide, and the tide minds you.</p></blockquote>"));
    assert_eq!(parsed.preview.note_count, 1);
}

// ============================================================================
// Contents
// ============================================================================

const NCX: &str = r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap>
<navPoint id="a"><navLabel><text>Copyright</text></navLabel><content src="copy.html"/></navPoint>
<navPoint id="b"><navLabel><text>Chapter 1: Lights Out</text></navLabel><content src="text/one.html"/></navPoint>
<navPoint id="c"><navLabel><text>Chapter 2: Morning</text></navLabel><content src="text/two.html#start"/></navPoint>
</navMap></ncx>"#;

#[test]
fn an_epub2_book_uses_its_ncx_and_reads_html_entities() {
    let bytes = epub(&[
        ("OEBPS/content.opf", &opf(&["copy.html", "text/one.html", "text/two.html"], true, "")),
        ("OEBPS/toc.ncx", NCX),
        ("OEBPS/copy.html", &xhtml("<p>&copy; 2026 Mara Quill</p>")),
        (
            "OEBPS/text/one.html",
            &xhtml("<h2>Chapter 1</h2><h3>Lights Out</h3><p>Dark&nbsp;again &mdash; she said&hellip; &amp; went.</p><p>&nbsp;</p><p>Then light.</p>"),
        ),
        (
            "OEBPS/text/two.html",
            &xhtml(r#"<p>Stray line before the chapter.</p><div id="start"><h2>CHAPTER TWO</h2><p>Bright.</p></div>"#),
        ),
    ]);
    let parsed = parse(&bytes, None);
    assert_eq!(
        titles(&parsed),
        vec![
            ("Lights Out".to_string(), false),
            ("Morning".to_string(), false)
        ]
    );
    let one = chapter_html(&parsed, "Lights Out");
    assert_eq!(
        one,
        "<p>Dark\u{a0}again \u{2014} she said\u{2026} &amp; went.</p><p></p><p>Then light.</p><p>Stray line before the chapter.</p>"
    );
    assert_eq!(parsed.preview.single_blank_runs, 1);
    // Text before a mid-file contents entry belongs to the previous chapter.
    assert_eq!(chapter_html(&parsed, "Morning"), "<p>Bright.</p>");

    // Empty paragraphs can be scene breaks.
    let options = DocxOptions {
        blank_line_break: 1,
        ..DocxOptions::default()
    };
    let parsed = parse(&bytes, Some(&options));
    assert_eq!(chapter_html(&parsed, "Lights Out").matches('|').count(), 1);
}

#[test]
fn a_single_file_book_is_split_at_its_contents_entries() {
    let nav = xhtml(
        r##"<nav epub:type="toc"><ol><li><a href="book.xhtml">The Harbour Light</a><ol>
<li><a href="book.xhtml#c1">Fog</a></li><li><a href="book.xhtml#c2">Rain</a></li></ol></li></ol></nav>"##,
    );
    let body = xhtml(
        r#"<h1>The Harbour Light</h1><section id="c1"><h2>Fog</h2><p>Grey.</p></section><section><h2 id="c2">Rain</h2><p>Wet.</p><h3>Later</h3><p>Dry.</p></section>"#,
    );
    let bytes = epub(&[
        (
            "OEBPS/content.opf",
            &opf(
                &["book.xhtml"],
                false,
                r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#,
            ),
        ),
        ("OEBPS/nav.xhtml", &nav),
        ("OEBPS/book.xhtml", &body),
    ]);
    let parsed = parse(&bytes, None);
    // The entry naming the book isn't a part, so the chapters move up.
    assert_eq!(
        titles(&parsed),
        vec![("Fog".to_string(), false), ("Rain".to_string(), false)]
    );
    assert_eq!(chapter_html(&parsed, "Fog"), "<p>Grey.</p>");
    // A heading in the text stays as a subheading.
    assert_eq!(
        chapter_html(&parsed, "Rain"),
        "<p>Wet.</p><h4>Later</h4><p>Dry.</p>"
    );
    let text_level = parsed.preview.levels.iter().find(|l| l.level == 6).unwrap();
    assert_eq!(text_level.label, "Heading 3 in the text");
    assert_eq!(text_level.role, HeadingRole::Text);
}

#[test]
fn nested_entries_with_long_text_are_chapters_with_sections() {
    let long = "<p>".to_string() + &"word ".repeat(200) + "</p>";
    let nav = xhtml(
        r##"<nav epub:type="toc"><ol>
<li><a href="a.xhtml">Prologue</a></li>
<li><a href="b.xhtml">Tools</a><ol><li><a href="b.xhtml#s1">Hammers</a></li></ol></li>
<li><a href="c.xhtml">Wood</a><ol><li><a href="c.xhtml#s2">Oak</a></li></ol></li></ol></nav>"##,
    );
    let bytes = epub(&[
        (
            "OEBPS/content.opf",
            &opf(
                &["a.xhtml", "b.xhtml", "c.xhtml"],
                false,
                r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#,
            ),
        ),
        ("OEBPS/nav.xhtml", &nav),
        ("OEBPS/a.xhtml", &xhtml("<p>Before it all.</p>")),
        (
            "OEBPS/b.xhtml",
            &xhtml(&format!(r#"{long}<h2 id="s1">Hammers</h2><p>Heavy.</p>"#)),
        ),
        (
            "OEBPS/c.xhtml",
            &xhtml(&format!(r#"{long}<h2 id="s2">Oak</h2><p>Hard.</p>"#)),
        ),
    ]);
    let parsed = parse(&bytes, None);
    assert_eq!(
        titles(&parsed),
        vec![
            ("Prologue".to_string(), false),
            ("Tools".to_string(), false),
            ("Wood".to_string(), false)
        ]
    );
    let tools = chapter_html(&parsed, "Tools");
    assert!(
        tools.ends_with("</p><h3>Hammers</h3><p>Heavy.</p>"),
        "{tools}"
    );
}

#[test]
fn parts_beside_a_prologue_leave_the_prologue_a_chapter() {
    let nav = xhtml(
        r##"<nav epub:type="toc"><ol>
<li><a href="a.xhtml">Prologue</a></li>
<li><a href="p1.xhtml">Book One</a><ol><li><a href="c1.xhtml">The Gate</a></li><li><a href="c2.xhtml">The Wall</a></li></ol></li>
</ol></nav>"##,
    );
    let bytes = epub(&[
        (
            "OEBPS/content.opf",
            &opf(
                &["a.xhtml", "p1.xhtml", "c1.xhtml", "c2.xhtml"],
                false,
                r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#,
            ),
        ),
        ("OEBPS/nav.xhtml", &nav),
        ("OEBPS/a.xhtml", &xhtml("<h1>Prologue</h1><p>It began.</p>")),
        ("OEBPS/p1.xhtml", &xhtml("<h1>Book One</h1>")),
        ("OEBPS/c1.xhtml", &xhtml("<h1>The Gate</h1><p>Open.</p>")),
        ("OEBPS/c2.xhtml", &xhtml("<h1>The Wall</h1><p>Shut.</p>")),
    ]);
    let parsed = parse(&bytes, None);
    assert_eq!(
        titles(&parsed),
        vec![
            ("Prologue".to_string(), false),
            ("Book One".to_string(), true),
            ("The Gate".to_string(), false),
            ("The Wall".to_string(), false)
        ]
    );
    assert_eq!(chapter_html(&parsed, "Prologue"), "<p>It began.</p>");
}

#[test]
fn without_contents_the_text_headings_are_used() {
    let bytes = epub(&[
        (
            "OEBPS/content.opf",
            &opf(&["a.xhtml", "b.xhtml"], false, ""),
        ),
        (
            "OEBPS/a.xhtml",
            &xhtml("<h1>Arrival</h1><p>They came by boat.</p>"),
        ),
        (
            "OEBPS/b.xhtml",
            &xhtml("<h1>Departure</h1><p>They left by road.</p><p>#</p><p>Later.</p>"),
        ),
    ]);
    let parsed = parse(&bytes, None);
    assert_eq!(
        titles(&parsed),
        vec![
            ("Arrival".to_string(), false),
            ("Departure".to_string(), false)
        ]
    );
    assert_eq!(parsed.preview.levels[0].label, "Heading 1");
    assert_eq!(
        chapter_html(&parsed, "Departure"),
        "<p>They left by road.</p>|<p>Later.</p>"
    );
}

// ============================================================================
// Pictures, notes, lists and formatting
// ============================================================================

#[test]
fn pictures_lists_tables_and_inline_styles() {
    let body = xhtml(
        r#"<h1>Inventory</h1>
<p>A <span style="font-style: italic">tilted</span> and <span style="font-weight: 700">heavy</span> <span class="sc">crate</span>, <span style="text-decoration: underline line-through">struck</span>.</p>
<p class="bold">All bold.</p>
<ul><li>Rope<ul><li>Thin rope</li></ul></li><li><p>Tar</p></li></ul>
<ol><li>First</li></ol>
<table><tr><td>Cell text</td></tr></table>
<p><img src="pic.png" alt="A gull"/></p>
<p><img src="anim.gif" alt="Moving"/><img src="https://example.org/x.png"/></p>
<div class="epigraph"><p>Said the gull.</p></div>
<pre>line one
line two</pre>
<p>Ruby<ruby>漢<rt>kan</rt></ruby> and <a href="https://example.org">a link</a>.</p>"#,
    );
    let gif = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec();
    let opf_text = opf(&["text/a.xhtml"], false, "");
    let pic = png();
    let bytes = epub_with(&[
        ("OEBPS/content.opf", opf_text.as_bytes()),
        ("OEBPS/text/a.xhtml", body.as_bytes()),
        ("OEBPS/text/pic.png", &pic),
        ("OEBPS/text/anim.gif", &gif),
    ]);
    let parsed = parse(&bytes, None);
    let html = chapter_html(&parsed, "Inventory");
    assert!(html.starts_with("<p>A <em>tilted</em> and <strong>heavy</strong> <span style=\"font-variant: small-caps\">crate</span>, <u><s>struck</s></u>.</p><p><strong>All bold.</strong></p>"), "{html}");
    assert!(html.contains("<ul><li><p>Rope</p></li><li><p>Thin rope</p></li><li><p>Tar</p></li></ul><ol><li><p>First</p></li></ol>"), "{html}");
    assert!(html.contains("<p>Cell text</p>"));
    assert!(html.contains("alt=\"A gull\"/></figure>"));
    assert!(html.contains("<blockquote><p>Said the gull.</p></blockquote>"));
    assert!(html.contains("<p>line one<br>line two</p>"));
    assert!(html.contains("<p>Ruby漢 and a link.</p>"));
    let d = parsed.preview.dropped;
    assert_eq!((d.tables, d.images), (1, 2));
    assert_eq!(parsed.images.len(), 1);
}

#[test]
fn notes_from_plain_links_in_superscript_and_endnote_lists() {
    let chapter = xhtml(
        r##"<h1>Notes Test</h1>
<p>One<sup><a href="end.xhtml#e1" id="r1">1</a></sup> and two<a href="end.xhtml#e2"><sup>[2]</sup></a> and a <a href="#plain">plain link</a>.</p>
<p id="plain">Plain target.</p>
<p>Missing<a epub:type="noteref" href="end.xhtml#nowhere">3</a>.</p>"##,
    );
    let notes = xhtml(
        r##"<section epub:type="endnotes"><h1>Notes</h1><ol>
<li id="e1"><p><a href="ch.xhtml#r1">1</a>. First note.</p><p>Second paragraph.</p></li>
<li id="e2"><p>[2] Second <em>note</em>. <a href="ch.xhtml#r2">↩</a></p></li>
<li id="e3"><p></p></li></ol></section>"##,
    );
    let bytes = epub(&[
        (
            "OEBPS/content.opf",
            &opf(&["ch.xhtml", "end.xhtml"], false, ""),
        ),
        ("OEBPS/ch.xhtml", &chapter),
        ("OEBPS/end.xhtml", &notes),
    ]);
    let parsed = parse(&bytes, None);
    let html = chapter_html(&parsed, "Notes Test");
    assert!(html.starts_with("<p>One<arnora-note>First note.<arnora-np/>Second paragraph.</arnora-note> and two<arnora-note>Second <em>note</em>.</arnora-note> and a plain link.</p><p>Plain target.</p>"), "{html}");
    assert!(html.contains("<p>Missing3.</p>"));
    let notes_section = parsed
        .preview
        .sections
        .iter()
        .find(|s| s.title == "Notes")
        .unwrap();
    assert_eq!(notes_section.role, SectionRole::Skip);
}

// ============================================================================
// Protection and broken files
// ============================================================================

#[test]
fn protected_books_are_refused_but_obfuscated_fonts_are_fine() {
    let base = opf(&["a.xhtml"], false, "");
    let text = xhtml("<h1>A</h1><p>Text.</p>");
    let enc = |algorithm: &str, uri: &str| {
        format!(
            r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="{algorithm}"/><enc:CipherData><enc:CipherReference URI="{uri}"/></enc:CipherData></enc:EncryptedData></encryption>"#
        )
    };
    let locked = epub(&[
        ("OEBPS/content.opf", &base),
        ("OEBPS/a.xhtml", &text),
        (
            "META-INF/encryption.xml",
            &enc(
                "http://www.w3.org/2001/04/xmlenc#aes128-cbc",
                "OEBPS/a.xhtml",
            ),
        ),
    ]);
    let err = parse_epub_bytes(&locked, "x", None).unwrap_err();
    assert!(matches!(err, DocxError::Protected));
    assert!(err.to_string().contains("DRM"));

    let rights = epub(&[
        ("OEBPS/content.opf", &base),
        ("OEBPS/a.xhtml", &text),
        ("META-INF/rights.xml", "<rights/>"),
    ]);
    assert!(matches!(
        parse_epub_bytes(&rights, "x", None),
        Err(DocxError::Protected)
    ));

    let fonts = epub(&[
        ("OEBPS/content.opf", &base),
        ("OEBPS/a.xhtml", &text),
        (
            "META-INF/encryption.xml",
            &enc("http://www.idpf.org/2008/embedding", "OEBPS/fonts/a.otf"),
        ),
    ]);
    assert_eq!(parse(&fonts, None).preview.chapter_count, 1);
}

#[test]
fn files_that_are_not_epubs_say_so() {
    assert!(matches!(
        parse_epub_bytes(b"not a zip", "x", None),
        Err(DocxError::NotEpub)
    ));
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"hi").unwrap();
        zip.finish().unwrap();
    }
    assert!(matches!(
        parse_epub_bytes(&buf.into_inner(), "x", None),
        Err(DocxError::NotEpub)
    ));
    // A package with no title takes the file's name.
    let bytes = epub(&[
        (
            "OEBPS/content.opf",
            r#"<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/><itemref idref="gone"/></spine></package>"#,
        ),
        ("OEBPS/a.xhtml", &xhtml("<p>Only text.</p>")),
    ]);
    let parsed = parse(&bytes, None);
    assert_eq!(parsed.book.title, "fallback");
    assert_eq!(parsed.preview.front_matter_words, 2);
}

#[test]
fn an_epub_path_goes_to_the_epub_reader() {
    assert!(is_epub(std::path::Path::new("/a/book.kepub.EPUB")));
    assert!(!is_epub(std::path::Path::new("/a/book.docx")));
    let preview = crate::parsers::preview_manuscript(&fixture("pandoc.epub"), None).unwrap();
    assert_eq!(preview.chapter_count, 2);
    assert_eq!(
        crate::parsers::source_hash(&fixture("pandoc.epub"))
            .unwrap()
            .len(),
        64
    );
}

// ============================================================================
// Helpers
// ============================================================================

#[test]
fn entity_number_and_title_helpers() {
    assert_eq!(
        html_entities("a&nbsp;b &amp; c &bogus; &mdash;&#8212; &"),
        "a\u{a0}b &amp; c &bogus; \u{2014}&#8212; &"
    );
    assert_eq!(strip_entry_number("1. The Mill"), "The Mill");
    assert_eq!(strip_entry_number("12: Snow"), "Snow");
    assert_eq!(strip_entry_number("1.2 Methods"), "1.2 Methods");
    assert_eq!(strip_entry_number("4.) Tides"), "Tides");
    assert_eq!(strip_entry_number("3 \u{2014} Rain"), "3 \u{2014} Rain");
    assert_eq!(strip_entry_number("3\u{2014} Rain"), "Rain");
    assert_eq!(strip_entry_number("1984"), "1984");
    assert_eq!(strip_entry_number("12 Angry Men"), "12 Angry Men");
    assert_eq!(strip_entry_number("Prologue"), "Prologue");
    for yes in ["One", "XII", "12", "Chapter Twenty-One", "PART TWO"] {
        assert!(is_number_line(yes), "{yes}");
    }
    for no in ["The Mill", "", "Chapter One: Rain"] {
        assert!(!is_number_line(no), "{no}");
    }
    for yes in [
        "Copyright",
        "Also by Mara Quill",
        "About the Author",
        "Table of Contents",
        "Acknowledgements",
        "Notes",
    ] {
        assert!(is_matter_title(yes), "{yes}");
    }
    for no in ["Notes from the Harbour", "The Title", "Epilogue"] {
        assert!(!is_matter_title(no), "{no}");
    }
    let mut pieces = vec![Piece::Text("[3] Note".into(), Marks::default())];
    strip_note_number(&mut pieces);
    assert_eq!(pieces[0], Piece::Text("Note".into(), Marks::default()));
    let mut pieces = vec![Piece::Text(". Note".into(), Marks::default())];
    strip_note_number(&mut pieces);
    assert_eq!(pieces[0], Piece::Text("Note".into(), Marks::default()));
    let mut pieces = vec![Piece::Text("1984 was a year".into(), Marks::default())];
    strip_note_number(&mut pieces);
    assert_eq!(
        pieces[0],
        Piece::Text("1984 was a year".into(), Marks::default())
    );
    let mut none: Vec<Piece> = Vec::new();
    strip_note_number(&mut none);
}

#[test]
fn the_package_names_the_author() {
    let book = read_epub(&std::fs::read(fixture("pandoc.epub")).unwrap()).unwrap();
    assert!(book.from_contents);
    assert_eq!(book.author.as_deref(), Some("Mara Quill"));
}

#[test]
fn an_opening_set_in_small_caps_by_the_ebook_becomes_plain() {
    let bytes = epub(&[
        ("OEBPS/content.opf", &opf(&["a.xhtml"], false, "")),
        (
            "OEBPS/a.xhtml",
            &xhtml(
                r#"<h1>Fog</h1><p>“T<span class="smallcaps">he lamp had been</span> lit,” she said of the <span class="sc">Board</span>.</p><p>Later the <span class="sc">Board</span> met.</p>"#,
            ),
        ),
    ]);
    let parsed = parse(&bytes, None);
    let html = chapter_html(&parsed, "Fog");
    assert!(html.starts_with("<p>\u{201c}The lamp had been lit,\u{201d} she said of the <span style=\"font-variant: small-caps\">Board</span>.</p>"), "{html}");
    assert!(html
        .contains("<p>Later the <span style=\"font-variant: small-caps\">Board</span> met.</p>"));
    let mut pieces = vec![
        Piece::Text("Long opening ".into(), Marks::default()),
        Piece::Text(
            "SC".into(),
            Marks {
                small_caps: true,
                ..Marks::default()
            },
        ),
    ];
    plain_lead_in(&mut pieces);
    assert!(matches!(&pieces[1], Piece::Text(_, m) if m.small_caps));
}

#[test]
#[ignore]
fn dump_dir() {
    let dir = std::env::var("ARNORA_EPUB_DIR").unwrap();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let p = parse_manuscript(&path, None).unwrap();
        println!(
            "==== {} : {} / {:?}",
            path.display(),
            p.book.title,
            p.book.author
        );
        for s in &p.preview.sections {
            println!("  {:?} {} ({} words)", s.role, s.title, s.word_count);
        }
        println!(
            "  matter {:?}",
            p.matter.iter().map(|m| m.kind).collect::<Vec<_>>()
        );
    }
}
