use super::*;
use crate::commands::publish::ir::{self, Block, Inline, Section};
use crate::db::SourceKind;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn word_fixture() -> PathBuf {
    fixtures().join("docx/word-style.docx")
}

fn scrivener_fixture() -> PathBuf {
    fixtures().join("scrivener/The Lantern Ledger.scriv")
}

fn markdown_fixture() -> PathBuf {
    fixtures().join("markdown/manuscript.md")
}

fn chapters(book: &ir::Book) -> Vec<&ir::ChapterIr> {
    book.sections
        .iter()
        .filter_map(|s| match s {
            Section::Chapter(c) => Some(c),
            _ => None,
        })
        .collect()
}

#[test]
fn a_word_file_becomes_a_book_file_that_reaches_the_ir() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lantern.arnorabook");
    let open = create_book(&word_fixture(), &path, None).unwrap();
    assert!(path.is_file());

    let info = book_info(&open.path, &open.conn).unwrap();
    assert_eq!(info.book.title, "The Lantern Keeper");
    let source = info.source.unwrap();
    assert_eq!(source.kind, SourceKind::Docx);
    assert!(source.path.ends_with("word-style.docx"));
    assert_eq!(source.content_hash.len(), 64);
    assert_eq!(
        source.content_hash,
        crate::parsers::source_hash(&word_fixture()).unwrap()
    );
    // The importer's mapping is kept for re-import.
    let stored: DocxOptions = serde_json::from_str(&source.options).unwrap();
    assert!(!stored.heading_roles.is_empty());

    assert_eq!(info.outline.iter().filter(|c| c.is_part).count(), 2);
    let mill = info.outline.iter().find(|c| c.title == "The Mill").unwrap();
    assert_eq!(mill.scene_count, 2);
    assert!(mill.word_count > 0);

    let book = ir::build_book(&open.conn, &open.book_id).unwrap();
    let chapters = chapters(&book);
    assert_eq!(chapters.len(), 3);
    let mill = chapters[0];
    assert_eq!(mill.title, "The Mill");
    let Block::Paragraph { inlines, .. } = &mill.blocks[0] else {
        panic!("expected a paragraph, got {:?}", mill.blocks[0]);
    };
    let italic: Vec<_> = inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Text(r) if r.italic => Some(r.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(italic, ["slowly"]);
    // Typography runs once in the IR: straight quotes curl.
    let Block::Paragraph { inlines, .. } = &mill.blocks[1] else {
        panic!("expected a paragraph");
    };
    assert_eq!(
        ir::plain_text(inlines),
        "\u{201C}Who\u{2019}s there?\u{201D} she said."
    );
    assert_eq!(
        mill.blocks
            .iter()
            .filter(|b| matches!(b, Block::SceneBreak { .. }))
            .count(),
        1
    );

    // It reopens from disk with the same book.
    let id = open.book_id;
    drop(open);
    let reopened = open_book_at(&path).unwrap();
    assert_eq!(reopened.book_id, id);
}

#[test]
fn a_markdown_manuscript_becomes_a_book_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("street.arnorabook");
    let open = create_book(&markdown_fixture(), &path, None).unwrap();
    let info = book_info(&open.path, &open.conn).unwrap();
    assert_eq!(info.source.unwrap().kind, SourceKind::Markdown);
    let book = ir::build_book(&open.conn, &open.book_id).unwrap();
    let chapters = chapters(&book);
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0].title, "The Long Street");
}

#[test]
fn an_epub_becomes_a_book_file_with_its_notes_and_pictures() {
    let epub = fixtures().join("epub/lantern-ledger.epub");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.arnorabook");
    let open = create_book(&epub, &path, None).unwrap();
    let info = book_info(&open.path, &open.conn).unwrap();
    assert_eq!(info.book.title, "The Lantern Ledger");
    assert_eq!(info.book.author.as_deref(), Some("Mara Quill"));
    assert_eq!(info.source.unwrap().kind, SourceKind::Epub);
    assert_eq!(db::get_assets(&open.conn, &open.book_id).unwrap().len(), 1);

    let book = ir::build_book(&open.conn, &open.book_id).unwrap();
    assert!(
        matches!(&book.sections[0], Section::Part { title, .. } if title == "Part One: The Harbour")
    );
    let chapters = chapters(&book);
    assert_eq!(chapters.len(), 4);
    assert_eq!(chapters[0].title, "The Lamp Room");
    let text = format!("{:?}", chapters[0]);
    assert!(text.contains("Note"), "{text}");
    assert!(text.contains("Image"), "{text}");
}

#[test]
fn a_scrivener_project_becomes_a_book_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.arnorabook");
    let preview = preview_manuscript_import_at(&scrivener_fixture());
    assert_eq!(preview.chapter_count, 3);
    assert_eq!(preview.skipped_documents.len(), 2);

    let open = create_book(&scrivener_fixture(), &path, None).unwrap();
    let info = book_info(&open.path, &open.conn).unwrap();
    assert_eq!(info.book.title, "The Lantern Ledger");
    let source = info.source.unwrap();
    assert_eq!(source.kind, SourceKind::Scrivener);
    assert_eq!(
        source.content_hash,
        crate::parsers::source_hash(&scrivener_fixture()).unwrap()
    );

    let book = ir::build_book(&open.conn, &open.book_id).unwrap();
    assert!(
        matches!(&book.sections[0], Section::Part { title, .. } if title == "Part One: The Harbour")
    );
    let chapters = chapters(&book);
    assert_eq!(chapters.len(), 3);
    assert_eq!(chapters[0].title, "The Lamp Room");
}

fn preview_manuscript_import_at(path: &Path) -> DocxPreview {
    crate::parsers::preview_manuscript(path, None).unwrap()
}

#[test]
fn create_never_overwrites_and_cleans_up_after_a_bad_source() {
    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("taken.arnorabook");
    std::fs::write(&existing, b"keep").unwrap();
    assert!(create_book(&word_fixture(), &existing, None).is_err());
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep");

    // A source that doesn't parse leaves no book file behind.
    let bad = dir.path().join("bad.docx");
    std::fs::write(&bad, b"not a zip").unwrap();
    let path = dir.path().join("bad.arnorabook");
    assert!(create_book(&bad, &path, None).is_err());
    assert!(!path.exists());
}

#[test]
fn insert_rolls_back_when_the_source_vanishes() {
    let mut conn = db::open_in_memory().unwrap();
    let parsed = crate::parsers::docx::parse_docx(word_fixture(), None).unwrap();
    let err = insert_parsed(&mut conn, &parsed, Path::new("/no/such/file.docx"), None);
    assert!(err.unwrap_err().contains("Couldn't read"));
    assert!(db::get_book(&conn).unwrap().is_none());
}

#[test]
fn opening_needs_a_book_inside() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.arnorabook");
    drop(db::create_book_file(&empty).unwrap());
    let err = open_book_at(&empty).err().unwrap();
    assert!(err.contains("has no book in it"), "{err}");
    let conn = db::open_book_file(&empty).unwrap();
    assert!(book_info(&empty, &conn)
        .unwrap_err()
        .contains("has no book"));
    assert!(open_book_at(&dir.path().join("missing.arnorabook")).is_err());
}

#[test]
fn details_are_trimmed_and_checked() {
    let dir = tempfile::tempdir().unwrap();
    let open = create_book(&word_fixture(), &dir.path().join("b.arnorabook"), None).unwrap();
    let mut book = db::get_book(&open.conn).unwrap().unwrap();

    book.title = "  Salt Roads  ".into();
    book.language = " ".into();
    let saved = update_details(&open, book.clone()).unwrap();
    assert_eq!(saved.title, "Salt Roads");
    assert_eq!(saved.language, "en");

    book.title = "   ".into();
    assert!(update_details(&open, book.clone()).is_err());

    book.title = "Other".into();
    book.id = uuid::Uuid::new_v4();
    assert_eq!(
        update_details(&open, book).unwrap_err(),
        "That isn't the open book."
    );
}

#[test]
fn preview_reports_what_an_import_would_create() {
    let preview = tauri::async_runtime::block_on(preview_manuscript_import(
        word_fixture().to_string_lossy().to_string(),
        None,
    ))
    .unwrap();
    assert_eq!(preview.book_title, "The Lantern Keeper");
    assert_eq!(preview.chapter_count, 3);
    assert!(tauri::async_runtime::block_on(preview_manuscript_import(
        "/no/such.docx".into(),
        None
    ))
    .is_err());
}

/// Make a book file from the Word fixture and write its print PDF and EPUB,
/// for a visual check: `ARNORA_SAMPLE_DIR=dir cargo test --lib
/// book::tests::write_book_file_samples -- --ignored`.
#[test]
#[ignore]
fn write_book_file_samples() {
    use crate::commands::publish::{create_edition_in, epub, print_pdf};
    use crate::db::publish::EditionKind;

    let dir = PathBuf::from(std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    for (source, stem) in [
        (word_fixture(), "the-lantern-keeper"),
        (scrivener_fixture(), "the-lantern-ledger-scrivener"),
    ] {
        let path = dir.join(format!("{stem}.arnorabook"));
        let _ = std::fs::remove_file(&path);
        let open = create_book(&source, &path, None).unwrap();
        let id = open.book_id;

        let mut print =
            create_edition_in(&open.conn, &id, "Paperback", EditionKind::Paperback).unwrap();
        print.trim_size = Some("6x9".into());
        crate::db::publish::update_edition(&open.conn, &print).unwrap();
        let inputs = print_pdf::gather_inputs(&open.conn, &print.id, 2026).unwrap();
        // The fixtures are shorter than KDP's 24-page minimum, which preflight
        // blocks on export, so lay them out and write the PDF directly.
        let layout = print_pdf::lay_out_inputs(&inputs).unwrap();
        let bytes = print_pdf::export_pdf(&layout, print_pdf::now_datetime()).unwrap();
        std::fs::write(dir.join(format!("{stem}-paperback-6x9.pdf")), bytes).unwrap();
        let narration = dir.join(format!("{stem}-narration"));
        let _ = std::fs::remove_dir_all(&narration);
        crate::commands::publish::narration::write_narration(
            &inputs,
            &narration,
            Some("Ada Thorne"),
            true,
        )
        .unwrap();

        let mut ebook = create_edition_in(&open.conn, &id, "Ebook", EditionKind::Epub).unwrap();
        // One EPUB per store profile; the generic one keeps the plain name.
        // Each has a plain cover and embedded fonts, so the store tweaks show.
        let mut cover = tiny_skia::Pixmap::new(1600, 2560).unwrap();
        cover.fill(tiny_skia::Color::from_rgba8(40, 60, 90, 255));
        let cover = cover.encode_png().unwrap();
        ebook.settings.ebook.embed_fonts = true;
        for store in crate::db::publish::Store::ALL {
            ebook.settings.ebook.store = store;
            crate::db::publish::update_edition(&open.conn, &ebook).unwrap();
            let inputs = epub::gather_inputs(&open.conn, &ebook.id, 2026).unwrap();
            let extras = epub::Extras {
                cover: Some(cover.clone()),
                ornament_png: None,
                ..Default::default()
            };
            let pkg = epub::build_package(&inputs, extras, "2026-12-10T12:00:00Z").unwrap();
            let suffix = match store {
                crate::db::publish::Store::Generic => String::new(),
                other => format!(
                    "-{}",
                    serde_json::to_value(other).unwrap().as_str().unwrap()
                ),
            };
            let epub_path = dir.join(format!("{stem}{suffix}.epub"));
            epub::write_epub(&pkg, epub_path.to_str().unwrap()).unwrap();
        }
    }
}

#[test]
fn matter_found_in_the_manuscript_goes_into_the_book_file() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("ledger.md");
    let chapter = "The keeper climbed the stairs and counted the hours. ".repeat(20);
    std::fs::write(
        &source,
        format!(
            "# The Lantern Ledger\n\nMara Quill\n\n# Dedication\n\nFor the keepers.\n\n\
             # Chapter 1: The Lamp Room\n\n{chapter}\n\n# Chapter 2: Fog\n\n{chapter}\n"
        ),
    )
    .unwrap();
    let open = create_book(&source, &dir.path().join("ledger.arnorabook"), None).unwrap();
    let book = db::get_book_by_id(&open.conn, &open.book_id)
        .unwrap()
        .unwrap();
    assert_eq!(book.title, "The Lantern Ledger");
    assert_eq!(book.author.as_deref(), Some("Mara Quill"));
    let items = crate::db::publish::get_matter_items(&open.conn, &open.book_id).unwrap();
    let kinds: Vec<_> = items.iter().map(|m| m.kind).collect();
    use crate::db::publish::MatterKind;
    assert_eq!(kinds, [MatterKind::Title, MatterKind::Dedication]);
    let built = ir::build_book(&open.conn, &open.book_id).unwrap();
    assert_eq!(chapters(&built).len(), 2);
}

#[test]
fn a_manuscript_that_opens_with_a_picture_gives_every_edition_a_cover() {
    use crate::commands::publish::{cover_build, create_edition_in, epub, print_pdf};
    use crate::db::publish::EditionKind;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("cover.png"),
        crate::test_images::png(200, 300, (120, 30, 30)),
    )
    .unwrap();
    let source = dir.path().join("ledger.md");
    std::fs::write(
        &source,
        "![Cover](cover.png)\n\n# Chapter One\n\nThe lamp was lit.\n\n# Chapter Two\n\nIt went out.\n",
    )
    .unwrap();
    let cover_option = crate::parsers::docx::DocxOptions {
        cover_picture: crate::parsers::docx::CoverPicture::Cover,
        ..Default::default()
    };
    let open = create_book(
        &source,
        &dir.path().join("ledger.arnorabook"),
        Some(&cover_option),
    )
    .unwrap();
    let info = book_info(&open.path, &open.conn).unwrap();
    let found = info
        .cover_picture
        .expect("the book shows its cover picture");
    assert_eq!(
        (found.name.as_str(), found.width_px, found.height_px),
        ("cover.png", 200, 300)
    );

    // The ebook uses it when it has no cover of its own.
    let mut ebook =
        create_edition_in(&open.conn, &open.book_id, "Ebook", EditionKind::Epub).unwrap();
    let inputs = epub::gather_inputs(&open.conn, &ebook.id, 2026).unwrap();
    let mut warnings = Vec::new();
    let cover = epub::read_cover(&inputs, &mut warnings).expect("the manuscript's cover");
    assert_eq!(cover, crate::test_images::png(200, 300, (120, 30, 30)));
    assert!(warnings.is_empty());
    // A cover chosen for the edition wins.
    let own = dir.path().join("own.png");
    std::fs::write(&own, crate::test_images::png(10, 10, (0, 0, 0))).unwrap();
    ebook.settings.ebook.cover_image_path = Some(own.display().to_string());
    crate::db::publish::update_edition(&open.conn, &ebook).unwrap();
    let inputs = epub::gather_inputs(&open.conn, &ebook.id, 2026).unwrap();
    assert_eq!(
        epub::read_cover(&inputs, &mut warnings).unwrap(),
        crate::test_images::png(10, 10, (0, 0, 0))
    );

    // The print cover uses it as front art.
    let mut print = create_edition_in(
        &open.conn,
        &open.book_id,
        "Paperback",
        EditionKind::Paperback,
    )
    .unwrap();
    print.trim_size = Some("6x9".into());
    crate::db::publish::update_edition(&open.conn, &print).unwrap();
    let inputs = print_pdf::gather_inputs(&open.conn, &print.id, 2026).unwrap();
    assert!(cover_build::wanted_for(&inputs));
    assert!(!cover_build::wanted(&inputs.edition.settings.cover));
    let art = cover_build::read_for(&inputs);
    assert_eq!(
        art.front.map(|a| (a.info.width, a.info.height)),
        Some((200, 300))
    );

    // Leaving it out on Update manuscript takes the cover away.
    let options = crate::parsers::docx::DocxOptions {
        cover_picture: crate::parsers::docx::CoverPicture::Skip,
        ..Default::default()
    };
    let mut conn = open.conn;
    crate::commands::manuscript_update::apply_update(&mut conn, &open.book_id, None, Some(options))
        .unwrap();
    assert_eq!(db::get_book_cover(&conn, &open.book_id).unwrap(), None);
    assert!(db::get_assets(&conn, &open.book_id).unwrap().is_empty());
    assert_eq!(book_info(&open.path, &conn).unwrap().cover_picture, None);
}
