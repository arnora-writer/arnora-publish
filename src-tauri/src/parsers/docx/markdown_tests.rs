use std::path::PathBuf;

use super::super::{parse_manuscript, parse_markdown_manuscript_text, DocxOptions, HeadingRole};
use super::*;
use crate::db::publish::{MatterKind, Placement};
use crate::db::SourceKind;
use crate::parsers::matter::SectionRole;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn manuscript_path() -> PathBuf {
    fixtures().join("markdown/manuscript.md")
}

fn ctx() -> Inlines<'static> {
    Inlines {
        dropped: Dropped::default(),
        notes: HashMap::new(),
        base: None,
        images: Vec::new(),
        in_note: false,
    }
}

fn pieces(text: &str) -> Vec<Piece> {
    inline_pieces(text, &mut ctx())
}

fn plain(text: &str) -> Piece {
    Piece::Text(text.to_string(), Marks::default())
}

fn marked(text: &str, f: fn(&mut Marks)) -> Piece {
    let mut marks = Marks::default();
    f(&mut marks);
    Piece::Text(text.to_string(), marks)
}

fn kinds(text: &str) -> Vec<ParaKind> {
    read_markdown(text)
        .document
        .paragraphs
        .iter()
        .map(|p| p.kind)
        .collect()
}

#[test]
fn a_markdown_manuscript_becomes_chapters_of_prose_not_beats() {
    let parsed = parse_manuscript(manuscript_path(), None).unwrap();
    assert_eq!(parsed.book.title, "THE LAMPLIGHTER'S APPRENTICE");
    assert_eq!(parsed.source_kind, SourceKind::Markdown);
    let titles: Vec<&str> = parsed.chapters.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["The Long Street", "Weather"]);

    // `* * *` splits chapter one into two scenes; chapter two is one scene.
    assert_eq!(parsed.scenes.len(), 3);
    assert_eq!(parsed.scenes[2].title, "Weather");
    let first = parsed.scenes[0].html.as_str();
    assert!(first.starts_with("<p>The lamps on Harrow Street were lit by hand,"));
    assert!(first.contains("<em>north side first</em>"));
    assert!(first.contains("<strong>already lit</strong>"));
    let second = parsed.scenes[2].html.as_str();
    assert!(second.contains("<blockquote><p>Never trust a lamp"));

    // Word counts come from the prose, and every prose word is counted once.
    let preview = &parsed.preview;
    assert_eq!(preview.chapter_count, 2);
    assert_eq!(preview.scene_count, 3);
    let from_html: usize = parsed
        .scenes
        .iter()
        .map(|s| crate::kindling_derived::html::count_words(&s.html))
        .sum();
    assert_eq!(preview.word_count as usize, from_html);
    assert!(preview.word_count > 300, "{}", preview.word_count);

    // Title page lines before chapter one are front matter, left out by default.
    assert_eq!(preview.front_matter_paragraphs, 3);
    assert!(!preview.front_matter_kept);
    let labels: Vec<(&str, HeadingRole)> = preview
        .levels
        .iter()
        .map(|l| (l.label.as_str(), l.role))
        .collect();
    assert_eq!(
        labels,
        [
            ("Title line (#)", HeadingRole::BookTitle),
            ("## headings", HeadingRole::Chapter),
            ("### headings", HeadingRole::Scene),
        ]
    );
}

#[test]
fn the_mapping_options_apply_to_markdown_too() {
    let options = DocxOptions {
        keep_front_matter: true,
        ..DocxOptions::default()
    };
    let parsed = parse_manuscript(manuscript_path(), Some(&options)).unwrap();
    assert_eq!(parsed.chapters[0].title, "Front Matter");
    assert!(parsed.scenes[0]
        .html
        .contains("<strong>A. N. Author</strong>"));
}

#[test]
fn front_matter_names_the_book_and_author() {
    let text = "---\ntitle: Salt Roads\nauthor: ' Jo Penn '\n---\n## One\n\nText here.\n";
    let parsed = parse_markdown_manuscript_text(text, "file", None);
    assert_eq!(parsed.book.title, "Salt Roads");
    assert_eq!(parsed.book.author.as_deref(), Some("Jo Penn"));
    assert_eq!(parsed.chapters[0].title, "One");

    // Front matter with no closing line is just text and a scene break.
    let (front, body) = split_front_matter("---\ntitle: x\n");
    assert_eq!(front, FrontMatter::default());
    assert_eq!(body, "---\ntitle: x\n");
    // A byte order mark does not hide the front matter.
    let parsed = parse_markdown_manuscript_text(&format!("\u{feff}{text}"), "f", None);
    assert_eq!(parsed.book.title, "Salt Roads");
}

#[test]
fn inline_marks_follow_markdown() {
    assert_eq!(
        pieces("a *b* **c** ***d*** ~~e~~ <u>f</u>"),
        [
            plain("a "),
            marked("b", |m| m.italic = true),
            plain(" "),
            marked("c", |m| m.bold = true),
            plain(" "),
            marked("d", |m| {
                m.bold = true;
                m.italic = true
            }),
            plain(" "),
            marked("e", |m| m.strike = true),
            plain(" "),
            marked("f", |m| m.underline = true),
        ]
    );
    assert_eq!(
        pieces("_a_ __b__ <em>c</em> <b>d</b> <s>e</s>"),
        [
            marked("a", |m| m.italic = true),
            plain(" "),
            marked("b", |m| m.bold = true),
            plain(" "),
            marked("c", |m| m.italic = true),
            plain(" "),
            marked("d", |m| m.bold = true),
            plain(" "),
            marked("e", |m| m.strike = true),
        ]
    );
}

#[test]
fn text_that_only_looks_like_markup_stays_as_typed() {
    for kept in [
        "snake_case_name",
        "2 * 3 = 6",
        "a lone * star",
        "an *unclosed emphasis",
        "four ****stars",
        "a ~single~ tilde",
        "x < y > z",
        "<span>tag</span>",
        "[not a link] (here)",
    ] {
        assert_eq!(pieces(kept), [plain(kept)], "{kept}");
    }
    assert_eq!(pieces(r"\*not italic\*"), [plain("*not italic*")]);
    assert_eq!(pieces("say `*this*` please"), [plain("say *this* please")]);
    assert_eq!(pieces("open `tick"), [plain("open `tick")]);
    assert_eq!(pieces(r"back\slash"), [plain(r"back\slash")]);
}

#[test]
fn links_keep_their_text_and_images_and_notes_are_counted() {
    let mut ctx = ctx();
    let got = inline_pieces(
        "See [the *map*](https://example.com) ![pic](a.png) here[^1] and [^2](x) [^open",
        &mut ctx,
    );
    let dropped = ctx.dropped;
    assert_eq!(
        got,
        [
            plain("See the "),
            marked("map", |m| m.italic = true),
            plain("  here and  [^open"),
        ]
    );
    assert_eq!((dropped.images, dropped.notes), (1, 2));
    assert_eq!(
        pieces("[unclosed](link"),
        [plain("[unclosed](link")],
        "no closing parenthesis"
    );
    assert_eq!(pieces("[nested [brackets"), [plain("[nested [brackets")]);
}

#[test]
fn line_breaks_and_wrapped_lines() {
    let doc = read_markdown("One line  \nnext line\\\nlast<br>after\nsoft\nwrap\n");
    let p = &doc.document.paragraphs[0];
    assert_eq!(
        p.pieces,
        [
            plain("One line"),
            Piece::Break,
            plain("next line"),
            Piece::Break,
            plain("last"),
            Piece::Break,
            plain("after\u{2028}soft\u{2028}wrap"),
        ]
    );
}

#[test]
fn blocks_are_classified() {
    let text = "Title\n=====\n\n# Head #\n\n## Chapter\n\nBody one\ncontinued.\n\n> Quote one\n> still one\n>\n> Quote two\n\n- item\n  wrapped\n* star\n+ plus\n1. first\n2) second\n\n***\n\n#\n\n___\n\n```\n*code*\n```\n\n| a | b |\n|---|---|\n| c | d |\n\n[^1]: A note.\n\n<!-- hidden\ncomment -->\n\n    indented code\n\n#hashtag\n\n";
    let doc = read_markdown(text);
    let kinds: Vec<ParaKind> = doc.document.paragraphs.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [
            ParaKind::Heading(1),
            ParaKind::Heading(1),
            ParaKind::Heading(2),
            ParaKind::Body,
            ParaKind::Quote,
            ParaKind::Quote,
            ParaKind::ListItem { ordered: false },
            ParaKind::ListItem { ordered: false },
            ParaKind::ListItem { ordered: false },
            ParaKind::ListItem { ordered: true },
            ParaKind::ListItem { ordered: true },
            ParaKind::SceneBreak,
            ParaKind::SceneBreak,
            ParaKind::SceneBreak,
            ParaKind::Body,
            ParaKind::Body,
            ParaKind::Body,
            ParaKind::Body,
            ParaKind::Body,
        ]
    );
    let texts: Vec<String> = doc.document.paragraphs.iter().map(|p| p.text()).collect();
    assert_eq!(texts[1], "Head");
    assert_eq!(texts[3], "Body one continued.");
    assert_eq!(texts[4], "Quote one still one");
    assert_eq!(texts[6], "item wrapped");
    assert_eq!(texts[14], "*code*", "fenced code is kept literally");
    assert_eq!(texts[15], "a b");
    assert_eq!(texts[16], "c d");
    assert_eq!(texts[17], "indented code");
    assert_eq!(texts[18], "#hashtag");
    assert_eq!(
        (
            doc.document.dropped.tables,
            doc.document.dropped.notes,
            doc.document.dropped.comments
        ),
        (1, 0, 1)
    );
}

#[test]
fn a_rule_right_under_a_paragraph_is_a_scene_break() {
    assert_eq!(
        kinds("Last line of a scene.\n---\nFirst of the next.\n"),
        [ParaKind::Body, ParaKind::SceneBreak, ParaKind::Body]
    );
    // So is "===" under a paragraph of several lines; under one line it is a title.
    assert_eq!(
        kinds("one\ntwo\n===\n"),
        [ParaKind::Body, ParaKind::SceneBreak]
    );
}

#[test]
fn extra_empty_lines_are_empty_paragraphs() {
    assert_eq!(
        kinds("One.\n\nTwo.\n\n\n\nThree.\n"),
        [
            ParaKind::Body,
            ParaKind::Body,
            ParaKind::Blank,
            ParaKind::Blank,
            ParaKind::Body
        ]
    );
    let text = "## One\n\nA.\n\n\nB.\n\nC.\n";
    let options = DocxOptions {
        blank_line_break: 1,
        ..DocxOptions::default()
    };
    let parsed = parse_markdown_manuscript_text(text, "f", Some(&options));
    assert_eq!(
        parsed.scenes.len(),
        2,
        "the extra empty line splits A from B"
    );
    assert_eq!(parsed.preview.single_blank_runs, 1);
}

#[test]
fn an_unclosed_comment_or_fence_keeps_its_text() {
    assert_eq!(
        read_markdown("Before <!-- never closed\n")
            .document
            .paragraphs[0]
            .text(),
        "Before <!-- never closed"
    );
    assert_eq!(
        read_markdown("```\nstill text\n").document.paragraphs[0].text(),
        "still text"
    );
}

#[test]
fn a_paragraph_of_only_an_image_is_left_out() {
    let doc = read_markdown("![cover](cover.png)\n\nText.\n");
    assert_eq!(doc.document.paragraphs.len(), 1);
    assert_eq!(doc.document.dropped.images, 1);
}

#[test]
fn the_book_title_is_only_a_lone_first_h1_over_lower_headings() {
    assert_eq!(
        kinds("# Book\n\n## One\n\nText.\n")[0],
        ParaKind::Heading(0)
    );
    // Several H1s are chapters.
    assert_eq!(
        kinds("# One\n\nText.\n\n# Two\n\nMore.\n")[0],
        ParaKind::Heading(1)
    );
    // One H1 with nothing under it is a chapter too.
    assert_eq!(kinds("# Only\n\nText.\n")[0], ParaKind::Heading(1));
    // An H1 that is not the first heading stays an H1.
    assert_eq!(
        kinds("## Intro\n\n# Later\n\nText.\n")[1],
        ParaKind::Heading(1)
    );
}

#[test]
fn chapter_lines_are_found_when_there_are_no_headings() {
    let text = "Chapter 1\n\nIt began.\n\nChapter 2\n\nIt went on.\n";
    let parsed = parse_markdown_manuscript_text(text, "Plain", None);
    assert!(parsed.preview.headings_from_text);
    assert_eq!(parsed.chapters.len(), 2);
    assert_eq!(parsed.book.title, "Plain");
    // Labels stay those of text-found chapters.
    assert_eq!(parsed.preview.levels[0].label, "Chapter lines");
}

#[test]
fn word_files_still_go_to_the_word_reader() {
    let parsed = parse_manuscript(fixtures().join("docx/word-style.docx"), None).unwrap();
    assert_eq!(parsed.source_kind, SourceKind::Docx);
    assert!(parse_manuscript(fixtures().join("missing.md"), None).is_err());
}

#[test]
fn footnotes_are_read_with_their_paragraphs() {
    let text = "# Book\n\n## One\n\nA claim.[^src] And *another*[^2] and an unknown one[^x].\n\n[^src]: The first source,\n  wrapped onto a lazy line.\n\n    A second paragraph, indented.\n\n[^2]: Short, with a ref[^src] inside.\n\nMore text after.\n";
    let doc = read_markdown(text);
    let paragraphs = &doc.document.paragraphs;
    let body = paragraphs
        .iter()
        .find(|p| p.kind == ParaKind::Body)
        .unwrap();
    let notes: Vec<&Vec<Vec<Piece>>> = body
        .pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Note(n) => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].len(), 2, "two paragraphs: {:?}", notes[0]);
    assert_eq!(
        notes[0][0],
        vec![plain("The first source,\u{2028}wrapped onto a lazy line.")]
    );
    assert_eq!(notes[0][1], vec![plain("A second paragraph, indented.")]);
    // A reference inside a note is left out, and the unknown one counted.
    assert_eq!(notes[1][0], vec![plain("Short, with a ref inside.")]);
    assert_eq!(doc.document.dropped.notes, 2);
    // The definitions aren't prose, but the line after the last one is.
    let texts: Vec<String> = paragraphs.iter().map(|p| p.text()).collect();
    assert!(texts.contains(&"More text after.".to_string()), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains("first source")));
    assert_eq!(body.text(), "A claim. And another and an unknown one.");
}

#[test]
fn images_beside_the_manuscript_become_figures() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("img")).unwrap();
    std::fs::write(
        dir.path().join("img/harbour map.png"),
        crate::test_images::png(30, 20, (0, 0, 0)),
    )
    .unwrap();
    std::fs::write(dir.path().join("img/anim.gif"), b"GIF89a").unwrap();
    let text = "## One\n\n![A map](img/harbour%20map.png \"The harbour, 1820\")\n\nText ![inline](<img/harbour map.png>) here.\n\n![web](https://example.com/a.png) ![gif](img/anim.gif) ![gone](img/missing.png)\n";
    let doc = read_markdown_in(text, Some(dir.path()));
    let kinds: Vec<ParaKind> = doc.document.paragraphs.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [
            ParaKind::Heading(2),
            ParaKind::Figure,
            ParaKind::Caption,
            ParaKind::Body,
            ParaKind::Figure,
        ]
    );
    assert_eq!(doc.document.images.len(), 1, "one file, stored once");
    let Piece::Image(image) = &doc.document.paragraphs[1].pieces[0] else {
        panic!("expected an image");
    };
    assert_eq!(image.alt, "A map");
    assert_eq!(doc.document.paragraphs[2].text(), "The harbour, 1820");
    assert_eq!(doc.document.paragraphs[3].text(), "Text here.");
    assert_eq!(doc.document.dropped.images, 3);
    // Without a folder no image can be found.
    assert_eq!(read_markdown(text).document.images.len(), 0);
}

#[test]
fn link_targets_and_percent_escapes() {
    assert_eq!(link_target("a.png"), ("a.png".into(), None));
    assert_eq!(
        link_target("<my file.png> 'Title'"),
        ("my file.png".into(), Some("Title".into()))
    );
    assert_eq!(
        link_target("a.png (Paren title)"),
        ("a.png".into(), Some("Paren title".into()))
    );
    assert_eq!(link_target("<open"), ("open".into(), None));
    assert_eq!(percent_decode("a%20b%zz%2"), "a b%zz%2");
}

#[test]
fn a_markdown_manuscript_keeps_its_images_and_notes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("p.png"),
        crate::test_images::png(10, 10, (9, 9, 9)),
    )
    .unwrap();
    let path = dir.path().join("book.md");
    std::fs::write(
        &path,
        "# Chapter\n\nText.[^1]\n\n![](p.png)\n\n[^1]: A note.\n",
    )
    .unwrap();
    let parsed = parse_manuscript(&path, None).unwrap();
    assert_eq!(parsed.images.len(), 1);
    assert_eq!(
        (parsed.preview.image_count, parsed.preview.note_count),
        (1, 1)
    );
    let html = &parsed.scenes[0].html;
    assert!(
        html.contains("<arnora-note>A note.</arnora-note>"),
        "{html}"
    );
    assert!(
        html.contains(&format!("asset:{}", parsed.images[0].id)),
        "{html}"
    );
}

/// A manuscript laid out like a finished book: title page, dedication and
/// copyright as `#` sections like the chapters, then back matter.
fn finished_book() -> String {
    let chapter =
        "The lamp room smelled of salt and brass, and the keeper counted the hours. ".repeat(30);
    format!(
        "# The Lantern Ledger\n\n**Mara Quill**\n\n*Northlight Books*\n\n---\n\n\
         # Dedication\n\n*To my wonderful family.*\n\n---\n\n\
         # Copyright\n\n*The Lantern Ledger* Copyright \u{a9} 2031 Mara Quill\n\nAll rights reserved.\n\n---\n\n\
         # Chapter 1: The Lamp Room\n\n{chapter}\n\n\
         # Chapter 2: Low Tide\n\n{chapter}\n\n\
         # Author's Note\n\nThe harbour is invented.\n\n\
         # About the Author\n\nMara Quill lives by the sea.\n"
    )
}

#[test]
fn matter_sections_become_matter_pages_not_chapters() {
    let parsed = parse_markdown_manuscript_text(&finished_book(), "file", None);
    assert_eq!(parsed.book.title, "The Lantern Ledger");
    assert_eq!(parsed.book.author.as_deref(), Some("Mara Quill"));
    let titles: Vec<&str> = parsed.chapters.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["The Lamp Room", "Low Tide"]);
    assert_eq!(parsed.preview.chapter_count, 2);
    assert_eq!(parsed.preview.matter_count, 5);

    let matter: Vec<(MatterKind, Placement, i32)> = parsed
        .matter
        .iter()
        .map(|m| (m.kind, m.placement, m.position))
        .collect();
    assert_eq!(
        matter,
        [
            (MatterKind::Title, Placement::Front, 0),
            (MatterKind::Dedication, Placement::Front, 1),
            (MatterKind::Copyright, Placement::Front, 2),
            (MatterKind::Custom, Placement::Back, 0),
            (MatterKind::AboutAuthor, Placement::Back, 1),
        ]
    );
    assert!(parsed.matter.iter().all(|m| m.book_id == parsed.book.id));
    // Arnora builds the title page; the others keep the manuscript's text.
    assert_eq!(parsed.matter[0].content_html, "");
    assert_eq!(
        parsed.matter[1].content_html,
        "<p><em>To my wonderful family.</em></p>"
    );
    assert!(parsed.matter[2]
        .content_html
        .contains("All rights reserved."));
    assert_eq!(parsed.matter[3].title.as_deref(), Some("Author's Note"));
    assert_eq!(parsed.matter[4].title, None);
    // No chapter holds matter text.
    assert!(parsed
        .scenes
        .iter()
        .all(|s| !s.html.contains("wonderful family") && !s.html.contains("Northlight")));

    let roles: Vec<(&str, SectionRole, SectionRole)> = parsed
        .preview
        .sections
        .iter()
        .map(|s| (s.key.as_str(), s.role, s.detected))
        .collect();
    assert_eq!(roles[0].1, SectionRole::TitlePage);
    assert_eq!(
        roles[3],
        (
            "Chapter 1: The Lamp Room",
            SectionRole::Chapter,
            SectionRole::Chapter
        )
    );
    assert_eq!(parsed.preview.sections[3].title, "The Lamp Room");
    // Detected matter is filled into the options, chapters aren't.
    let options = &parsed.preview.options.section_roles;
    assert_eq!(options.get("Dedication"), Some(&SectionRole::Dedication));
    assert_eq!(options.get("Chapter 1: The Lamp Room"), None);
}

#[test]
fn the_writer_corrects_a_guess() {
    let mut options = DocxOptions::default();
    options
        .section_roles
        .insert("Dedication".into(), SectionRole::Chapter);
    options
        .section_roles
        .insert("Copyright".into(), SectionRole::Skip);
    options
        .section_roles
        .insert("Gone from the file".into(), SectionRole::Skip);
    let parsed = parse_markdown_manuscript_text(&finished_book(), "file", Some(&options));
    let titles: Vec<&str> = parsed.chapters.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Dedication", "The Lamp Room", "Low Tide"]);
    assert!(!parsed
        .matter
        .iter()
        .any(|m| matches!(m.kind, MatterKind::Copyright | MatterKind::Dedication)));
    let copyright = &parsed.preview.sections[2];
    assert_eq!(copyright.role, SectionRole::Skip);
    assert_eq!(copyright.detected, SectionRole::Copyright);
    // A choice for a section the file no longer has is dropped.
    assert!(!parsed
        .preview
        .options
        .section_roles
        .contains_key("Gone from the file"));
    // The dedication now comes first among chapters, so the title page stays
    // front matter and everything after the story is back matter.
    assert_eq!(parsed.matter[0].placement, Placement::Front);
}

#[test]
fn yaml_author_wins_over_the_title_page() {
    let text = format!("---\nauthor: M. Quill\n---\n{}", finished_book());
    let parsed = parse_markdown_manuscript_text(&text, "file", None);
    assert_eq!(parsed.book.author.as_deref(), Some("M. Quill"));
}

#[test]
fn a_markdown_manuscript_that_opens_with_a_picture_has_a_title_page_or_cover() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("cover.png"),
        crate::test_images::png(20, 30, (9, 9, 9)),
    )
    .unwrap();
    let path = dir.path().join("book.md");
    std::fs::write(
        &path,
        "![The cover](cover.png)\n\n# Chapter One\n\nThe lamp was lit.\n\n# Chapter Two\n\nIt went out.\n",
    )
    .unwrap();
    let parsed = super::super::parse_manuscript(&path, None).unwrap();
    // By default it is the title page.
    assert_eq!(parsed.cover, None);
    assert_eq!(parsed.matter[0].kind, MatterKind::Title);
    assert!(parsed.matter[0].content_html.starts_with("<figure>"));
    let options = DocxOptions {
        cover_picture: super::super::CoverPicture::Cover,
        ..DocxOptions::default()
    };
    let parsed = super::super::parse_manuscript(&path, Some(&options)).unwrap();
    let cover = parsed.cover.expect("the opening picture is the cover");
    assert_eq!(parsed.images.len(), 1);
    assert_eq!(parsed.images[0].id, cover);
    assert_eq!(parsed.preview.front_matter_paragraphs, 0);
    assert!(!parsed.scenes.iter().any(|s| s.html.contains("<figure>")));
}
