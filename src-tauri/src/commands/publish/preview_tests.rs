use super::*;
use crate::commands::publish::create_edition_in;
use crate::commands::publish::print_pdf::gather_inputs;
use crate::db::publish::{update_edition, EditionKind};
use crate::db::{initialize_schema, insert_chapter, insert_scene};
use crate::db::{Chapter, Scene};
use rusqlite::Connection;
use uuid::Uuid;

const PARAGRAPH: &str = "<p>The lamp in the bakery window had been lit before dawn, as it was every morning, and Wren watched the flour drift through its light like snow that had forgotten which way was down.</p>";

/// A short book with one print edition of `kind`.
fn inputs(kind: EditionKind, adjust: impl FnOnce(&mut crate::db::publish::Edition)) -> PrintInputs {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    initialize_schema(&conn).unwrap();
    let book_id = Uuid::new_v4();
    crate::db::insert_test_book(&conn, book_id, "The Lantern Ledger", Some("Mara Quill"));
    for pos in 0..2 {
        let chapter = Chapter::new(book_id, format!("Chapter {pos}"), pos);
        insert_chapter(&conn, &chapter).unwrap();
        let scene = Scene::new(chapter.id, "Scene", 0).with_html(PARAGRAPH.repeat(30));
        insert_scene(&conn, &scene).unwrap();
    }
    let mut edition = create_edition_in(&conn, &book_id, "Print", kind).unwrap();
    adjust(&mut edition);
    update_edition(&conn, &edition).unwrap();
    gather_inputs(&conn, &edition.id, 2026).unwrap()
}

#[test]
fn preview_without_pages_reports_the_layout_only() {
    let cache = Mutex::new(None);
    let preview = preview_with(&cache, &inputs(EditionKind::Paperback, |_| {}), &[], 1.0).unwrap();
    assert!(
        preview.page_count > 2,
        "{} pages, {:?}",
        preview.page_count,
        preview.preflight
    );
    assert!(preview.pages.is_empty());
    assert_eq!((preview.trim_width_in, preview.trim_height_in), (6.0, 9.0));
    assert!(!preview.bleed);
    assert!(preview.passes >= 1);
    // A two-chapter book is under KDP's 24-page minimum.
    assert!(preview
        .preflight
        .iter()
        .any(|i| i.code == "page-count" && i.message.contains("24")));
    assert_eq!(preview.cover.page_count, preview.page_count);
}

#[test]
fn preview_renders_only_existing_pages_in_the_order_asked() {
    let cache = Mutex::new(None);
    let preview = preview_with(
        &cache,
        &inputs(EditionKind::Paperback, |_| {}),
        &[3, 1, 999],
        0.5,
    )
    .unwrap();
    let numbers: Vec<usize> = preview.pages.iter().map(|p| p.page).collect();
    assert_eq!(numbers, vec![3, 1]);
    let page = &preview.pages[0];
    assert!(page.data_url.starts_with("data:image/png;base64,"));
    // 6in x 72pt x 0.5 px/pt.
    assert_eq!(page.width_px, 216);
}

#[test]
fn unchanged_inputs_reuse_the_cached_layout() {
    let cache = Mutex::new(None);
    let book = inputs(EditionKind::Paperback, |_| {});
    preview_with(&cache, &book, &[], 1.0).unwrap();
    let first = Arc::clone(&cache.lock().unwrap().as_ref().unwrap().1);
    preview_with(&cache, &book, &[1], 1.0).unwrap();
    let second = Arc::clone(&cache.lock().unwrap().as_ref().unwrap().1);
    assert!(Arc::ptr_eq(&first, &second));
}

#[test]
fn a_changed_edition_lays_out_again() {
    let cache = Mutex::new(None);
    let six_by_nine = inputs(EditionKind::Paperback, |_| {});
    let five_by_eight = inputs(EditionKind::Paperback, |e| e.trim_size = Some("5x8".into()));
    assert_ne!(
        layout_key(&six_by_nine).unwrap(),
        layout_key(&five_by_eight).unwrap()
    );
    preview_with(&cache, &six_by_nine, &[], 1.0).unwrap();
    let smaller = preview_with(&cache, &five_by_eight, &[], 1.0).unwrap();
    assert_eq!((smaller.trim_width_in, smaller.trim_height_in), (5.0, 8.0));
}

#[test]
fn custom_margins_change_the_key() {
    let auto = inputs(EditionKind::Paperback, |_| {});
    let mut custom = auto.clone();
    custom.edition.settings.custom_margins_in = Some(MarginsIn {
        top: 0.75,
        bottom: 0.75,
        inside: 0.875,
        outside: 0.5,
    });
    assert_ne!(layout_key(&auto).unwrap(), layout_key(&custom).unwrap());
}

#[test]
fn bleed_is_reported() {
    let cache = Mutex::new(None);
    let preview = preview_with(
        &cache,
        &inputs(EditionKind::Ingram, |e| e.settings.bleed = true),
        &[],
        1.0,
    )
    .unwrap();
    assert!(preview.bleed);
}

#[test]
fn the_global_preview_uses_the_shared_cache() {
    let preview = preview(&inputs(EditionKind::Hardcover, |_| {}), &[1], 0.25).unwrap();
    assert_eq!(preview.pages.len(), 1);
}

#[test]
fn ebook_editions_have_no_print_layout() {
    let mut book = inputs(EditionKind::Paperback, |_| {});
    book.edition.kind = EditionKind::Epub;
    assert!(layout_key(&book).is_err());
    let cache = Mutex::new(None);
    assert!(preview_with(&cache, &book, &[], 1.0).is_err());
}
