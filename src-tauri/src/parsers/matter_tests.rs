use super::*;

fn section(heading: &str, paragraphs: &[&str]) -> SectionText {
    SectionText {
        heading: heading.to_string(),
        paragraphs: paragraphs.iter().map(|p| p.to_string()).collect(),
    }
}

fn long_text() -> String {
    "The lamp room smelled of salt and brass. ".repeat(120)
}

#[test]
fn headings_name_matter_pages() {
    let cases = [
        ("Title Page", SectionRole::TitlePage),
        ("Half-Title", SectionRole::HalfTitle),
        ("Copyright", SectionRole::Copyright),
        ("COPYRIGHT PAGE", SectionRole::Copyright),
        ("Dedication", SectionRole::Dedication),
        ("Epigraph", SectionRole::Epigraph),
        ("Table of Contents", SectionRole::Contents),
        ("Contents", SectionRole::Contents),
        ("Also by Mara Quill", SectionRole::AlsoBy),
        ("Other Books by Mara Quill", SectionRole::AlsoBy),
        ("Also Available", SectionRole::AlsoBy),
        (
            "Also in the Lantern Ledger series",
            SectionRole::AlsoInSeries,
        ),
        ("Books in this Series", SectionRole::AlsoInSeries),
        ("Acknowledgements", SectionRole::Acknowledgments),
        ("Acknowledgments:", SectionRole::Acknowledgments),
        ("About the Author", SectionRole::AboutAuthor),
        ("About The Authors", SectionRole::AboutAuthor),
        ("Join My Newsletter", SectionRole::Newsletter),
        ("Get your free story", SectionRole::Newsletter),
        ("The Northlight Newsletter", SectionRole::Newsletter),
        ("Author\u{2019}s Note", SectionRole::OtherPage),
        ("Glossary", SectionRole::OtherPage),
    ];
    for (heading, role) in cases {
        assert_eq!(role_from_heading(heading), Some(role), "{heading}");
    }
}

#[test]
fn story_and_ordinary_headings_name_nothing() {
    for heading in [
        "Chapter 1: Pending",
        "Chapter Title",
        "Prologue",
        "Part One",
        "12",
        "The Lamp Room",
        "About Time",
        "Copyright Infringement at the Mill",
        "",
    ] {
        assert_eq!(role_from_heading(heading), None, "{heading}");
    }
}

#[test]
fn matter_kinds_follow_roles() {
    assert_eq!(SectionRole::Chapter.matter_kind(), None);
    assert_eq!(SectionRole::Skip.matter_kind(), None);
    assert_eq!(
        SectionRole::TitlePage.matter_kind(),
        Some(MatterKind::Title)
    );
    assert_eq!(
        SectionRole::HalfTitle.matter_kind(),
        Some(MatterKind::HalfTitle)
    );
    assert_eq!(
        SectionRole::Copyright.matter_kind(),
        Some(MatterKind::Copyright)
    );
    assert_eq!(
        SectionRole::Dedication.matter_kind(),
        Some(MatterKind::Dedication)
    );
    assert_eq!(
        SectionRole::Epigraph.matter_kind(),
        Some(MatterKind::Epigraph)
    );
    assert_eq!(
        SectionRole::Contents.matter_kind(),
        Some(MatterKind::Contents)
    );
    assert_eq!(SectionRole::AlsoBy.matter_kind(), Some(MatterKind::AlsoBy));
    assert_eq!(
        SectionRole::AlsoInSeries.matter_kind(),
        Some(MatterKind::AlsoInSeries)
    );
    assert_eq!(
        SectionRole::Acknowledgments.matter_kind(),
        Some(MatterKind::Acknowledgments)
    );
    assert_eq!(
        SectionRole::AboutAuthor.matter_kind(),
        Some(MatterKind::AboutAuthor)
    );
    assert_eq!(
        SectionRole::Newsletter.matter_kind(),
        Some(MatterKind::Newsletter)
    );
    assert_eq!(
        SectionRole::OtherPage.matter_kind(),
        Some(MatterKind::Custom)
    );
    assert!(SectionRole::TitlePage.is_generated());
    assert!(SectionRole::Contents.is_generated());
    assert!(!SectionRole::Dedication.is_generated());
}

#[test]
fn roles_serialise_in_kebab_case() {
    assert_eq!(
        serde_json::to_string(&SectionRole::AboutAuthor).unwrap(),
        "\"about-author\""
    );
    let role: SectionRole = serde_json::from_str("\"title-page\"").unwrap();
    assert_eq!(role, SectionRole::TitlePage);
}

#[test]
fn text_finds_copyright_dedication_and_epigraph_before_the_story() {
    let copyright = section(
        "Legal Bits",
        &["Copyright \u{a9} 2031 Mara Quill", "All rights reserved."],
    );
    assert_eq!(
        role_from_text(&copyright, Place::Before),
        Some(SectionRole::Copyright)
    );
    let dedication = section("For Wren", &["For Wren, who kept the lamp lit."]);
    assert_eq!(
        role_from_text(&dedication, Place::Before),
        Some(SectionRole::Dedication)
    );
    let epigraph = section(
        "Before",
        &[
            "The sea keeps what it is given.",
            "\u{2014} Old harbour saying",
        ],
    );
    assert_eq!(
        role_from_text(&epigraph, Place::Before),
        Some(SectionRole::Epigraph)
    );
    // Inside the story, text never decides.
    assert_eq!(role_from_text(&copyright, Place::Within), None);
    // After the story, only copyright and newsletter text count.
    assert_eq!(role_from_text(&dedication, Place::After), None);
    let news = section(
        "One More Thing",
        &["Sign up to the newsletter at northlight.example for a free story."],
    );
    assert_eq!(
        role_from_text(&news, Place::After),
        Some(SectionRole::Newsletter)
    );
    assert_eq!(
        role_from_text(&section("Plain", &["Just words here."]), Place::Before),
        None
    );
}

#[test]
fn guesses_a_whole_manuscript() {
    let long = long_text();
    let sections = vec![
        section("The Lantern Ledger", &["Mara Quill", "Northlight Books"]),
        section("Dedication", &["To my wonderful family."]),
        section(
            "Copyright",
            &["The Lantern Ledger Copyright \u{a9} 2031 Mara Quill"],
        ),
        section("Contents", &["Chapter 1", "Chapter 2"]),
        section("Chapter 1: The Lamp Room", &[&long]),
        section("Interval", &["A short scene between chapters."]),
        section("Chapter 2: Low Tide", &[&long]),
        section("Acknowledgements", &["Thanks to everyone."]),
        section("Also by Mara Quill", &["The Salt Road"]),
        section("About the Author", &["Mara Quill lives by the sea."]),
    ];
    assert_eq!(
        guess_roles(&sections, None),
        vec![
            SectionRole::TitlePage,
            SectionRole::Dedication,
            SectionRole::Copyright,
            SectionRole::Contents,
            SectionRole::Chapter,
            SectionRole::Chapter,
            SectionRole::Chapter,
            SectionRole::Acknowledgments,
            SectionRole::AlsoBy,
            SectionRole::AboutAuthor,
        ]
    );
}

#[test]
fn a_short_first_section_is_only_a_title_page_before_the_story() {
    // A book of short chapters with ordinary titles: the first is a chapter.
    let sections = vec![
        section("The Mill", &["It was cold."]),
        section("The Road", &["It was colder."]),
    ];
    assert_eq!(
        guess_roles(&sections, None),
        vec![SectionRole::Chapter, SectionRole::Chapter]
    );
    // A section headed with the book's known title is its title page.
    let long = long_text();
    let sections = vec![
        section("Northlight", &[]),
        section("The Lantern Ledger", &["by Mara Quill"]),
        section("Chapter One", &[&long]),
    ];
    assert_eq!(
        guess_roles(&sections, Some("the lantern ledger")),
        vec![
            SectionRole::TitlePage,
            SectionRole::TitlePage,
            SectionRole::Chapter
        ]
    );
    assert!(guess_roles(&[], None).is_empty());
    // Only matter headings: everything is matter.
    let sections = vec![section("Dedication", &["To you."])];
    assert_eq!(guess_roles(&sections, None), vec![SectionRole::Dedication]);
}

#[test]
fn reads_a_title_page() {
    let page = read_title_page(&section(
        "The Lantern Ledger",
        &["Mara Quill", "Northlight Books"],
    ));
    assert_eq!(page.title.as_deref(), Some("The Lantern Ledger"));
    assert_eq!(page.author.as_deref(), Some("Mara Quill"));
    assert_eq!(page.subtitle, None);

    let page = read_title_page(&section(
        "The Lantern Ledger",
        &["A Harbour Mystery", "by Mara Quill", "Northlight Press"],
    ));
    assert_eq!(page.subtitle.as_deref(), Some("A Harbour Mystery"));
    assert_eq!(page.author.as_deref(), Some("Mara Quill"));

    let page = read_title_page(&section("Title Page", &["a tale told by the sea, 1902"]));
    assert_eq!(page.title, None);
    assert_eq!(page.author, None);
    assert_eq!(
        page.subtitle.as_deref(),
        Some("a tale told by the sea, 1902")
    );
    assert_eq!(read_title_page(&section("", &[])), TitlePage::default());
}
