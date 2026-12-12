use super::*;
use crate::commands::publish::ir::{blocks_from_html, Book, ChapterIr};
use crate::commands::publish::print_layout::SeriesContext;
use crate::db::publish::{
    Edition, EditionKind, MatterItem, PenNameProfile, PresetSettings, PrintOverrides, Series,
};
use std::io::Read;
use uuid::Uuid;

fn chapter(number: u32, title: &str, html: &str) -> Section {
    Section::Chapter(ChapterIr {
        id: Uuid::new_v4(),
        number,
        title: title.into(),
        overrides: PrintOverrides::default(),
        blocks: blocks_from_html(html),
    })
}

fn inputs() -> PrintInputs {
    let book_id = Uuid::new_v4();
    let mut edition = Edition::new(book_id, "Ebook".into(), EditionKind::Epub, 0);
    edition.subtitle = Some("A Northlight Tale".into());
    let mut profile = PenNameProfile::new("Mara Quill".into());
    profile.bio_html = Some("<p>Mara Quill lives by the harbour.</p>".into());
    let mut matter = Vec::new();
    for (kind, placement, html) in [
        (MatterKind::Title, Placement::Front, ""),
        (
            MatterKind::Copyright,
            Placement::Front,
            "<p>All rights reserved.</p>",
        ),
        (
            MatterKind::Dedication,
            Placement::Front,
            "<p>For the lamplighters.</p>",
        ),
        (MatterKind::Contents, Placement::Front, ""),
        (MatterKind::AlsoBy, Placement::Front, "<p>Other books</p>"),
        (
            MatterKind::Acknowledgments,
            Placement::Back,
            "<p>Thanks to the bakers.</p>",
        ),
        (MatterKind::AboutAuthor, Placement::Back, ""),
        (MatterKind::Newsletter, Placement::Back, "<p>Sign up.</p>"),
        (MatterKind::Custom, Placement::Back, ""),
    ] {
        let mut item = MatterItem::new(book_id, kind, placement, matter.len() as i32);
        item.content_html = html.into();
        matter.push(item);
    }
    PrintInputs {
        book: Book {
            book_id,
            title: "The Lantern Ledger".into(),
            author: None,
            sections: vec![
                Section::Part {
                    id: Uuid::new_v4(),
                    title: "Part One: The River".into(),
                },
                chapter(
                    1,
                    "Chapter 1",
                    "<p>The lamp was <em>lit</em>.<arnora-note>Harbour records.<arnora-np/>Volume two.</arnora-note></p>\
                     <p>***</p><p>Outside, a cart.</p><p>***</p>",
                ),
                chapter(
                    2,
                    "The Baker's Question",
                    "<p>***</p><h3>What the ledgers show</h3><blockquote><p>One feather.</p></blockquote>\
                     <ul><li><p>Salt</p></li><li><p>Timber</p></li></ul><ol><li><p>Count</p></li></ol>\
                     <figure><img src=\"asset:00000000-0000-0000-0000-000000000001\" alt=\"A chart\"/>\
                     <figcaption>Tonnage by year.</figcaption></figure>\
                     <figure><img src=\"asset:00000000-0000-0000-0000-000000000001\" alt=\"\"/></figure>\
                     <p>Line one<br>line two.</p>",
                ),
            ],
        },
        edition,
        preset: PresetSettings::default(),
        profile: Some(profile),
        matter,
        trim_in: (0.0, 0.0),
        year: 2026,
        page_source: None,
        images: Default::default(),
        cover: None,
        series: Default::default(),
    }
}

fn texts(parts: &[Part]) -> Vec<String> {
    parts.iter().map(Part::text).collect()
}

#[test]
fn the_script_keeps_spoken_pages_in_reading_order() {
    let parts = build_script(&inputs(), Some(" Ada Thorne "));
    let names: Vec<_> = parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Opening Credits",
            "Dedication",
            "Part One: The River",
            "Chapter One",
            "Chapter Two - The Baker's Question",
            "Acknowledgments",
            "About the Author",
            "Closing Credits",
        ]
    );
    let t = texts(&parts);
    assert_eq!(
        t[0],
        "The Lantern Ledger: A Northlight Tale.\n\nWritten by Mara Quill.\n\nNarrated by Ada Thorne.\n"
    );
    assert_eq!(
        t[1], "For the lamplighters.\n",
        "read without announcing it"
    );
    assert_eq!(t[2], "Part One: The River\n");
    assert_eq!(
        t[3],
        "Chapter One\n\nThe lamp was lit.[1]\n\n[PAUSE]\n\nOutside, a cart.\n\nNotes\n\n1. Harbour records.\n\nVolume two.\n"
    );
    assert_eq!(
        t[4],
        "Chapter Two\nThe Baker's Question\n\nWhat the ledgers show\n\nOne feather.\n\n\u{2022} Salt\n\n\u{2022} Timber\n\n1. Count\n\n[Picture: Tonnage by year.]\n\n[Picture]\n\nLine one\nline two.\n"
    );
    assert_eq!(
        t[6],
        "About the Author\n\nMara Quill lives by the harbour.\n"
    );
    assert_eq!(
        t[7],
        "This has been The Lantern Ledger, written by Mara Quill.\n\nNarrated by Ada Thorne.\n\nCopyright 2026 by Mara Quill.\n"
    );
}

#[test]
fn credits_without_a_narrator_or_author_leave_a_gap_to_fill() {
    let mut i = inputs();
    i.profile = None;
    i.edition.subtitle = None;
    let mut series = Series::new("Northlight Tales".into());
    series.title_line = Some("Book {number} of {series}".into());
    i.series = SeriesContext {
        own: Some(series),
        number: Some("2".into()),
        ..Default::default()
    };
    let parts = build_script(&i, Some("  "));
    assert_eq!(
        parts[0].text(),
        "The Lantern Ledger.\n\nBook 2 of Northlight Tales.\n\nNarrated by [narrator's name].\n"
    );
    assert_eq!(
        parts.last().unwrap().text(),
        "This has been The Lantern Ledger.\n\nNarrated by [narrator's name].\n"
    );
    assert!(
        !parts.iter().any(|p| p.name == "About the Author"),
        "no bio, no page"
    );
}

#[test]
fn unnumbered_designs_announce_only_the_title() {
    let mut i = inputs();
    i.preset.chapter_number_style = ChapterNumberStyle::None;
    let names: Vec<_> = build_script(&i, None).into_iter().map(|p| p.name).collect();
    assert!(
        names.contains(&"Chapter One".to_string()),
        "a generic title still says its number"
    );
    assert!(names.contains(&"The Baker's Question".to_string()));
}

#[test]
fn prologues_and_epilogues_are_not_counted_as_chapters() {
    let mut i = inputs();
    i.book.sections = vec![
        chapter(1, "Prologue: The Fog", "<p>Fog.</p>"),
        chapter(2, "The Mill", "<p>Mill.</p>"),
        chapter(3, "Chapter 3", "<p>Road.</p>"),
        chapter(4, "Epilogue", "<p>After.</p>"),
    ];
    let names: Vec<_> = build_script(&i, None).into_iter().map(|p| p.name).collect();
    assert_eq!(
        names[2..6],
        [
            "Prologue: The Fog",
            "Chapter One - The Mill",
            "Chapter Two",
            "Epilogue"
        ]
    );
}

#[test]
fn verse_keeps_its_lines() {
    let mut i = inputs();
    i.preset.verse = true;
    i.book.sections = vec![chapter(1, "Tide", "<p>first line\u{2028}second line</p>")];
    assert_eq!(
        build_script(&i, None)[2].text(),
        "Chapter One\nTide\n\nfirst line\nsecond line\n"
    );
    i.preset.verse = false;
    assert_eq!(
        build_script(&i, None)[2].text(),
        "Chapter One\nTide\n\nfirst line second line\n"
    );
}

#[test]
fn file_names_are_numbered_and_safe() {
    let part = |name: &str| Part {
        name: name.into(),
        heading: Vec::new(),
        paras: Vec::new(),
    };
    let parts: Vec<Part> = ["Opening Credits", "What? A: \"Test\" / of\tnames.", "..."]
        .into_iter()
        .map(part)
        .collect();
    assert_eq!(
        file_names(&parts),
        [
            "00 - Opening Credits.txt",
            "01 - What A Test of names.txt",
            "02 - Untitled.txt",
        ]
    );
    let many: Vec<Part> = (0..120).map(|_| part("x")).collect();
    assert_eq!(file_names(&many)[7], "007 - x.txt");
    assert!(is_ours("12 - Chapter.txt"));
    assert!(!is_ours("notes.txt"));
    assert!(!is_ours("1 - Chapter.txt"));
    assert!(!is_ours("12 - Chapter.docx"));
}

#[test]
fn writing_replaces_an_earlier_export_and_makes_a_word_script() {
    let dir = tempfile::tempdir().unwrap();
    let i = inputs();
    let folder = dir.path().join("The Lantern Ledger - narration");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("99 - Old chapter.txt"), "old").unwrap();
    std::fs::write(folder.join("my notes.txt"), "keep").unwrap();

    let report = write_narration(&i, dir.path(), Some("Ada Thorne"), true).unwrap();
    assert_eq!(report.folder, folder.display().to_string());
    assert_eq!(report.files.len(), 8);
    assert!(!folder.join("99 - Old chapter.txt").exists());
    assert!(folder.join("my notes.txt").exists(), "other files stay");
    assert_eq!(
        std::fs::read_to_string(folder.join(&report.files[3])).unwrap(),
        build_script(&i, Some("Ada Thorne"))[3].text()
    );
    assert!(report.word_count > 40, "{}", report.word_count);

    let docx = std::fs::read(report.docx_path.as_ref().unwrap()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut doc = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc)
        .unwrap();
    for needle in [
        "<w:pStyle w:val=\"Heading1\"/><w:pageBreakBefore/>",
        "<w:t xml:space=\"preserve\">Chapter Two: The Baker's Question</w:t>",
        "<w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">lit</w:t>",
        "<w:pStyle w:val=\"Direction\"/></w:pPr><w:r><w:t xml:space=\"preserve\">[PAUSE]</w:t>",
        "<w:pStyle w:val=\"Quote\"/>",
        "<w:pStyle w:val=\"Heading2\"/>",
        "Line one</w:t></w:r><w:r><w:br/></w:r><w:r><w:t xml:space=\"preserve\">line two.",
    ] {
        assert!(doc.contains(needle), "missing {needle}");
    }
    assert!(zip.by_name("word/styles.xml").is_ok());
    let bold = run_xml(&Span {
        text: "a < b & c".into(),
        bold: true,
        italic: false,
    });
    assert_eq!(
        bold,
        "<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">a &lt; b &amp; c</w:t></w:r>"
    );

    // Without Word, no script file; a folder that can't be made is an error.
    let again = write_narration(&i, dir.path(), None, false).unwrap();
    assert!(again.docx_path.is_none());
    let blocked = dir.path().join("file");
    std::fs::write(&blocked, "x").unwrap();
    assert!(write_narration(&i, &blocked, None, false).is_err());
}
