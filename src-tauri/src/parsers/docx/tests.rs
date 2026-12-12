use std::io::Write;
use std::path::PathBuf;

use super::read::{is_break_marker, Marks, ParaKind};
use super::*;
use crate::db::publish::{MatterKind, Placement};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/docx")
        .join(name)
}

/// A minimal package: `[Content_Types].xml`, relationships and the parts given.
fn package(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, body) in parts {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }
    buf.into_inner()
}

fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    )
}

fn docx(body: &str, styles: &str) -> Vec<u8> {
    package(&[
        ("word/document.xml", &document(body)),
        (
            "word/styles.xml",
            &format!(r#"<w:styles xmlns:w="{W}">{styles}</w:styles>"#),
        ),
    ])
}

fn parse(bytes: &[u8], options: Option<&DocxOptions>) -> ParsedDocx {
    parse_docx_bytes(bytes, "Fallback", options).unwrap()
}

fn p(style: &str, text: &str) -> String {
    let ppr = if style.is_empty() {
        String::new()
    } else {
        format!(r#"<w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#)
    };
    format!(r#"<w:p>{ppr}<w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn heading_styles() -> String {
    let mut out = String::new();
    for n in 1..=3 {
        out.push_str(&format!(
            r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:pPr><w:outlineLvl w:val="{}"/></w:pPr></w:style>"#,
            n - 1
        ));
    }
    out.push_str(
        r#"<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/></w:style>"#,
    );
    out
}

fn prose_of(parsed: &ParsedDocx, chapter: &str) -> Vec<String> {
    let id = parsed
        .chapters
        .iter()
        .find(|c| c.title == chapter)
        .unwrap_or_else(|| panic!("no chapter {chapter}"))
        .id;
    parsed
        .scenes
        .iter()
        .filter(|s| s.chapter_id == id)
        .map(|s| s.html.clone())
        .collect()
}

fn titles(parsed: &ParsedDocx) -> Vec<(String, bool)> {
    parsed
        .chapters
        .iter()
        .map(|c| (c.title.clone(), c.is_part))
        .collect()
}

// ============================================================================
// Real packages: Word (python-docx's Word template) and LibreOffice
// ============================================================================

fn check_lantern_keeper(parsed: &ParsedDocx) {
    let preview = &parsed.preview;
    assert_eq!(parsed.book.title, "The Lantern Keeper");
    assert_eq!(parsed.source_kind, SourceKind::Docx);
    assert_eq!(
        titles(parsed),
        vec![
            ("Part One: Autumn".into(), true),
            ("The Mill".into(), false),
            ("The Road".into(), false),
            ("Part Two: Winter".into(), true),
            ("Snow".into(), false),
        ]
    );
    assert_eq!(
        (
            preview.part_count,
            preview.chapter_count,
            preview.scene_count
        ),
        (2, 3, 5)
    );
    let roles: Vec<(u8, HeadingRole, u32)> = preview
        .levels
        .iter()
        .map(|l| (l.level, l.role, l.count))
        .collect();
    assert_eq!(
        roles,
        vec![
            (0, HeadingRole::BookTitle, 1),
            (1, HeadingRole::Part, 2),
            (2, HeadingRole::Chapter, 3),
        ]
    );
    assert_eq!(preview.levels[1].label, "Heading 1");
    assert_eq!(preview.front_matter_paragraphs, 2);
    assert!(!preview.front_matter_kept);
    assert_eq!(preview.skipped_part_paragraphs, 1);
    assert_eq!(preview.multi_blank_runs, 1);

    let mill = prose_of(parsed, "The Mill");
    assert_eq!(mill.len(), 2);
    assert!(mill[0].starts_with("<p>The mill wheel turned <em>slowly</em>, and the <span style=\"font-variant: small-caps\">Lantern Guild</span> kept <strong>watch</strong>.</p>"), "{}", mill[0]);
    assert!(mill[0].contains("Who's there?"));
    assert!(mill[1]
        .contains("<blockquote><p><em>Light the lamps, keep the road.</em></p></blockquote>"));
    assert!(
        mill[1].contains(
            "<ol><li><p>First, find oil.</p></li><li><p>Second, find wicks.</p></li></ol>"
        ),
        "{}",
        mill[1]
    );
    let road = prose_of(parsed, "The Road");
    assert_eq!(road[0], "<p>Line one<br>line two</p>");
    let snow = prose_of(parsed, "Snow");
    assert_eq!(snow.len(), 1);
    assert!(snow[0].contains("<u>not</u>") && snow[0].contains("<s>hard</s>"));
    let mill_scenes: Vec<&str> = parsed
        .scenes
        .iter()
        .filter(|s| s.chapter_id == parsed.chapters[1].id)
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(mill_scenes, vec!["Scene 1", "Scene 2"]);
}

#[test]
fn imports_a_word_file() {
    let parsed = parse_docx(fixture("word-style.docx"), None).unwrap();
    check_lantern_keeper(&parsed);
}

#[test]
fn imports_a_libreoffice_file() {
    check_lantern_keeper(&parse_docx(fixture("libreoffice.docx"), None).unwrap());
}

#[test]
fn options_change_the_mapping() {
    let options = DocxOptions {
        blank_line_break: 2,
        keep_front_matter: true,
        ..DocxOptions::default()
    };
    let parsed = parse_docx(fixture("word-style.docx"), Some(&options)).unwrap();
    assert_eq!(parsed.chapters[0].title, "Front Matter");
    assert!(parsed.preview.front_matter_kept);
    assert_eq!(prose_of(&parsed, "Snow").len(), 2);
    // The preview reports the options it used, detected roles filled in.
    assert_eq!(
        parsed.preview.options.heading_roles.get(&2),
        Some(&HeadingRole::Chapter)
    );

    // Heading 1 as chapters, Heading 2 as scene titles.
    let mut roles = BTreeMap::new();
    roles.insert(1, HeadingRole::Chapter);
    roles.insert(2, HeadingRole::Scene);
    roles.insert(7, HeadingRole::Part); // not in the file: dropped
    let options = DocxOptions {
        heading_roles: roles,
        ..DocxOptions::default()
    };
    let parsed = parse_docx(fixture("word-style.docx"), Some(&options)).unwrap();
    assert_eq!(
        titles(&parsed),
        vec![
            ("Part One: Autumn".into(), false),
            ("Part Two: Winter".into(), false)
        ]
    );
    assert!(!parsed.preview.options.heading_roles.contains_key(&7));
    let scene_titles: Vec<&str> = parsed.scenes.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        scene_titles,
        vec![
            "Scene 1",
            "Chapter 1: The Mill",
            "Scene 3",
            "Chapter 2: The Road",
            "Scene 5",
            "Chapter 3: Snow"
        ]
    );

    let preview = preview(fixture("word-style.docx"), None).unwrap();
    assert_eq!(preview.chapter_count, 3);
}

// ============================================================================
// Google Docs downloads: few styles, direct formatting, `w:val="1"` toggles
// ============================================================================

#[test]
fn imports_a_google_docs_download() {
    let run = |text: &str, rpr: &str| {
        format!(
            r#"<w:r><w:rPr>{rpr}<w:rtl w:val="0"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#
        )
    };
    let heading = |style: &str, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="{style}"/><w:keepNext w:val="0"/></w:pPr><w:bookmarkStart w:colFirst="0" w:colLast="0" w:name="_abc" w:id="0"/><w:bookmarkEnd w:id="0"/>{}</w:p>"#,
            run(text, r#"<w:b w:val="0"/>"#)
        )
    };
    let para = |runs: &[String]| {
        format!(
            r#"<w:p><w:pPr><w:spacing w:line="480" w:lineRule="auto"/><w:ind w:firstLine="720"/><w:rPr/></w:pPr>{}</w:p>"#,
            runs.concat()
        )
    };
    let body = [
        heading("Title", "Salt and Lantern"),
        heading("Heading1", "One"),
        para(&[
            run("She ", ""),
            run("never", r#"<w:i w:val="1"/>"#),
            run(" looked ", ""),
            run("back", r#"<w:i w:val="1"/><w:b w:val="1"/>"#),
            run(".", ""),
        ]),
        para(&[run("&lt;3 &amp; more&gt;", "")]),
        para(&[run("~", "")]),
        para(&[run("Later.", r#"<w:i w:val="0"/>"#)]),
        r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#.to_string(),
        heading("Heading1", "Two"),
        para(&[run("End.", "")]),
    ]
    .concat();
    let styles = format!(
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="normal"/></w:style>{}"#,
        heading_styles()
    );
    let parsed = parse(&docx(&body, &styles), None);
    assert_eq!(parsed.book.title, "Salt and Lantern");
    assert_eq!(
        titles(&parsed),
        vec![("One".into(), false), ("Two".into(), false)]
    );
    let one = prose_of(&parsed, "One");
    assert_eq!(
        one,
        vec![
            "<p>She <em>never</em> looked <strong><em>back</em></strong>.</p><p>&lt;3 &amp; more&gt;</p>",
            "<p>Later.</p>"
        ]
    );
    assert_eq!(prose_of(&parsed, "Two"), vec!["<p>End.</p>"]);
    // A single untitled scene takes the chapter's title.
    assert_eq!(parsed.scenes.last().unwrap().title, "Two");
}

// ============================================================================
// Classification
// ============================================================================

#[test]
fn finds_chapters_from_text_when_there_are_no_heading_styles() {
    let body = [
        p("", "My Novel"),
        p("", "Part One"),
        p("", "Chapter One"),
        p("", "It began."),
        p("", "2"),
        p("", "It went on."),
        p("", "Epilogue"),
        p("", "It ended."),
        p("", "Chapter"),
    ]
    .concat();
    let parsed = parse(&docx(&body, ""), None);
    assert!(parsed.preview.headings_from_text);
    assert_eq!(
        titles(&parsed),
        vec![
            ("Part One".into(), true),
            ("Chapter One".into(), false),
            ("2".into(), false),
            ("Epilogue".into(), false),
        ]
    );
    let labels: Vec<&str> = parsed
        .preview
        .levels
        .iter()
        .map(|l| l.label.as_str())
        .collect();
    assert_eq!(labels, vec!["Part lines", "Chapter lines"]);
    // A lone word "Chapter" is prose, and "My Novel" is front matter.
    assert_eq!(
        prose_of(&parsed, "Epilogue"),
        vec!["<p>It ended.</p><p>Chapter</p>"]
    );
    assert_eq!(parsed.book.title, "Fallback");
}

#[test]
fn a_file_without_any_headings_is_one_chapter() {
    let parsed = parse(
        &docx(&[p("", "Just prose."), p("", "More.")].concat(), ""),
        None,
    );
    assert_eq!(titles(&parsed), vec![("Fallback".into(), false)]);
    assert!(parsed.preview.front_matter_kept);
    assert_eq!(parsed.preview.word_count, 3);

    let empty = parse(&docx("", ""), None);
    assert!(empty.chapters.is_empty());
    assert!(empty.scenes.is_empty());
}

#[test]
fn heading_levels_get_sensible_default_roles() {
    let styles = heading_styles();
    // As many Heading 1 as Heading 2: chapters with scene titles.
    let body = [
        p("Heading1", "One"),
        p("Heading2", "Dawn"),
        p("", "a"),
        p("Heading1", "Two"),
        p("Heading2", "Dusk"),
        p("", "b"),
        p("Heading3", "Aside"),
        p("", "c"),
    ]
    .concat();
    let parsed = parse(&docx(&body, &styles), None);
    let roles: Vec<HeadingRole> = parsed.preview.levels.iter().map(|l| l.role).collect();
    assert_eq!(
        roles,
        vec![HeadingRole::Chapter, HeadingRole::Scene, HeadingRole::Text]
    );
    assert_eq!(
        prose_of(&parsed, "Two"),
        vec!["<p>b</p><h3>Aside</h3><p>c</p>"]
    );
    let scene_titles: Vec<&str> = parsed.scenes.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(scene_titles, vec!["Dawn", "Dusk"]);

    // Two Title paragraphs are structure, not the book's title.
    let body = [
        p("Title", "Book One"),
        p("Heading1", "A"),
        p("", "x"),
        p("Heading1", "B"),
        p("Title", "Book Two"),
        p("Heading1", "C"),
    ]
    .concat();
    let parsed = parse(&docx(&body, &styles), None);
    assert_eq!(parsed.preview.levels[0].role, HeadingRole::Part);
    assert_eq!(parsed.preview.part_count, 2);
}

#[test]
fn scene_headings_and_text_before_any_chapter_stay_in_front_matter() {
    let styles = heading_styles();
    let mut roles = BTreeMap::new();
    roles.insert(2, HeadingRole::Scene);
    roles.insert(3, HeadingRole::Text);
    roles.insert(1, HeadingRole::Part);
    let options = DocxOptions {
        heading_roles: roles,
        keep_front_matter: true,
        ..DocxOptions::default()
    };
    let body = [
        p("Heading2", "Orphan scene"),
        p("Heading3", "Orphan text"),
        p("Heading1", "A part"),
        p("Heading3", "Part subtitle"),
    ]
    .concat();
    let parsed = parse(&docx(&body, &styles), Some(&options));
    assert_eq!(parsed.preview.front_matter_paragraphs, 2);
    assert_eq!(parsed.preview.skipped_part_paragraphs, 1);
    assert_eq!(
        titles(&parsed),
        vec![("Fallback".into(), false), ("A part".into(), true)]
    );
    assert_eq!(
        prose_of(&parsed, "Fallback"),
        vec!["<h3>Orphan scene</h3><h3>Orphan text</h3>"]
    );
}

#[test]
fn recognises_every_kind_of_scene_break() {
    let styles = format!(
        r#"{}<w:style w:type="paragraph" w:styleId="SB"><w:name w:val="Scene Break"/></w:style><w:style w:type="paragraph" w:styleId="Ruled"><w:name w:val="Ruled"/><w:pPr><w:pBdr><w:bottom w:val="single"/></w:pBdr></w:pPr></w:style>"#,
        heading_styles()
    );
    let body = [
        p("Heading1", "Ch"),
        p("", "1"),
        p("SB", "anything"),
        p("", "2"),
        r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6"/></w:pBdr></w:pPr></w:p>"#.into(),
        p("", "3"),
        r#"<w:p><w:r><w:pict><v:rect o:hr="t"/></w:pict></w:r></w:p>"#.into(),
        p("", "4"),
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0AB"/></w:r></w:p>"#.into(),
        p("", "5"),
        p("Ruled", ""),
        p("", "6"),
        p("", "⁂"),
        p("", "7"),
        r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="nil"/></w:pBdr></w:pPr></w:p>"#.into(),
        p("", "still 7"),
    ]
    .concat();
    let parsed = parse(&docx(&body, &styles), None);
    let prose = prose_of(&parsed, "Ch");
    assert_eq!(prose.len(), 7, "{prose:?}");
    // The empty paragraph is kept as a blank line (poetry's stanza break).
    assert_eq!(prose[6], "<p>7</p><p></p><p>still 7</p>");
    assert_eq!(parsed.preview.single_blank_runs, 1);
}

#[test]
fn blank_line_breaks_are_optional() {
    let body = [
        p("Heading1", "Ch"),
        p("", "a"),
        p("", ""),
        p("", "b"),
        p("", ""),
        p("", ""),
        p("", "c"),
    ]
    .concat();
    let bytes = docx(&body, &heading_styles());
    let counts = |n: u8| {
        let options = DocxOptions {
            blank_line_break: n,
            ..DocxOptions::default()
        };
        parse(&bytes, Some(&options)).scenes.len()
    };
    assert_eq!((counts(0), counts(1), counts(2)), (1, 3, 2));
    let preview = parse(&bytes, None).preview;
    assert_eq!(
        (preview.single_blank_runs, preview.multi_blank_runs),
        (1, 1)
    );
}

#[test]
fn run_formatting_follows_style_inheritance() {
    let styles = format!(
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:u w:val="single"/></w:rPr></w:rPrDefault></w:docDefaults>{}
        <w:style w:type="paragraph" w:styleId="Base"><w:name w:val="Base"/><w:rPr><w:i/></w:rPr></w:style>
        <w:style w:type="paragraph" w:styleId="Derived"><w:name w:val="Derived"/><w:basedOn w:val="Base"/><w:rPr><w:u w:val="none"/></w:rPr></w:style>
        <w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/><w:dstrike/></w:rPr></w:style>
        <w:style w:type="paragraph" w:styleId="LoopA"><w:name w:val="Loop A"/><w:basedOn w:val="LoopB"/></w:style>
        <w:style w:type="paragraph" w:styleId="LoopB"><w:name w:val="Loop B"/><w:basedOn w:val="LoopA"/></w:style>"#,
        heading_styles()
    );
    let body = [
        p("Heading1", "Ch"),
        r#"<w:p><w:pPr><w:pStyle w:val="Derived"/></w:pPr><w:r><w:t>slanted </w:t></w:r><w:r><w:rPr><w:rStyle w:val="Strong"/></w:rPr><w:t>loud</w:t></w:r><w:r><w:rPr><w:i w:val="false"/></w:rPr><w:t> upright</w:t></w:r></w:p>"#.into(),
        p("LoopA", "loops are fine"),
        r#"<w:p><w:r><w:rPr><w:strike w:val="off"/><w:smallCaps w:val="0"/></w:rPr><w:t>plain underlined</w:t></w:r><w:r><w:tab/><w:t>tabbed</w:t></w:r></w:p>"#.into(),
    ]
    .concat();
    let parsed = parse(&docx(&body, &styles), None);
    assert_eq!(
        prose_of(&parsed, "Ch"),
        vec!["<p><em>slanted </em><strong><em><s>loud</s></em></strong> upright</p><p><u>loops are fine</u></p><p><u>plain underlined tabbed</u></p>"]
    );
}

#[test]
fn drops_tracked_deletions_comments_notes_images_and_contents() {
    let styles = format!(
        r#"{}<w:style w:type="paragraph" w:styleId="TOC1"><w:name w:val="toc 1"/></w:style>"#,
        heading_styles()
    );
    let body = [
        r#"<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Table of Contents"/></w:docPartObj></w:sdtPr><w:sdtContent><w:p><w:r><w:t>Contents</w:t></w:r></w:p></w:sdtContent></w:sdt>"#.to_string(),
        p("TOC1", "Chapter One .... 1"),
        p("Heading1", "Ch"),
        r#"<w:p><w:r><w:t>Kept </w:t></w:r><w:ins w:id="1"><w:r><w:t>inserted</w:t></w:r></w:ins><w:del w:id="2"><w:r><w:delText>deleted</w:delText></w:r></w:del><w:commentRangeStart w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:drawing/></w:r><w:r><w:pict><v:shape/></w:pict></w:r><w:r><mc:AlternateContent><mc:Choice><w:drawing/></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:hyperlink><w:r><w:t> linked</w:t></w:r></w:hyperlink><w:sdt><w:sdtContent><w:r><w:t> field</w:t></w:r></w:sdtContent></w:sdt><w:moveFrom><w:r><w:t>gone</w:t></w:r></w:moveFrom><mc:AlternateContent><mc:Choice><w:r><w:t> choice</w:t></w:r></mc:Choice><mc:Fallback><w:r><w:t> fallback</w:t></w:r></mc:Fallback></mc:AlternateContent></w:p>"#.into(),
        r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#.into(),
        r#"<w:sdt><w:sdtContent><w:p><w:r><w:t>in a control</w:t></w:r></w:p></w:sdtContent></w:sdt>"#.into(),
        r#"<w:ins><w:p><w:r><w:t>inserted paragraph</w:t></w:r></w:p></w:ins><w:del><w:p><w:r><w:t>deleted paragraph</w:t></w:r></w:p></w:del>"#.into(),
        r#"<w:customXml><w:p><w:r><w:t>custom</w:t></w:r></w:p></w:customXml><mc:AlternateContent><mc:Choice><w:p><w:r><w:t>alt</w:t></w:r></w:p></mc:Choice></mc:AlternateContent>"#.into(),
        r#"<w:p><w:r><w:t>a</w:t><w:br/><w:t>b</w:t><w:br w:type="page"/><w:cr/><w:t>c</w:t><w:noBreakHyphen/><w:softHyphen/><w:t>d</w:t></w:r></w:p>"#.into(),
    ]
    .concat();
    let parsed = parse(&docx(&body, &styles), None);
    assert_eq!(
        prose_of(&parsed, "Ch"),
        vec!["<p>Kept inserted linked field choice</p><p>cell</p><p>in a control</p><p>inserted paragraph</p><p>custom</p><p>alt</p><p>a<br>b<br>c-\u{ad}d</p>"]
    );
    let d = parsed.preview.dropped;
    assert_eq!(
        (d.tracked_changes, d.comments, d.notes, d.images, d.tables),
        (5, 1, 1, 3, 1)
    );
    assert_eq!(parsed.preview.front_matter_paragraphs, 0);
}

#[test]
fn lists_follow_their_numbering_format() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#
    );
    let item = |num: &str, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="{num}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let body = [
        p("Heading1", "Ch"),
        item("1", "dot"),
        item("2", "one"),
        item("0", "not a list"),
        item("9", "unknown list"),
    ]
    .concat();
    let bytes = package(&[
        ("word/document.xml", &document(&body)),
        (
            "word/styles.xml",
            &format!(r#"<w:styles xmlns:w="{W}">{}</w:styles>"#, heading_styles()),
        ),
        ("word/numbering.xml", &numbering),
    ]);
    assert_eq!(
        prose_of(&parse(&bytes, None), "Ch"),
        vec!["<ul><li><p>dot</p></li></ul><ol><li><p>one</p></li></ol><p>not a list</p><ul><li><p>unknown list</p></li></ul>"]
    );
}

#[test]
fn reads_the_main_part_and_title_from_package_metadata() {
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="/custom/main.xml"/></Relationships>"#;
    let core = r#"<cp:coreProperties xmlns:cp="c" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>  Core   Title </dc:title></cp:coreProperties>"#;
    let bytes = package(&[
        ("_rels/.rels", rels),
        ("custom/main.xml", &document(&p("", "Hello"))),
        ("docProps/core.xml", core),
    ]);
    let parsed = parse(&bytes, None);
    assert_eq!(parsed.book.title, "Core Title");
    assert_eq!(prose_of(&parsed, "Core Title"), vec!["<p>Hello</p>"]);
}

#[test]
fn rejects_files_that_are_not_docx() {
    let err = |bytes: &[u8]| parse_docx_bytes(bytes, "x", None).err().unwrap();
    assert!(matches!(err(b"not a zip"), DocxError::NotDocx));
    assert!(matches!(
        err(&package(&[("other.txt", "hi")])),
        DocxError::NotDocx
    ));
    assert!(err(b"x").to_string().contains(".docx"));
    let missing = parse_docx("/definitely/not/here.docx", None).err().unwrap();
    assert!(matches!(missing, DocxError::Io(_)));
    assert!(preview("/definitely/not/here.docx", None).is_err());
    assert!(DocxError::TooLarge("word/document.xml".into())
        .to_string()
        .contains("too large"));
    assert!(DocxError::Archive("bad".into()).to_string().contains("bad"));
}

#[test]
fn file_stem_names_untitled_books() {
    assert_eq!(file_stem(Path::new("/books/My Book.docx")), "My Book");
    assert_eq!(file_stem(Path::new("/")), "Untitled");
}

#[test]
fn break_markers_and_heading_lines() {
    for yes in ["***", "* * *", "#", "~", "⁂", "- - -", "o O o *", "· · ·"] {
        assert!(is_break_marker(yes), "{yes}");
    }
    for no in ["", "ooo", "Yes.", "****************** too long ***"] {
        assert!(!is_break_marker(no), "{no}");
    }
    for yes in [
        "Chapter 12",
        "CHAPTER ONE: The Mill",
        "Prologue",
        "Interlude.",
        "7",
    ] {
        assert!(chapter_line(yes), "{yes}");
    }
    for no in [
        "Chapter",
        "1234",
        "Chapters are long",
        &"Chapter x".repeat(10),
    ] {
        assert!(!chapter_line(no), "{no}");
    }
    assert!(part_line("PART II: Winter"));
    assert!(part_line("Book Two"));
    assert!(!part_line("Part"));
    assert!(!part_line("Partly cloudy"));
}

#[test]
fn marks_nest_in_a_fixed_order() {
    let all = Marks {
        bold: true,
        italic: true,
        underline: true,
        strike: true,
        small_caps: true,
    };
    let (open, close) = mark_tags(all);
    assert_eq!(
        format!("{open}x{close}"),
        "<strong><em><u><s><span style=\"font-variant: small-caps\">x</span></s></u></em></strong>"
    );
    assert_eq!(mark_tags(Marks::default()), (String::new(), String::new()));
    assert_eq!(ParaKind::Blank, ParaKind::Blank);
}

#[test]
fn options_deserialize_from_the_frontend() {
    let options: DocxOptions = serde_json::from_str(
        r#"{"heading_roles":{"1":"part","2":"chapter","0":"book_title"},"blank_line_break":2}"#,
    )
    .unwrap();
    assert_eq!(options.heading_roles.get(&1), Some(&HeadingRole::Part));
    assert_eq!(options.blank_line_break, 2);
    assert!(!options.keep_front_matter);
    let empty: DocxOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, DocxOptions::default());
}

#[test]
fn numbered_chapter_prefixes_are_left_to_the_template() {
    for (heading, title) in [
        ("Chapter 1: The Mill", "The Mill"),
        ("CHAPTER ONE \u{2014} Snow", "Snow"),
        ("Chapter 12. Home", "Home"),
        ("Chapter 3", "Chapter 3"),
        ("Chapter Three:", "Chapter Three:"),
        ("Chapter and verse: a study", "Chapter and verse: a study"),
        ("Prologue: Dawn", "Prologue: Dawn"),
        ("Chapter", "Chapter"),
    ] {
        assert_eq!(chapter_title(heading), title, "{heading}");
    }
}

// ============================================================================
// Images, captions and notes
// ============================================================================

/// A package with binary parts (images).
fn package_bytes(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, body) in parts {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
    }
    buf.into_inner()
}

const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

fn drawing(rel: &str, descr: &str, cx: u64) -> String {
    format!(
        r#"<w:r><w:drawing><wp:inline xmlns:wp="wp"><wp:extent cx="{cx}" cy="914400"/><wp:docPr id="1" name="Picture 1" descr="{descr}"/><a:graphic xmlns:a="a"><a:graphicData><pic:pic xmlns:pic="pic"><pic:blipFill><a:blip xmlns:r="r" r:embed="{rel}"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}

/// Notes with their runs as raw XML.
fn notes_part(tag: &str, notes: &[(&str, &str)]) -> String {
    let body: String = notes
        .iter()
        .map(|(id, runs)| {
            format!(r#"<w:{tag} w:id="{id}"><w:p><w:r><w:{tag}Ref/></w:r>{runs}</w:p></w:{tag}>"#)
        })
        .collect();
    format!(
        r#"<w:{tag}s xmlns:w="{W}"><w:{tag} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{tag}>{body}</w:{tag}s>"#
    )
}

fn nonfiction_docx() -> Vec<u8> {
    let styles = format!(
        r#"{}<w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/></w:style>"#,
        heading_styles()
    );
    let body = [
        p("Heading1", "The Harbour"),
        r#"<w:p><w:r><w:t>Ships came in.</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:t xml:space="preserve"> Then more.</w:t></w:r><w:r><w:endnoteReference w:id="2"/></w:r><w:r><w:footnoteReference w:id="99"/></w:r></w:p>"#.to_string(),
        format!("<w:p>{}</w:p>", drawing("rIdImg", "A map of the &quot;old&quot; harbour", 2_743_200)),
        p("Caption", "Figure 1. The harbour in 1820."),
        p("Heading2", "Trade"),
        format!(r#"<w:p><w:r><w:t>Text with a picture</w:t></w:r>{}</w:p>"#, drawing("rIdImg", "", 0)),
        p("Heading3", "Salt"),
        format!("<w:p>{}{}{}</w:p>", drawing("rIdGif", "", 0), drawing("rIdWeb", "", 0), drawing("rIdNone", "", 0)),
        p("Caption", "A caption with no picture before it"),
    ]
    .concat();
    let rels = format!(
        r#"<Relationships><Relationship Id="rIdImg" Type="{REL_IMAGE}" Target="media/image1.png"/><Relationship Id="rIdGif" Type="{REL_IMAGE}" Target="/word/media/image2.gif"/><Relationship Id="rIdWeb" Type="{REL_IMAGE}" Target="https://example.com/x.png" TargetMode="External"/></Relationships>"#
    );
    package_bytes(&[
        ("word/document.xml", document(&body).into_bytes()),
        ("word/styles.xml", format!(r#"<w:styles xmlns:w="{W}">{styles}</w:styles>"#).into_bytes()),
        ("word/_rels/document.xml.rels", rels.into_bytes()),
        ("word/media/image1.png", crate::test_images::png(40, 20, (10, 10, 10))),
        ("word/media/image2.gif", b"GIF89a....".to_vec()),
        ("word/footnotes.xml", notes_part("footnote", &[("1", r#"<w:r><w:t xml:space="preserve"> Port </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>records</w:t></w:r>"#)]).into_bytes()),
        ("word/endnotes.xml", notes_part("endnote", &[("2", r#"<w:r><w:t xml:space="preserve"> See the ledger.</w:t></w:r>"#)]).into_bytes()),
    ])
}

#[test]
fn images_captions_and_notes_come_through() {
    let options = DocxOptions {
        heading_roles: [
            (1, HeadingRole::Chapter),
            (2, HeadingRole::Text),
            (3, HeadingRole::Text),
        ]
        .into(),
        ..DocxOptions::default()
    };
    let parsed = parse(&nonfiction_docx(), Some(&options));
    assert_eq!(parsed.images.len(), 1, "the image is stored once");
    let image = &parsed.images[0];
    assert_eq!(image.media_type, "image/png");
    assert_eq!(image.name, "image1.png");
    let html = prose_of(&parsed, "The Harbour").join("");
    let id = image.id;
    assert!(
        html.contains("<p>Ships came in.<arnora-note>Port <em>records</em></arnora-note> Then more.<arnora-note>See the ledger.</arnora-note></p>"),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            "<figure><img src=\"asset:{id}\" alt=\"A map of the &quot;old&quot; harbour\" data-width-in=\"3.00\"/><figcaption>Figure 1. The harbour in 1820.</figcaption></figure>"
        )),
        "{html}"
    );
    // Subheadings keep their levels; text beside a picture stays a paragraph.
    assert!(
        html.contains("<h3>Trade</h3><p>Text with a picture</p><figure>"),
        "{html}"
    );
    assert!(html.contains("<h4>Salt</h4>"), "{html}");
    assert!(
        html.contains("<p>A caption with no picture before it</p>"),
        "{html}"
    );
    let d = parsed.preview.dropped;
    // An unknown note, a GIF, a linked web image and a missing relationship.
    assert_eq!((d.notes, d.images), (1, 3));
    assert_eq!(
        (parsed.preview.image_count, parsed.preview.note_count),
        (1, 2)
    );
}

#[test]
fn an_image_only_paragraph_in_the_old_picture_format_is_read() {
    let body = format!(
        r#"{}<w:p><w:r><w:pict><v:shape><v:imagedata xmlns:r="r" r:id="rIdImg"/></v:shape></w:pict></w:r></w:p><w:p><w:r><mc:AlternateContent><mc:Choice>{}</mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r></w:p>"#,
        p("Heading1", "Ch"),
        drawing("rIdImg", "", 0)
            .trim_start_matches("<w:r>")
            .trim_end_matches("</w:r>")
    );
    let rels = format!(
        r#"<Relationships><Relationship Id="rIdImg" Type="{REL_IMAGE}" Target="../word/media/a.png"/></Relationships>"#
    );
    let bytes = package_bytes(&[
        ("word/document.xml", document(&body).into_bytes()),
        (
            "word/styles.xml",
            format!(r#"<w:styles xmlns:w="{W}">{}</w:styles>"#, heading_styles()).into_bytes(),
        ),
        ("word/_rels/document.xml.rels", rels.into_bytes()),
        (
            "word/media/a.png",
            crate::test_images::png(8, 8, (200, 200, 200)),
        ),
    ]);
    let parsed = parse(&bytes, None);
    let html = prose_of(&parsed, "Ch").join("");
    assert_eq!(html.matches("<figure>").count(), 2, "{html}");
    assert_eq!(parsed.preview.dropped.images, 0);
}

#[test]
fn word_matter_sections_become_matter_pages() {
    let long = "The keeper climbed the stairs and counted the hours. ".repeat(20);
    let body = [
        p("Heading1", "The Lantern Ledger"),
        p("", "by Mara Quill"),
        p("Heading1", "Copyright"),
        p("", "Copyright \u{a9} 2031 Mara Quill. All rights reserved."),
        p("Heading1", "Dedication"),
        p("", "For the harbour keepers."),
        p("Heading1", "Table of Contents"),
        p("", "Chapter One"),
        p("Heading1", "Chapter One"),
        p("", &long),
        p("Heading1", "Chapter Two"),
        p("", &long),
        p("Heading1", "Also by Mara Quill"),
        p("", "The Salt Road"),
        p("Heading1", "Join the Newsletter"),
        p("", "Sign up for a free story."),
    ]
    .concat();
    let parsed = parse(&docx(&body, &heading_styles()), None);
    assert_eq!(parsed.book.title, "The Lantern Ledger");
    assert_eq!(parsed.book.author.as_deref(), Some("Mara Quill"));
    assert_eq!(
        titles(&parsed),
        vec![("Chapter One".into(), false), ("Chapter Two".into(), false)]
    );
    let kinds: Vec<(MatterKind, Placement)> = parsed
        .matter
        .iter()
        .map(|m| (m.kind, m.placement))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (MatterKind::Title, Placement::Front),
            (MatterKind::Copyright, Placement::Front),
            (MatterKind::Dedication, Placement::Front),
            (MatterKind::Contents, Placement::Front),
            (MatterKind::AlsoBy, Placement::Back),
            (MatterKind::Newsletter, Placement::Back),
        ]
    );
    // The contents are built from the chapters, so the file's list isn't kept.
    assert_eq!(parsed.matter[3].content_html, "");
    assert_eq!(parsed.matter[4].content_html, "<p>The Salt Road</p>");
    assert_eq!(parsed.preview.sections.len(), 8);
}

#[test]
fn matter_between_chapters_keeps_its_usual_place() {
    let long = "The keeper climbed the stairs and counted the hours. ".repeat(20);
    let body = [
        p("Heading1", "Chapter One"),
        p("", &long),
        p("Heading1", "Acknowledgements"),
        p("", "Thanks to the crew."),
        p("Heading1", "Chapter Two"),
        p("", &long),
    ]
    .concat();
    let parsed = parse(&docx(&body, &heading_styles()), None);
    assert_eq!(parsed.matter.len(), 1);
    assert_eq!(parsed.matter[0].placement, Placement::Back);
    assert_eq!(parsed.book.author, None);
}

/// A Word file that opens with a page holding only a picture, anchored the
/// way Google Docs writes it, inside an empty Heading 1 with a page break.
fn cover_docx(before: &str, about_photo: bool) -> Vec<u8> {
    cover_docx_with(before, "", about_photo)
}

fn cover_docx_with(before: &str, after_picture: &str, about_photo: bool) -> Vec<u8> {
    let anchored = drawing("rIdImg", "", 5_100_761)
        .replace("<wp:inline", "<wp:anchor")
        .replace("</wp:inline>", "</wp:anchor>");
    let photo = if about_photo {
        format!("<w:p>{}</w:p>", drawing("rIdPhoto", "The author", 0))
    } else {
        String::new()
    };
    let body = [
        before.to_string(),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:br w:type="page"/></w:r>{anchored}</w:p>"#
        ),
        after_picture.to_string(),
        p("Heading1", "Dedication"),
        p("", "For the keepers of small lights."),
        p("Heading1", "Chapter One"),
        p("", "The lamp was lit."),
        p("Heading1", "About the Author"),
        photo,
        p("", "Mara Quill lives by the sea."),
    ]
    .concat();
    let rels = format!(
        r#"<Relationships><Relationship Id="rIdImg" Type="{REL_IMAGE}" Target="media/cover.png"/><Relationship Id="rIdPhoto" Type="{REL_IMAGE}" Target="media/photo.png"/></Relationships>"#
    );
    package_bytes(&[
        ("word/document.xml", document(&body).into_bytes()),
        (
            "word/styles.xml",
            format!(r#"<w:styles xmlns:w="{W}">{}</w:styles>"#, heading_styles()).into_bytes(),
        ),
        ("word/_rels/document.xml.rels", rels.into_bytes()),
        (
            "word/media/cover.png",
            crate::test_images::png(20, 30, (200, 40, 40)),
        ),
        (
            "word/media/photo.png",
            crate::test_images::png(10, 10, (40, 40, 200)),
        ),
    ])
}

/// The opening picture, then a title page written as text.
fn cover_docx_after_title() -> Vec<u8> {
    let title = [
        p("Heading1", "Title Page"),
        p("", "The Lantern Ledger"),
        p("", "Mara Quill"),
    ]
    .concat();
    cover_docx_with("", &title, false)
}

#[test]
fn a_picture_alone_on_the_first_page_is_the_title_page() {
    let parsed = parse(&cover_docx("", false), None);
    assert_eq!(parsed.cover, None);
    let id = parsed.images[0].id;
    assert_eq!(parsed.images[0].name, "cover.png");
    assert_eq!(
        parsed.preview.cover_picture,
        Some(super::FoundPicture {
            name: "cover.png".into(),
            width_px: 20,
            height_px: 30,
        })
    );
    // It isn't text before the first chapter, and it isn't in the prose.
    assert_eq!(parsed.preview.front_matter_paragraphs, 0);
    assert!(!parsed.chapters.iter().any(|c| c.title == "Front Matter"));
    assert!(!parsed.scenes.iter().any(|s| s.html.contains("<figure>")));
    let kinds: Vec<_> = parsed
        .matter
        .iter()
        .map(|m| (m.kind, m.placement, m.position))
        .collect();
    assert_eq!(
        kinds,
        [
            (MatterKind::Title, Placement::Front, 0),
            (MatterKind::Dedication, Placement::Front, 1),
            (MatterKind::AboutAuthor, Placement::Back, 0)
        ]
    );
    assert!(parsed.matter[0]
        .content_html
        .contains(&format!("asset:{id}")));
    assert_eq!(
        parsed.preview.options.cover_picture,
        CoverPicture::TitlePage
    );
}

#[test]
fn a_title_page_picture_fills_a_title_page_found_in_the_text() {
    let parsed = parse(&cover_docx_after_title(), None);
    let titles: Vec<_> = parsed
        .matter
        .iter()
        .filter(|m| m.kind == MatterKind::Title)
        .collect();
    assert_eq!(titles.len(), 1);
    assert!(titles[0].content_html.starts_with("<figure>"));
}

#[test]
fn the_opening_picture_can_be_the_cover() {
    let options = DocxOptions {
        cover_picture: CoverPicture::Cover,
        ..DocxOptions::default()
    };
    let parsed = parse(&cover_docx("", false), Some(&options));
    let cover = parsed.cover.expect("the opening picture is the cover");
    assert!(parsed.images.iter().any(|i| i.id == cover));
    assert_eq!(parsed.matter[0].kind, MatterKind::Dedication);
}

#[test]
fn the_opening_picture_can_be_a_picture_page_or_left_out() {
    let page = DocxOptions {
        cover_picture: CoverPicture::Page,
        ..DocxOptions::default()
    };
    let parsed = parse(&cover_docx("", false), Some(&page));
    assert_eq!(parsed.cover, None);
    let id = parsed.images[0].id;
    let first = &parsed.matter[0];
    assert_eq!(
        (
            first.kind,
            first.placement,
            first.position,
            first.title.as_deref()
        ),
        (MatterKind::Custom, Placement::Front, 0, None)
    );
    assert_eq!(
        first.content_html,
        format!("<figure><img src=\"asset:{id}\" alt=\"\" data-width-in=\"5.58\"/></figure>")
    );
    assert_eq!(
        (parsed.matter[1].kind, parsed.matter[1].position),
        (MatterKind::Dedication, 1)
    );

    let skip = DocxOptions {
        cover_picture: CoverPicture::Skip,
        ..DocxOptions::default()
    };
    let parsed = parse(&cover_docx("", false), Some(&skip));
    assert_eq!(parsed.cover, None);
    assert!(parsed.images.is_empty());
    assert!(
        parsed.preview.cover_picture.is_some(),
        "still shown in the preview"
    );
    assert_eq!(parsed.matter[0].kind, MatterKind::Dedication);
}

#[test]
fn a_picture_after_opening_text_is_not_the_cover() {
    let parsed = parse(
        &cover_docx(&p("", "A note before the picture."), false),
        None,
    );
    assert_eq!(parsed.cover, None);
    assert_eq!(parsed.preview.cover_picture, None);
    assert_eq!(parsed.preview.front_matter_paragraphs, 2);
}

#[test]
fn pictures_on_matter_pages_are_kept() {
    let parsed = parse(&cover_docx("", true), None);
    let photo = parsed
        .images
        .iter()
        .find(|i| i.name == "photo.png")
        .unwrap();
    let about = parsed
        .matter
        .iter()
        .find(|m| m.kind == MatterKind::AboutAuthor)
        .unwrap();
    assert!(about.content_html.contains(&format!("asset:{}", photo.id)));
    assert_eq!(parsed.images.len(), 2);
}
