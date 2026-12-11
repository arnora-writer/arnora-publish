use std::path::PathBuf;

use super::super::{parse_manuscript, parse_markdown_manuscript_text, DocxOptions, HeadingRole};
use super::*;
use crate::db::SourceKind;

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
