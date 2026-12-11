use super::*;
use crate::db::publish::{set_print_flags, PrintFlags};
use crate::db::{initialize_schema, insert_chapter, insert_scene};
use crate::db::{Chapter, Scene};

fn text(t: &str) -> Inline {
    Inline::Text(Run {
        text: t.into(),
        ..Default::default()
    })
}

fn italic(t: &str) -> Inline {
    Inline::Text(Run {
        text: t.into(),
        italic: true,
        ..Default::default()
    })
}

fn para(inlines: Vec<Inline>, indent: Indent) -> Block {
    Block::Paragraph {
        inlines,
        indent,
        gap_before: false,
    }
}

fn plain_break() -> Block {
    Block::SceneBreak {
        overrides: PrintOverrides::default(),
        scene: None,
    }
}

#[test]
fn paragraphs_get_book_indents() {
    let blocks = blocks_from_html("<p>One.</p><p>Two.</p><p>Three.</p>");
    assert_eq!(
        blocks,
        vec![
            para(vec![text("One.")], Indent::None),
            para(vec![text("Two.")], Indent::FirstLine),
            para(vec![text("Three.")], Indent::FirstLine),
        ]
    );
}

#[test]
fn typography_is_applied_across_inline_markup() {
    let blocks = blocks_from_html(r#"<p>"I <em>hate</em>" it -- don't  you?</p>"#);
    assert_eq!(
        blocks,
        vec![para(
            vec![
                text("\u{201C}I "),
                italic("hate"),
                text("\u{201D} it\u{2014}don\u{2019}t you?"),
            ],
            Indent::None
        )]
    );
}

#[test]
fn marks_nest_and_adjacent_same_style_runs_merge() {
    let blocks = blocks_from_html(
        "<p><strong>Bold <em>both</em></strong><u>under</u><s>gone</s>plain<em>a</em><i>b</i></p>",
    );
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!("expected a paragraph");
    };
    let runs: Vec<&Run> = inlines
        .iter()
        .map(|i| match i {
            Inline::Text(r) => r,
            Inline::LineBreak | Inline::SourceLine | Inline::Note { .. } => {
                panic!("no breaks here")
            }
        })
        .collect();
    assert_eq!(runs.len(), 6);
    assert!(runs[0].bold && !runs[0].italic);
    assert!(runs[1].bold && runs[1].italic);
    assert!(runs[2].underline);
    assert!(runs[3].strikethrough);
    assert_eq!(runs[4].text, "plain");
    // <em>a</em><i>b</i> merge into one italic run.
    assert_eq!(runs[5].text, "ab");
    assert!(runs[5].italic);
}

#[test]
fn line_breaks_are_kept_inside_and_trimmed_at_the_edges() {
    let blocks = blocks_from_html("<p><br>Dear Sir,<br/>Yours\u{000B}truly<br></p>");
    assert_eq!(
        blocks,
        vec![para(
            vec![
                text("Dear Sir,"),
                Inline::LineBreak,
                text("Yours"),
                Inline::LineBreak,
                text("truly"),
            ],
            Indent::None
        )]
    );
    assert_eq!(
        plain_text(match &blocks[0] {
            Block::Paragraph { inlines, .. } => inlines,
            _ => unreachable!(),
        }),
        "Dear Sir,\nYours\ntruly"
    );
}

#[test]
fn empty_paragraphs_are_dropped_but_leave_a_gap() {
    let blocks = blocks_from_html("<p></p><p> </p><p><br></p><p/><p>Text</p><p>&nbsp;</p>");
    assert_eq!(
        blocks,
        vec![Block::Paragraph {
            inlines: vec![text("Text")],
            indent: Indent::None,
            gap_before: true,
        }]
    );
    // Only an empty paragraph counts: other blocks in between clear it.
    let blocks = blocks_from_html("<p>A</p><p></p><h3>H</h3><p>B</p><p>C</p>");
    assert!(blocks.iter().all(|b| !matches!(
        b,
        Block::Paragraph {
            gap_before: true,
            ..
        }
    )));
}

#[test]
fn soft_wrapped_source_lines_are_their_own_inline() {
    let blocks = blocks_from_html("<p>The heron\u{2028}stands \u{201C}still\u{201D}</p>");
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!()
    };
    assert_eq!(inlines[1], Inline::SourceLine);
    assert_eq!(
        plain_text(inlines),
        "The heron stands \u{201C}still\u{201D}"
    );
}

#[test]
fn headings_reset_the_indent() {
    let blocks = blocks_from_html("<p>A</p><h2>Interlude</h2><p>B</p><p>C</p>");
    assert_eq!(
        blocks,
        vec![
            para(vec![text("A")], Indent::None),
            Block::Heading {
                level: 2,
                inlines: vec![text("Interlude")]
            },
            para(vec![text("B")], Indent::None),
            para(vec![text("C")], Indent::FirstLine),
        ]
    );
}

#[test]
fn hr_and_typed_markers_become_scene_breaks() {
    for marker in ["***", "* * *", "#", "⁂", "~ ~ ~", "❦"] {
        let html = format!("<p>A</p><p>{marker}</p><p>B</p>");
        assert_eq!(
            blocks_from_html(&html),
            vec![
                para(vec![text("A")], Indent::None),
                plain_break(),
                para(vec![text("B")], Indent::None),
            ],
            "marker {marker:?}"
        );
    }
    assert_eq!(blocks_from_html("<p>A</p><hr><p>B</p>")[1], plain_break());
    // Ordinary short lines are not breaks.
    for line in ["—", "No.", "#1", "***Note***"] {
        let blocks = blocks_from_html(&format!("<p>{line}</p>"));
        assert!(
            matches!(blocks[0], Block::Paragraph { .. }),
            "{line:?} should stay a paragraph"
        );
    }
}

#[test]
fn blockquotes_nest_and_set_the_next_paragraph_flush() {
    let blocks = blocks_from_html(
        "<p>Before</p><blockquote><p>Q1</p><p>Q2</p><blockquote><p>Inner</p></blockquote></blockquote><p>After</p>",
    );
    assert_eq!(
        blocks,
        vec![
            para(vec![text("Before")], Indent::None),
            Block::Blockquote {
                blocks: vec![
                    para(vec![text("Q1")], Indent::None),
                    para(vec![text("Q2")], Indent::FirstLine),
                    Block::Blockquote {
                        blocks: vec![para(vec![text("Inner")], Indent::None)]
                    },
                ]
            },
            para(vec![text("After")], Indent::None),
        ]
    );
}

#[test]
fn lists_keep_items_and_nesting() {
    let blocks = blocks_from_html(
        "<ol><li><p>One</p></li><li><p>Two</p><ul><li><p>Sub</p></li></ul></li></ol><p>Next</p>",
    );
    assert_eq!(
        blocks,
        vec![
            Block::List {
                ordered: true,
                items: vec![
                    vec![para(vec![text("One")], Indent::None)],
                    vec![
                        para(vec![text("Two")], Indent::None),
                        Block::List {
                            ordered: false,
                            items: vec![vec![para(vec![text("Sub")], Indent::None)]],
                        },
                    ],
                ],
            },
            para(vec![text("Next")], Indent::None),
        ]
    );
}

#[test]
fn bare_list_text_and_stray_tags_are_tolerated() {
    // <li> text without <p>, text directly in <ul>, an empty item,
    // a closing tag with nothing of its kind open, and an <li> outside a list.
    let blocks =
        blocks_from_html("<ul><li>Bare</li><li></li>Loose<span></blockquote></ul><li>Stray</li>");
    assert_eq!(
        blocks,
        vec![
            Block::List {
                ordered: false,
                items: vec![
                    vec![para(vec![text("Bare")], Indent::None)],
                    vec![para(vec![text("Loose")], Indent::None)],
                ],
            },
            para(vec![text("Stray")], Indent::None),
        ]
    );
    // Unclosed containers are closed at the end; empty ones vanish.
    assert_eq!(
        blocks_from_html("<blockquote><p>Open"),
        vec![Block::Blockquote {
            blocks: vec![para(vec![text("Open")], Indent::None)]
        }]
    );
    assert!(blocks_from_html("<blockquote></blockquote><ul></ul>").is_empty());
}

#[test]
fn malformed_html_keeps_its_text() {
    let blocks = blocks_from_html("<p>Fish & chips < 5 quid</p>");
    assert_eq!(
        blocks,
        vec![para(vec![text("Fish & chips < 5 quid")], Indent::None)]
    );
}

#[test]
fn text_outside_paragraphs_is_one_paragraph() {
    assert_eq!(
        blocks_from_html("Plain text, no tags."),
        vec![para(vec![text("Plain text, no tags.")], Indent::None)]
    );
    assert!(blocks_from_html("").is_empty());
}

#[test]
fn tidy_scene_breaks_drops_edges_and_merges_runs() {
    let recto = PrintOverrides {
        ornament: Some(false),
        ..Default::default()
    };
    let drop = PrintOverrides {
        drop_cap: Some(true),
        ..Default::default()
    };
    let blocks = vec![
        plain_break(),
        para(vec![text("A")], Indent::None),
        Block::SceneBreak {
            overrides: recto,
            scene: None,
        },
        Block::SceneBreak {
            overrides: drop,
            scene: None,
        },
        para(vec![text("B")], Indent::None),
        plain_break(),
    ];
    assert_eq!(
        tidy_scene_breaks(blocks),
        vec![
            para(vec![text("A")], Indent::None),
            Block::SceneBreak {
                overrides: PrintOverrides {
                    ornament: Some(false),
                    drop_cap: Some(true),
                    start_on_recto: None
                },
                scene: None,
            },
            para(vec![text("B")], Indent::None),
        ]
    );
}

// ----------------------------------------------------------------------------
// build_book
// ----------------------------------------------------------------------------

fn setup() -> (Connection, Uuid) {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    initialize_schema(&conn).unwrap();
    let book_id = Uuid::new_v4();
    crate::db::insert_test_book(&conn, book_id, "The Book", Some("Mara Quill"));
    (conn, book_id)
}

fn add_chapter(conn: &Connection, book_id: Uuid, title: &str, pos: i32, part: bool) -> Uuid {
    let chapter = Chapter::new(book_id, title, pos).with_is_part(part);
    insert_chapter(conn, &chapter).unwrap();
    chapter.id
}

fn add_scene(conn: &Connection, chapter_id: Uuid, pos: i32, prose: &str) -> Scene {
    let scene = Scene::new(chapter_id, format!("Scene {pos}"), pos).with_html(prose);
    insert_scene(conn, &scene).unwrap();
    scene
}

#[test]
fn build_book_walks_parts_chapters_and_scenes() {
    let (conn, book_id) = setup();
    add_chapter(&conn, book_id, "Part One", 0, true);
    let ch1 = add_chapter(&conn, book_id, "Arrival", 1, false);
    let s1 = add_scene(&conn, ch1, 0, "<p>First.</p><p>Second.</p>");
    let s2 = add_scene(&conn, ch1, 1, "<p>***</p><p>Third.</p>");
    // An empty scene adds no scene break.
    add_scene(&conn, ch1, 2, "<p></p>");
    let ch2 = add_chapter(&conn, book_id, "", 2, false);
    add_scene(&conn, ch2, 0, "<p>Fourth.</p>");

    set_print_flags(
        &conn,
        &PrintFlags {
            target: FlagTarget::Chapter,
            target_id: ch1,
            overrides: PrintOverrides {
                start_on_recto: Some(true),
                ..Default::default()
            },
        },
    )
    .unwrap();
    let first_scene_flags = PrintOverrides {
        drop_cap: Some(false),
        start_on_recto: Some(false),
        ..Default::default()
    };
    let second_scene_flags = PrintOverrides {
        ornament: Some(false),
        ..Default::default()
    };
    for (id, overrides) in [(s1.id, first_scene_flags), (s2.id, second_scene_flags)] {
        set_print_flags(
            &conn,
            &PrintFlags {
                target: FlagTarget::Scene,
                target_id: id,
                overrides,
            },
        )
        .unwrap();
    }

    let book = build_book(&conn, &book_id).unwrap();
    assert_eq!(book.title, "The Book");
    assert_eq!(book.author.as_deref(), Some("Mara Quill"));
    assert_eq!(book.sections.len(), 3);
    assert!(matches!(&book.sections[0], Section::Part { title, .. } if title == "Part One"));

    let Section::Chapter(first) = &book.sections[1] else {
        panic!("expected chapter");
    };
    assert_eq!(first.number, 1);
    assert_eq!(first.title, "Arrival");
    // Chapter flags win; the first scene fills the rest.
    assert_eq!(
        first.overrides,
        PrintOverrides {
            start_on_recto: Some(true),
            drop_cap: Some(false),
            ornament: None,
        }
    );
    assert_eq!(
        first.blocks,
        vec![
            para(vec![text("First.")], Indent::None),
            para(vec![text("Second.")], Indent::FirstLine),
            // The typed *** merges into the scene break instead of doubling it.
            Block::SceneBreak {
                overrides: second_scene_flags,
                scene: Some(s2.id),
            },
            para(vec![text("Third.")], Indent::None),
        ]
    );

    let Section::Chapter(second) = &book.sections[2] else {
        panic!("expected chapter");
    };
    assert_eq!(second.number, 2);
    assert_eq!(second.overrides, PrintOverrides::default());
    assert_eq!(
        second.blocks,
        vec![para(vec![text("Fourth.")], Indent::None)]
    );
}

#[test]
fn build_book_reports_a_missing_book() {
    let (conn, _) = setup();
    let missing = Uuid::new_v4();
    let error = build_book(&conn, &missing).unwrap_err();
    assert!(error.contains("Book not found"));
}

#[test]
fn book_serializes_with_type_tags() {
    let block = para(vec![text("Hi"), Inline::LineBreak], Indent::None);
    let json = serde_json::to_value(&block).unwrap();
    assert_eq!(json["type"], "paragraph");
    assert_eq!(json["indent"], "none");
    assert_eq!(json["inlines"][0]["type"], "text");
    assert_eq!(json["inlines"][1]["type"], "line_break");
}

#[test]
fn small_caps_spans_from_the_docx_importer_become_small_caps_runs() {
    let blocks = blocks_from_html(
        "<p>The <span style=\"font-variant: small-caps\">Guild</span> met at <span style=\"font-variant: small-caps\">noon",
    );
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!("expected a paragraph");
    };
    let caps: Vec<(&str, bool)> = inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Text(r) => Some((r.text.as_str(), r.small_caps)),
            _ => None,
        })
        .collect();
    // An unclosed span still marks the rest of the paragraph.
    assert_eq!(
        caps,
        vec![
            ("The ", false),
            ("Guild", true),
            (" met at ", false),
            ("noon", true)
        ]
    );
    assert!(matches!(
        mark_small_caps("<p>plain</p>"),
        std::borrow::Cow::Borrowed(_)
    ));
}

const ASSET: &str = "8e0f2b7a-1c3d-4e5f-9a0b-1c2d3e4f5a6b";

#[test]
fn notes_sit_where_their_number_goes() {
    let blocks = blocks_from_html(
        "<p>A claim.<arnora-note>First <em>source</em>.<arnora-np/>A second paragraph.</arnora-note> More text<arnora-note><p>Wrapped</p><p>in paragraphs</p></arnora-note></p>",
    );
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!("expected a paragraph");
    };
    assert_eq!(inlines.len(), 4);
    let Inline::Note { paragraphs } = &inlines[1] else {
        panic!("expected a note, got {:?}", inlines[1]);
    };
    assert_eq!(
        paragraphs,
        &vec![
            vec![text("First "), italic("source"), text(".")],
            vec![text("A second paragraph.")]
        ]
    );
    // A note at the very end isn't trimmed away, and paragraph tags inside
    // a note only split it.
    let Inline::Note { paragraphs } = &inlines[3] else {
        panic!("expected a trailing note");
    };
    assert_eq!(paragraphs.len(), 2);
    assert_eq!(plain_text(inlines), "A claim. More text");
    // An empty note leaves nothing; an unclosed one still ends with the text.
    let blocks =
        blocks_from_html("<p>Text<arnora-note> </arnora-note>.</p><p>Open<arnora-note>note");
    assert_eq!(blocks.len(), 2);
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!()
    };
    assert_eq!(inlines, &vec![text("Text.")]);
    let Block::Paragraph { inlines, .. } = &blocks[1] else {
        panic!()
    };
    assert!(matches!(inlines.last(), Some(Inline::Note { .. })));
}

#[test]
fn images_become_blocks_with_their_captions() {
    let html = format!(
        "<p>Before</p><figure><img src=\"asset:{ASSET}\" alt=\"A &quot;map&quot;\" data-width-in=\"2.50\"/><figcaption>The <em>harbour</em></figcaption></figure><p>After</p><figure><img src=\"asset:{ASSET}\" alt=\"\"/></figure><figcaption>Stray caption</figcaption><img src=\"https://example.com/x.png\"/><img src=\"asset:not-a-uuid\"/>"
    );
    let blocks = blocks_from_html(&html);
    let asset = Uuid::parse_str(ASSET).unwrap();
    assert_eq!(blocks.len(), 5, "{blocks:?}");
    assert_eq!(
        blocks[1],
        Block::Image {
            asset,
            alt: "A \"map\"".into(),
            caption: vec![text("The "), italic("harbour")],
            width_in: Some(2.5),
        }
    );
    // The paragraph after an image isn't indented.
    assert!(matches!(
        &blocks[2],
        Block::Paragraph {
            indent: Indent::None,
            ..
        }
    ));
    assert!(matches!(
        &blocks[3],
        Block::Image { caption, width_in: None, .. } if caption.is_empty()
    ));
    // A caption with no image right before it is an ordinary paragraph.
    let Block::Paragraph { inlines, .. } = &blocks[4] else {
        panic!("expected the stray caption as a paragraph");
    };
    assert_eq!(plain_text(inlines), "Stray caption");
    let json = serde_json::to_value(&blocks[1]).unwrap();
    assert_eq!(json["type"], "image");
    assert_eq!(json["asset"], ASSET);
}

#[test]
fn images_inside_lists_and_quotes_take_their_captions() {
    let html = format!(
        "<ul><li><figure><img src=\"asset:{ASSET}\" alt=\"\"/><figcaption>In a list</figcaption></figure></li></ul><blockquote><figure><img src=\"asset:{ASSET}\" alt=\"\"/><figcaption>In a quote</figcaption></figure></blockquote>"
    );
    let blocks = blocks_from_html(&html);
    let Block::List { items, .. } = &blocks[0] else {
        panic!()
    };
    assert!(matches!(&items[0][0], Block::Image { caption, .. } if !caption.is_empty()));
    let Block::Blockquote { blocks } = &blocks[1] else {
        panic!()
    };
    assert!(matches!(&blocks[0], Block::Image { caption, .. } if !caption.is_empty()));
}
