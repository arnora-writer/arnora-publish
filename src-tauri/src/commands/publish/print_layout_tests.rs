use super::*;
use crate::commands::publish::ir::{blocks_from_html, ChapterIr};
use crate::db::publish::{AlsoByEntry, EditionKind, MarginsIn};
use uuid::Uuid;

fn run(text: &str) -> PrintRun {
    PrintRun::plain(text)
}

fn italic(text: &str) -> PrintRun {
    PrintRun {
        i: true,
        ..PrintRun::plain(text)
    }
}

fn texts(words: &[Vec<PrintRun>]) -> Vec<String> {
    words
        .iter()
        .map(|w| {
            w.iter()
                .map(|r| if r.br { "\n" } else { &r.text })
                .collect()
        })
        .collect()
}

fn inputs() -> PrintInputs {
    let book_id = Uuid::new_v4();
    let mut edition = Edition::new(book_id, "Print".into(), EditionKind::Paperback, 0);
    edition.trim_size = Some("5x8".into());
    edition.subtitle = Some("A \"Tale\"".into());
    edition.isbn = Some("978-0".into());
    let mut profile = PenNameProfile::new("Ann Author".into());
    profile.imprint = Some("Harbor Lane Press".into());
    PrintInputs {
        book: Book {
            book_id,
            title: "The Book".into(),
            author: Some("Project Author".into()),
            sections: Vec::new(),
        },
        edition,
        preset: PresetSettings::default(),
        profile: Some(profile),
        matter: Vec::new(),
        trim_in: (5.0, 8.0),
        year: 2026,
        page_source: None,
        images: Default::default(),
        cover: None,
        series: Default::default(),
    }
}

fn matter(inputs: &mut PrintInputs, kind: MatterKind, placement: Placement, html: &str) -> Uuid {
    let pos = inputs.matter.len() as i32;
    let mut item = MatterItem::new(inputs.book.book_id, kind, placement, pos);
    item.content_html = html.into();
    let id = item.id;
    inputs.matter.push(item);
    id
}

fn chapter(number: u32, title: &str, html: &str) -> Section {
    Section::Chapter(ChapterIr {
        id: Uuid::new_v4(),
        number,
        title: title.into(),
        overrides: PrintOverrides::default(),
        blocks: blocks_from_html(html),
    })
}

fn matter_sections(doc: &PrintDoc) -> Vec<(MatterLayout, Start, bool)> {
    doc.sections
        .iter()
        .filter_map(|s| match s {
            PrintSection::Matter {
                layout,
                start,
                folio,
                ..
            } => Some((*layout, *start, *folio)),
            _ => None,
        })
        .collect()
}

// ----------------------------------------------------------------------------
// Text helpers
// ----------------------------------------------------------------------------

#[test]
fn chapter_numbers_in_words() {
    for (n, words) in [
        (1, "One"),
        (12, "Twelve"),
        (20, "Twenty"),
        (21, "Twenty-One"),
        (99, "Ninety-Nine"),
        (100, "One Hundred"),
        (342, "Three Hundred Forty-Two"),
        (1000, "1000"),
    ] {
        assert_eq!(number_in_words(n), words);
    }
}

#[test]
fn generic_titles_are_recognised() {
    for title in [
        "Chapter 3",
        "3",
        "III",
        "chapter three",
        "Chapter Three.",
        "  ",
    ] {
        assert!(is_generic_title(title, 3), "{title:?}");
    }
    for title in ["The Baker's Question", "Chapter 3: Rain", "Three Ravens"] {
        assert!(!is_generic_title(title, 3), "{title:?}");
    }
}

#[test]
fn words_split_at_spaces_and_keep_styles() {
    let runs = vec![
        italic("Hel"),
        run("lo  there "),
        PrintRun::line_break(),
        run("again"),
    ];
    let words = split_words(&runs);
    assert_eq!(texts(&words), ["Hello", "there", "\n", "again"]);
    assert!(words[0][0].i && !words[0][1].i);
}

#[test]
fn rejoined_words_merge_same_style_runs() {
    let words = vec![vec![run("a")], vec![run("b")], vec![italic("c")]];
    let runs = join_words(words);
    assert_eq!(runs, vec![run("a b"), italic(" c")]);
    let with_break = join_words(vec![vec![run("a")], vec![PrintRun::line_break()]]);
    assert_eq!(with_break, vec![run("a "), PrintRun::line_break()]);
}

#[test]
fn drop_cap_initial_takes_opening_quotes() {
    let mut runs = vec![run("\u{201C}Wait,\u{201D} she said.")];
    assert_eq!(take_initial(&mut runs).as_deref(), Some("\u{201C}W"));
    assert_eq!(runs[0].text, "ait,\u{201D} she said.");
    let mut dash = vec![run("\u{2014}and then")];
    assert_eq!(take_initial(&mut dash), None);
    let mut quotes_only = vec![run("\u{201C}")];
    assert_eq!(take_initial(&mut quotes_only), None);
    assert_eq!(take_initial(&mut [PrintRun::line_break()]), None);
    assert_eq!(take_initial(&mut []), None);
}

#[test]
fn lead_in_stops_at_a_phrase_or_four_words() {
    let mut words = split_words(&[run("One two, three four five")]);
    mark_lead_in(&mut words);
    let sc: Vec<bool> = words.iter().map(|w| w[0].sc).collect();
    assert_eq!(sc, [true, true, false, false, false]);
    let mut long = split_words(&[run("a b c d e f")]);
    mark_lead_in(&mut long);
    assert_eq!(long.iter().filter(|w| w[0].sc).count(), 4);
    let mut broken = vec![vec![run("a")], vec![PrintRun::line_break()], vec![run("b")]];
    mark_lead_in(&mut broken);
    assert!(broken[0][0].sc && !broken[2][0].sc);
}

#[test]
fn openers_get_drop_caps_and_lead_ins() {
    let blocks = blocks_from_html("<p>The lamp was lit. Then more.</p>");
    let Block::Paragraph {
        inlines, indent, ..
    } = &blocks[0]
    else {
        panic!()
    };
    let both = paragraph(
        inlines,
        *indent,
        Opener {
            drop_cap: true,
            lead_in: true,
        },
        &mut Vec::new(),
    );
    let PrintBlock::P {
        drop, words, runs, ..
    } = &both
    else {
        panic!()
    };
    assert_eq!(drop.as_deref(), Some("T"));
    assert!(runs.is_empty());
    assert_eq!(texts(words)[0], "he");
    assert!(words[0][0].sc && words[3][0].sc && !words[4][0].sc);

    let lead = paragraph(
        inlines,
        Indent::FirstLine,
        Opener {
            drop_cap: false,
            lead_in: true,
        },
        &mut Vec::new(),
    );
    let PrintBlock::P {
        drop, runs, indent, ..
    } = &lead
    else {
        panic!()
    };
    assert!(drop.is_none() && *indent);
    assert_eq!(runs[0].text, "The lamp was lit.");
    assert!(runs[0].sc && !runs[1].sc);

    // A paragraph that can't take a drop cap keeps its lead-in.
    let dash = blocks_from_html("<p>-- and so</p>");
    let Block::Paragraph { inlines, .. } = &dash[0] else {
        panic!()
    };
    let p = paragraph(
        inlines,
        Indent::None,
        Opener {
            drop_cap: true,
            lead_in: false,
        },
        &mut Vec::new(),
    );
    assert!(matches!(p, PrintBlock::P { drop: None, .. }));
}

#[test]
fn copyright_templates_fill_and_drop_empty_lines() {
    let text = fill_copyright(DEFAULT_COPYRIGHT, 2026, "Ann", "", "");
    assert!(text.starts_with("Copyright \u{00A9} 2026 Ann"));
    assert!(!text.contains("ISBN"));
    assert!(!text.contains("Published by"));
    assert!(!text.contains("\n\n\n"));
    assert!(!text.ends_with('\n'));
    let full = fill_copyright("{pen_name} {year}\n\nISBN {isbn}", 2025, "B", "I", "978");
    assert_eq!(full, "B 2025\n\nISBN 978");
}

// ----------------------------------------------------------------------------
// Matter
// ----------------------------------------------------------------------------

#[test]
fn matter_pages_get_their_layouts_and_starts() {
    let mut i = inputs();
    matter(&mut i, MatterKind::HalfTitle, Placement::Front, "");
    matter(&mut i, MatterKind::AlsoBy, Placement::Front, "");
    matter(&mut i, MatterKind::Title, Placement::Front, "");
    matter(&mut i, MatterKind::Copyright, Placement::Front, "");
    matter(
        &mut i,
        MatterKind::Dedication,
        Placement::Front,
        "<p>For you</p>",
    );
    matter(&mut i, MatterKind::Epigraph, Placement::Front, "");
    matter(&mut i, MatterKind::Contents, Placement::Front, "");
    matter(
        &mut i,
        MatterKind::Custom,
        Placement::Front,
        "<p>Map notes</p>",
    );
    matter(&mut i, MatterKind::AlsoBy, Placement::Back, "<p>Book</p>");
    matter(&mut i, MatterKind::AboutAuthor, Placement::Back, "");
    i.profile.as_mut().unwrap().bio_html = Some("<p>Bio.</p>".into());
    i.profile.as_mut().unwrap().also_by = vec![AlsoByEntry {
        title: "Other".into(),
        series: Some("Series".into()),
        url: None,
    }];
    let doc = build_print_doc(&i, false);
    use MatterLayout::*;
    use Start::*;
    assert_eq!(
        matter_sections(&doc),
        vec![
            (HalfTitle, Recto, false),
            (List, Verso, false),
            (Title, Recto, false),
            (Copyright, Verso, false),
            (Centered, Recto, false),
            // The empty epigraph is skipped.
            (Contents, Recto, true),
            (Flow, Recto, true),
            (List, Next, false),
            (Flow, Next, true),
        ]
    );
    let PrintSection::Matter {
        subtitle,
        imprint,
        folios,
        ..
    } = &doc.sections[2]
    else {
        panic!()
    };
    assert_eq!(subtitle.as_deref(), Some("A \u{201C}Tale\u{201D}"));
    assert_eq!(imprint.as_deref(), Some("Harbor Lane Press"));
    assert_eq!(folios, "i");
    let PrintSection::Matter {
        heading, blocks, ..
    } = &doc.sections[1]
    else {
        panic!()
    };
    assert_eq!(heading.as_deref(), Some("Also by Ann Author"));
    assert!(
        matches!(&blocks[0], PrintBlock::P { runs, align: Align::Center, .. } if runs.len() == 3 && runs[0].i)
    );
    let text = body_text(&doc);
    assert!(text.contains("Copyright \u{00A9} 2026 Ann Author"));
    assert!(text.contains("ISBN 978-0"));
    assert!(text.contains("Bio."));
    assert!(text.contains("For you"));
}

#[test]
fn matter_only_appears_in_its_editions() {
    let mut i = inputs();
    let other = Uuid::new_v4();
    let id = matter(
        &mut i,
        MatterKind::Dedication,
        Placement::Front,
        "<p>Only there</p>",
    );
    let item = i.matter.iter_mut().find(|m| m.id == id).unwrap();
    item.all_editions = false;
    item.edition_ids = vec![other];
    assert!(matter_sections(&build_print_doc(&i, false)).is_empty());
    i.matter[0].edition_ids.push(i.edition.id);
    assert_eq!(matter_sections(&build_print_doc(&i, false)).len(), 1);
}

#[test]
fn newsletter_and_author_pages_fall_back_to_the_profile() {
    let mut i = inputs();
    matter(&mut i, MatterKind::Newsletter, Placement::Back, "");
    matter(&mut i, MatterKind::AboutAuthor, Placement::Back, "");
    matter(&mut i, MatterKind::AlsoBy, Placement::Back, "");
    matter(&mut i, MatterKind::Acknowledgments, Placement::Back, "");
    // No URL, no bio, no books, no text: every page is skipped.
    assert!(matter_sections(&build_print_doc(&i, false)).is_empty());
    i.profile.as_mut().unwrap().website = Some(" https://ann.example ".into());
    let doc = build_print_doc(&i, false);
    assert_eq!(
        matter_sections(&doc),
        vec![(MatterLayout::Centered, Start::Next, false)]
    );
    assert!(
        body_text(&doc).contains("sign up at\nhttps://ann.example")
            || body_text(&doc).contains("https://ann.example")
    );
    let mut written = inputs();
    matter(
        &mut written,
        MatterKind::Newsletter,
        Placement::Back,
        "<p>Join us</p>",
    );
    let doc = build_print_doc(&written, false);
    assert!(body_text(&doc).contains("Join us"));
    written.profile = None;
    matter(&mut written, MatterKind::AlsoBy, Placement::Back, "");
    assert_eq!(matter_sections(&build_print_doc(&written, false)).len(), 1);
}

#[test]
fn custom_headings_and_copyright_text_win() {
    let mut i = inputs();
    let id = matter(
        &mut i,
        MatterKind::Acknowledgments,
        Placement::Back,
        "<p>Thanks.</p>",
    );
    i.matter.iter_mut().find(|m| m.id == id).unwrap().title = Some(" With Thanks ".into());
    matter(
        &mut i,
        MatterKind::Copyright,
        Placement::Front,
        "<p>My own notice.</p>",
    );
    i.profile.as_mut().unwrap().copyright_template = Some("Unused {year}".into());
    let doc = build_print_doc(&i, false);
    let headings: Vec<Option<String>> = doc
        .sections
        .iter()
        .map(|s| match s {
            PrintSection::Matter { heading, .. } => heading.clone(),
            _ => None,
        })
        .collect();
    assert_eq!(headings, [None, Some("With Thanks".into())]);
    let text = body_text(&doc);
    assert!(text.contains("My own notice.") && !text.contains("Unused"));

    let mut templated = inputs();
    matter(&mut templated, MatterKind::Copyright, Placement::Front, "");
    templated.profile.as_mut().unwrap().copyright_template = Some("(c) {year} {imprint}".into());
    assert_eq!(
        body_text(&build_print_doc(&templated, false)),
        "(c) 2026 Harbor Lane Press"
    );
}

#[test]
fn unnumbered_front_matter_has_no_folios() {
    let mut i = inputs();
    i.edition.settings.front_matter_folios = FrontMatterFolios::Unnumbered;
    matter(&mut i, MatterKind::Contents, Placement::Front, "");
    matter(
        &mut i,
        MatterKind::Acknowledgments,
        Placement::Back,
        "<p>x</p>",
    );
    let doc = build_print_doc(&i, false);
    assert_eq!(
        matter_sections(&doc),
        vec![
            (MatterLayout::Contents, Start::Recto, false),
            (MatterLayout::Flow, Start::Next, true)
        ]
    );
}

// ----------------------------------------------------------------------------
// Body
// ----------------------------------------------------------------------------

#[test]
fn chapters_and_parts_follow_the_preset() {
    let mut i = inputs();
    i.preset.chapter_number_style = ChapterNumberStyle::Numeral;
    i.preset.drop_cap = false;
    i.preset.small_caps_lead_in = false;
    i.edition.settings.hyphenation = Some(false);
    i.edition.settings.bleed = true;
    i.book.sections = vec![
        chapter(1, "Chapter 1", "<p>Prologue text.</p><p>More.</p>"),
        Section::Part {
            id: Uuid::new_v4(),
            title: "Part \"Two\"".into(),
        },
        chapter(2, "Rain", "<p>Rain fell.</p><hr><p>Later.</p><blockquote><p>Q</p></blockquote><ul><li><p>i</p></li></ul><h2>Sub</h2>"),
        chapter(3, "Sun", "<p>Sun.</p>"),
    ];
    let doc = build_print_doc(&i, true);
    assert!(doc.settings.bleed && !doc.settings.hyphenate && doc.settings.blank_last_page);
    assert_eq!(doc.title, "The Book");
    assert_eq!(doc.author, "Ann Author");
    let s = &doc.sections;
    let PrintSection::Chapter {
        number_text,
        show_title,
        title,
        recto,
        reset_folio,
        blocks,
        ..
    } = &s[0]
    else {
        panic!()
    };
    assert_eq!(number_text, "1");
    assert!(!show_title && !recto && *reset_folio);
    assert_eq!(title, "Chapter One");
    assert!(
        matches!(&blocks[0], PrintBlock::P { runs, drop: None, indent: false, .. } if !runs[0].sc)
    );
    assert!(matches!(&blocks[1], PrintBlock::P { indent: true, .. }));
    assert_eq!(
        s[1],
        PrintSection::Part {
            title: "Part \u{201C}Two\u{201D}".into(),
            reset_folio: false
        }
    );
    let PrintSection::Chapter {
        recto,
        show_title,
        blocks,
        reset_folio,
        ..
    } = &s[2]
    else {
        panic!()
    };
    assert!(
        *recto && *show_title && !reset_folio,
        "a chapter after a part is recto"
    );
    assert_eq!(
        blocks[1],
        PrintBlock::Break {
            ornament: true,
            scene: None
        }
    );
    assert!(matches!(blocks[3], PrintBlock::Quote { .. }));
    assert!(matches!(blocks[4], PrintBlock::List { ordered: false, .. }));
    assert!(matches!(blocks[5], PrintBlock::H { .. }));
    assert!(matches!(s[3], PrintSection::Chapter { recto: false, .. }));
    let text = body_text(&doc);
    assert!(text.contains("Rain fell.\nLater.\nQ\ni\nSub"));
}

#[test]
fn a_part_first_resets_the_folio_and_word_numbers_read_well() {
    let mut i = inputs();
    i.book.sections = vec![
        Section::Part {
            id: Uuid::new_v4(),
            title: "One".into(),
        },
        chapter(21, "", "<p>Text.</p>"),
    ];
    i.preset.drop_cap = true;
    let doc = build_print_doc(&i, false);
    assert!(matches!(
        doc.sections[0],
        PrintSection::Part {
            reset_folio: true,
            ..
        }
    ));
    let PrintSection::Chapter {
        number_text,
        blocks,
        ..
    } = &doc.sections[1]
    else {
        panic!()
    };
    assert_eq!(number_text, "Chapter Twenty-One");
    // Drop cap on the opener.
    assert!(matches!(&blocks[0], PrintBlock::P { drop: Some(d), .. } if d == "T"));
    for style in [ChapterNumberStyle::Ornament, ChapterNumberStyle::None] {
        assert_eq!(chapter_number_text(style, 4), "");
    }
}

#[test]
fn layout_json_is_compact_and_readable_by_the_template() {
    let mut i = inputs();
    i.book.sections = vec![chapter(1, "Go", "<p><em>Hi</em> there.</p>")];
    i.preset.drop_cap = true;
    i.edition.settings.custom_margins_in = Some(MarginsIn {
        top: 1.0,
        bottom: 1.0,
        inside: 1.0,
        outside: 1.0,
    });
    let json = serde_json::to_value(build_print_doc(&i, false)).unwrap();
    assert_eq!(json["sections"][0]["kind"], "chapter");
    assert_eq!(json["settings"]["chapter_number_style"], "word");
    assert_eq!(json["settings"]["running_heads"], "author_title");
    let p = &json["sections"][0]["blocks"][0];
    assert_eq!(p["t"], "p");
    assert_eq!(p["drop"], "H");
    // Unset flags are left out, so the template's defaults apply.
    assert_eq!(
        p["words"][0][0],
        serde_json::json!({"text": "i", "i": true, "sc": true})
    );
    assert!(p.get("align").is_none());
}

fn series_inputs() -> PrintInputs {
    let mut i = inputs();
    let pen = i.profile.as_ref().unwrap().id;
    let book = |id: Option<Uuid>, title: &str, n: &str| SeriesBook {
        book_id: id,
        title: title.into(),
        number: Some(n.into()),
        url: Some(format!("https://store.example/{n}")),
    };
    let mut own = Series::new("The Lantern Ledger".into());
    own.pen_name_profile_id = Some(pen);
    own.books = vec![
        book(None, "Second Light", "2"),
        book(Some(i.book.book_id), "The Book", "1"),
        book(None, "Harbour Lamps", "3"),
    ];
    let mut other = Series::new("Northlight Tales".into());
    other.pen_name_profile_id = Some(pen);
    other.books = vec![book(None, "Gull Road", "1")];
    let mut someone_else = Series::new("Not Ours".into());
    someone_else.books = vec![book(None, "Elsewhere", "1")];
    i.profile.as_mut().unwrap().also_by = vec![
        AlsoByEntry {
            title: "second light".into(),
            ..Default::default()
        },
        AlsoByEntry {
            title: "A Standalone".into(),
            ..Default::default()
        },
        AlsoByEntry {
            title: "The Book".into(),
            ..Default::default()
        },
    ];
    i.series = SeriesContext {
        book_id: Some(i.book.book_id),
        own: Some(own.clone()),
        number: Some("1".into()),
        all: vec![other, someone_else, own],
    };
    i
}

#[test]
fn also_by_lists_the_pen_names_series_then_typed_books() {
    let i = series_inputs();
    let entries = also_by_entries(&i);
    let got: Vec<_> = entries
        .iter()
        .map(|e| (e.title.as_str(), e.series.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        got,
        [
            ("Second Light", "The Lantern Ledger, Book 2"),
            ("Harbour Lamps", "The Lantern Ledger, Book 3"),
            ("Gull Road", "Northlight Tales, Book 1"),
            ("A Standalone", ""),
        ]
    );
    assert_eq!(entries[0].url.as_deref(), Some("https://store.example/2"));
    let mut none = i.clone();
    none.profile = None;
    assert!(also_by_entries(&none).is_empty());
}

#[test]
fn series_pages_and_the_title_line() {
    let mut i = series_inputs();
    matter(&mut i, MatterKind::Title, Placement::Front, "");
    matter(&mut i, MatterKind::AlsoInSeries, Placement::Back, "");
    matter(&mut i, MatterKind::Newsletter, Placement::Back, "");
    let doc = build_print_doc(&i, false);
    let found: Vec<_> = doc
        .sections
        .iter()
        .filter_map(|s| match s {
            PrintSection::Matter {
                series_line,
                heading,
                ..
            } => Some((series_line.clone(), heading.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(found[0].0.as_deref(), Some("Book 1 of The Lantern Ledger"));
    assert_eq!(found[1].1.as_deref(), Some("Also in The Lantern Ledger"));
    let text = body_text(&doc);
    assert!(text.contains("Second Light\nBook 2"), "{text}");
    assert!(
        !text.contains("The Book\nBook 1"),
        "the book itself isn't listed"
    );
    // No newsletter text or link anywhere, so that page is left out.
    assert_eq!(found.len(), 2);

    // The series' newsletter text fills an empty Newsletter page.
    i.series.own.as_mut().unwrap().newsletter_html = Some("<p>Join the Ledger readers.</p>".into());
    let doc = build_print_doc(&i, false);
    assert!(body_text(&doc).contains("Join the Ledger readers."));

    // Without a series, the page is left out and the edition's text decides
    // the title line.
    i.series = SeriesContext::default();
    i.edition.series_name = Some("Old Series".into());
    i.edition.series_number = None;
    let doc = build_print_doc(&i, false);
    let lines: Vec<_> = doc
        .sections
        .iter()
        .filter_map(|s| match s {
            PrintSection::Matter { series_line, .. } => Some(series_line.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [Some("Old Series".to_string())]);
}

#[test]
fn matter_pages_never_get_drop_caps() {
    // Imported matter keeps the manuscript's text; the preset's drop cap is
    // for chapter openers only.
    let mut i = inputs();
    i.preset.drop_cap = true;
    let pages = [
        MatterKind::Dedication,
        MatterKind::Copyright,
        MatterKind::Epigraph,
        MatterKind::Acknowledgments,
        MatterKind::AboutAuthor,
        MatterKind::Custom,
    ];
    for kind in pages {
        matter(
            &mut i,
            kind,
            Placement::Front,
            "<p><em>To my family</em> for everything.</p><p>Second line.</p>",
        );
    }
    let doc = build_print_doc(&i, false);
    let mut seen = 0;
    for section in &doc.sections {
        if let PrintSection::Matter { blocks, .. } = section {
            seen += 1;
            for block in blocks {
                assert!(!matches!(block, PrintBlock::P { drop: Some(_), .. }));
            }
        }
    }
    assert_eq!(seen, pages.len());
}

#[test]
fn a_picture_on_a_matter_page_is_placed_and_its_file_handed_over() {
    let mut i = inputs();
    let id = Uuid::new_v4();
    let image = BookImage::from_bytes(crate::test_images::png(20, 30, (5, 5, 5))).unwrap();
    let file = image.file_name(&id);
    i.images.insert(id, image);
    i.book.sections.push(chapter(1, "One", "<p>Text.</p>"));
    matter(
        &mut i,
        MatterKind::Custom,
        Placement::Front,
        &format!("<figure><img src=\"asset:{id}\" alt=\"\"/></figure>"),
    );
    let doc = build_print_doc(&i, false);
    let placed = doc.sections.iter().any(|s| {
        matches!(s, PrintSection::Matter { blocks, folio: false, .. }
            if blocks.iter().any(|b| matches!(b, PrintBlock::Image { file: f, .. } if *f == file)))
    });
    assert!(placed, "the picture page shows its picture");
    assert!(doc.files.iter().any(|(name, _)| *name == file));
}

#[test]
fn a_title_page_picture_replaces_the_generated_title_page() {
    let mut i = inputs();
    let id = Uuid::new_v4();
    let image = BookImage::from_bytes(crate::test_images::png(20, 30, (5, 5, 5))).unwrap();
    let file = image.file_name(&id);
    i.images.insert(id, image);
    i.book.sections.push(chapter(1, "One", "<p>Text.</p>"));
    matter(
        &mut i,
        MatterKind::Title,
        Placement::Front,
        &format!("<figure><img src=\"asset:{id}\" alt=\"\"/></figure>"),
    );
    let doc = build_print_doc(&i, false);
    let Some(PrintSection::Matter {
        layout,
        blocks,
        folio,
        ..
    }) = doc.sections.first()
    else {
        panic!("expected the title page first");
    };
    assert_eq!(*layout, MatterLayout::Title);
    assert!(!folio);
    assert!(matches!(&blocks[..], [PrintBlock::Image { file: f, .. }] if *f == file));
    assert!(doc.files.iter().any(|(name, _)| *name == file));
    // Without a picture the title page is generated, with no blocks.
    i.matter[0].content_html.clear();
    let doc = build_print_doc(&i, false);
    assert!(
        matches!(doc.sections.first(), Some(PrintSection::Matter { layout: MatterLayout::Title, blocks, .. }) if blocks.is_empty())
    );
}
