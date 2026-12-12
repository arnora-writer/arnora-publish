use super::*;
use uuid::Uuid;

fn book_with_chapter(conn: &Connection) -> (BookMeta, Chapter) {
    let book = BookMeta::new("The Lantern Ledger");
    insert_book(conn, &book).unwrap();
    let chapter = Chapter::new(book.id, "One", 0);
    insert_chapter(conn, &chapter).unwrap();
    (book, chapter)
}

#[test]
fn a_new_file_is_stamped_and_reopens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.arnorabook");
    {
        let conn = create_book_file(&path).unwrap();
        insert_book(&conn, &BookMeta::new("Northlight")).unwrap();
    }
    let conn = open_book_file(&path).unwrap();
    assert_eq!(pragma_i32(&conn, "application_id").unwrap(), APPLICATION_ID);
    assert_eq!(pragma_i32(&conn, "user_version").unwrap(), SCHEMA_VERSION);
    assert_eq!(get_book(&conn).unwrap().unwrap().title, "Northlight");
    // Rollback journal, so the book stays a single file.
    let journal: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_ne!(journal.to_lowercase(), "wal");
}

#[test]
fn create_refuses_to_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.arnorabook");
    std::fs::write(&path, b"keep me").unwrap();
    assert!(matches!(
        create_book_file(&path),
        Err(BookFileError::AlreadyExists(_))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
}

#[test]
fn open_rejects_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("notes.arnorabook");
    std::fs::write(&text, b"not a database").unwrap();
    assert!(matches!(
        open_book_file(&text),
        Err(BookFileError::NotABookFile(_))
    ));

    let other = dir.path().join("other.sqlite");
    Connection::open(&other)
        .unwrap()
        .execute_batch("CREATE TABLE t (x)")
        .unwrap();
    assert!(matches!(
        open_book_file(&other),
        Err(BookFileError::NotABookFile(_))
    ));

    assert!(matches!(
        open_book_file(&dir.path().join("missing.arnorabook")),
        Err(BookFileError::NotABookFile(_))
    ));
}

#[test]
fn open_refuses_a_file_from_a_newer_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.arnorabook");
    let conn = create_book_file(&path).unwrap();
    conn.execute_batch(&format!("PRAGMA user_version = {}", SCHEMA_VERSION + 1))
        .unwrap();
    drop(conn);
    assert!(matches!(open_book_file(&path), Err(BookFileError::TooNew)));
    assert_eq!(
        String::from(BookFileError::TooNew),
        "This book was saved by a newer version of Arnora Publish. Update the app to open it."
    );
}

#[test]
fn initialize_is_idempotent() {
    let conn = open_in_memory().unwrap();
    initialize_schema(&conn).unwrap();
    initialize_schema(&conn).unwrap();
    assert!(get_book(&conn).unwrap().is_none());
}

#[test]
fn book_details_update_but_keep_id_and_created_at() {
    let conn = open_in_memory().unwrap();
    let (book, _) = book_with_chapter(&conn);
    let mut edited = book.clone();
    edited.subtitle = Some("A Novel".into());
    edited.author = Some("Mara Quill".into());
    edited.language = "en-GB".into();
    update_book(&conn, &edited).unwrap();
    let stored = get_book(&conn).unwrap().unwrap();
    assert_eq!(stored.id, book.id);
    assert_eq!(stored.created_at, book.created_at);
    assert_eq!(stored.subtitle.as_deref(), Some("A Novel"));
    assert_eq!(stored.author.as_deref(), Some("Mara Quill"));
    assert_eq!(stored.language, "en-GB");

    let mut missing = book;
    missing.id = Uuid::new_v4();
    assert!(update_book(&conn, &missing).is_err());
}

#[test]
fn chapters_and_scenes_come_back_in_order() {
    let conn = open_in_memory().unwrap();
    let (book, one) = book_with_chapter(&conn);
    let part = Chapter::new(book.id, "Part One", -1).with_is_part(true);
    insert_chapter(&conn, &part).unwrap();
    insert_scene(
        &conn,
        &Scene::new(one.id, "Second", 1).with_html("<p>b</p>"),
    )
    .unwrap();
    insert_scene(&conn, &Scene::new(one.id, "First", 0).with_html("<p>a</p>")).unwrap();

    let chapters = get_chapters(&conn, &book.id).unwrap();
    assert_eq!(
        chapters
            .iter()
            .map(|c| (c.title.as_str(), c.is_part))
            .collect::<Vec<_>>(),
        [("Part One", true), ("One", false)]
    );
    let scenes = get_scenes(&conn, &one.id).unwrap();
    assert_eq!(
        scenes.iter().map(|s| s.html.as_str()).collect::<Vec<_>>(),
        ["<p>a</p>", "<p>b</p>"]
    );

    delete_scene(&conn, &scenes[0].id).unwrap();
    assert_eq!(get_scenes(&conn, &one.id).unwrap().len(), 1);
    delete_chapter(&conn, &one.id).unwrap();
    assert!(get_scenes(&conn, &one.id).unwrap().is_empty());
}

#[test]
fn replace_manuscript_swaps_every_chapter() {
    let mut conn = open_in_memory().unwrap();
    let (book, old) = book_with_chapter(&conn);
    insert_scene(&conn, &Scene::new(old.id, "Old", 0)).unwrap();

    let new = Chapter::new(book.id, "New", 0);
    let scene = Scene::new(new.id, "New scene", 0).with_html("<p>new</p>");
    replace_manuscript(&mut conn, &book.id, std::slice::from_ref(&new), &[scene]).unwrap();

    let chapters = get_chapters(&conn, &book.id).unwrap();
    assert_eq!(chapters, std::slice::from_ref(&new));
    assert!(get_scenes(&conn, &old.id).unwrap().is_empty());
    assert_eq!(get_scenes(&conn, &new.id).unwrap()[0].html, "<p>new</p>");
}

#[test]
fn replace_manuscript_rolls_back_on_failure() {
    let mut conn = open_in_memory().unwrap();
    let (book, old) = book_with_chapter(&conn);
    // A scene whose chapter isn't in the batch breaks the foreign key.
    let orphan = Scene::new(Uuid::new_v4(), "Orphan", 0);
    assert!(replace_manuscript(&mut conn, &book.id, &[], &[orphan]).is_err());
    assert_eq!(get_chapters(&conn, &book.id).unwrap(), [old]);
}

#[test]
fn source_is_stored_and_replaced() {
    let conn = open_in_memory().unwrap();
    let (book, _) = book_with_chapter(&conn);
    assert!(get_source(&conn, &book.id).unwrap().is_none());
    let mut source = Source {
        kind: SourceKind::Docx,
        path: "/books/ledger.docx".into(),
        content_hash: "abc".into(),
        options: "{}".into(),
        imported_at: "2026-12-10T00:00:00Z".into(),
    };
    set_source(&conn, &book.id, &source).unwrap();
    source.kind = SourceKind::Markdown;
    source.content_hash = "def".into();
    set_source(&conn, &book.id, &source).unwrap();
    assert_eq!(get_source(&conn, &book.id).unwrap(), Some(source));
}

#[test]
fn source_kinds_round_trip_as_text() {
    for kind in [
        SourceKind::Docx,
        SourceKind::Markdown,
        SourceKind::Scrivener,
    ] {
        assert_eq!(SourceKind::parse(kind.as_str()), Some(kind));
    }
    assert_eq!(SourceKind::parse("pages"), None);
}

#[test]
fn images_are_kept_by_content() {
    let conn = open_in_memory().unwrap();
    let (book, _) = book_with_chapter(&conn);
    let a = ImportedImage::new("a.png", crate::test_images::png(3, 3, (0, 0, 0))).unwrap();
    let b = ImportedImage::new("b.png", crate::test_images::png(4, 3, (0, 0, 0))).unwrap();
    assert_eq!(
        a.id,
        ImportedImage::new("again.png", a.data.clone()).unwrap().id,
        "the id comes from the bytes"
    );
    assert_ne!(a.id, b.id);
    assert!(ImportedImage::new("x.gif", b"GIF89a".to_vec()).is_none());
    sync_assets(&conn, &book.id, &[a.clone(), b.clone(), a.clone()]).unwrap();
    assert_eq!(get_assets(&conn, &book.id).unwrap().len(), 2);
    sync_assets(&conn, &book.id, std::slice::from_ref(&b)).unwrap();
    let stored = get_assets(&conn, &book.id).unwrap();
    assert_eq!(stored, vec![(b.id, b.data.clone())]);
    sync_assets(&conn, &book.id, &[]).unwrap();
    assert!(get_assets(&conn, &book.id).unwrap().is_empty());
}

fn encode(img: image::DynamicImage, format: image::ImageFormat) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

#[test]
fn transparent_pictures_are_flattened_onto_white() {
    use image::{DynamicImage, ImageBuffer, LumaA, Rgb, Rgba};
    let decode = |bytes: &[u8]| image::load_from_memory(bytes).unwrap();

    // Half-transparent red becomes pink, with no alpha left.
    let red = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(2, 2, Rgba([255, 0, 0, 128])));
    let flat = ImportedImage::new("red.png", encode(red, image::ImageFormat::Png)).unwrap();
    let img = decode(&flat.data);
    assert!(!img.color().has_alpha());
    assert_eq!(img.to_rgb8().get_pixel(0, 0).0, [255, 127, 127]);

    // Grey with alpha stays grey.
    let grey = DynamicImage::ImageLumaA8(ImageBuffer::from_pixel(2, 2, LumaA([0, 0])));
    let flat = ImportedImage::new("grey.png", encode(grey, image::ImageFormat::Png)).unwrap();
    let img = decode(&flat.data);
    assert_eq!(img.color(), image::ColorType::L8);
    assert_eq!(
        img.to_luma8().get_pixel(1, 1).0,
        [255],
        "fully clear is white"
    );

    // Opaque PNGs and JPEGs keep their bytes.
    for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
        let rgb = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(2, 2, Rgb([10, 20, 30])));
        let bytes = encode(rgb, format);
        let kept = ImportedImage::new("kept", bytes.clone()).unwrap();
        assert_eq!(kept.data, bytes, "{format:?}");
    }
    assert_eq!(
        ImportedImage::new(
            "j.jpg",
            encode(DynamicImage::new_rgb8(1, 1), image::ImageFormat::Jpeg)
        )
        .unwrap()
        .media_type,
        "image/jpeg"
    );
}

#[test]
fn a_version_1_file_moves_its_edition_series_into_a_series() {
    use crate::db::publish::{self as pdb, Edition, EditionKind};
    let conn = open_in_memory().unwrap();
    let (book, _) = book_with_chapter(&conn);
    let profile = pdb::PenNameProfile::new("Mara Quill".into());
    pdb::insert_pen_name_profile(&conn, &profile).unwrap();
    for (i, (kind, number)) in [(EditionKind::Paperback, "2"), (EditionKind::Epub, "9")]
        .into_iter()
        .enumerate()
    {
        let mut e = Edition::new(book.id, format!("E{i}"), kind, i as i32);
        e.series_name = Some(" The Lantern Ledger ".into());
        e.series_number = Some(number.into());
        e.pen_name_profile_id = Some(profile.id);
        pdb::insert_edition(&conn, &e).unwrap();
    }
    // Make it look like a file from 0.2.0.
    conn.execute_batch("DELETE FROM book_series; DELETE FROM series; PRAGMA user_version = 1;")
        .unwrap();
    initialize_schema(&conn).unwrap();
    assert_eq!(pragma_i32(&conn, "user_version").unwrap(), SCHEMA_VERSION);
    let list = pdb::series::get_series_list(&conn).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "The Lantern Ledger");
    assert_eq!(list[0].pen_name_profile_id, Some(profile.id));
    let own = pdb::series::get_book_series(&conn, &book.id).unwrap();
    assert_eq!(own.series_id, Some(list[0].id));
    assert_eq!(
        own.series_number.as_deref(),
        Some("2"),
        "the first edition's number"
    );
    // Running again changes nothing.
    conn.execute_batch("PRAGMA user_version = 1;").unwrap();
    initialize_schema(&conn).unwrap();
    assert_eq!(pdb::series::get_series_list(&conn).unwrap().len(), 1);
}

#[test]
fn a_version_2_file_learns_epub_sources_and_keeps_its_own() {
    let conn = open_in_memory().unwrap();
    let (book, _) = book_with_chapter(&conn);
    // Make it look like a file from 0.3.x, whose source table allowed no EPUB.
    conn.execute_batch(
        "DROP TABLE source;
         CREATE TABLE source (
             book_id TEXT PRIMARY KEY REFERENCES book(id) ON DELETE CASCADE,
             kind TEXT NOT NULL CHECK (kind IN ('docx', 'markdown', 'scrivener')),
             path TEXT NOT NULL,
             content_hash TEXT NOT NULL,
             options TEXT NOT NULL DEFAULT '{}',
             imported_at TEXT NOT NULL
         );
         PRAGMA user_version = 2;",
    )
    .unwrap();
    let source = |kind| Source {
        kind,
        path: "/books/ledger.docx".into(),
        content_hash: "abc".into(),
        options: "{}".into(),
        imported_at: "2026-12-01T00:00:00Z".into(),
    };
    set_source(&conn, &book.id, &source(SourceKind::Docx)).unwrap();
    assert!(set_source(&conn, &book.id, &source(SourceKind::Epub)).is_err());

    initialize_schema(&conn).unwrap();
    assert_eq!(pragma_i32(&conn, "user_version").unwrap(), SCHEMA_VERSION);
    assert_eq!(
        get_source(&conn, &book.id).unwrap().unwrap().kind,
        SourceKind::Docx
    );
    set_source(&conn, &book.id, &source(SourceKind::Epub)).unwrap();
    assert_eq!(
        get_source(&conn, &book.id).unwrap().unwrap().kind,
        SourceKind::Epub
    );
    // Running again changes nothing, and deleting the book still clears it.
    book::allow_epub_source(&conn).unwrap();
    conn.execute("DELETE FROM book", []).unwrap();
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM source", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn a_version_3_file_learns_the_book_cover() {
    let conn = open_in_memory().unwrap();
    let (book, _) = book_with_chapter(&conn);
    // A file from 0.4.0: the book table has no cover column.
    conn.execute_batch("ALTER TABLE book DROP COLUMN cover_asset_id; PRAGMA user_version = 3;")
        .unwrap();
    assert!(get_book_cover(&conn, &book.id).is_err());

    initialize_schema(&conn).unwrap();
    assert_eq!(pragma_i32(&conn, "user_version").unwrap(), SCHEMA_VERSION);
    assert_eq!(get_book_cover(&conn, &book.id).unwrap(), None);
    let image = ImportedImage::new("cover.png", crate::test_images::png(4, 6, (1, 2, 3))).unwrap();
    sync_assets(&conn, &book.id, std::slice::from_ref(&image)).unwrap();
    set_book_cover(&conn, &book.id, Some(&image.id)).unwrap();
    assert_eq!(get_book_cover(&conn, &book.id).unwrap(), Some(image.id));
    assert_eq!(
        get_asset(&conn, &image.id).unwrap().map(|(name, _)| name),
        Some("cover.png".into())
    );
    // Running it again changes nothing.
    add_cover_asset(&conn).unwrap();
    set_book_cover(&conn, &book.id, None).unwrap();
    assert_eq!(get_book_cover(&conn, &book.id).unwrap(), None);
}
