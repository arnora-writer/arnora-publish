use super::*;
use crate::db::publish::{Edition, EditionKind, STARGAZER_PRESET_ID};
use uuid::Uuid;

fn book() -> (Connection, Uuid) {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    crate::db::initialize_schema(&conn).unwrap();
    let id = Uuid::new_v4();
    crate::db::insert_test_book(&conn, id, "The Lantern Ledger", Some("Mara Quill"));
    (conn, id)
}

fn stargazer() -> Uuid {
    Uuid::parse_str(STARGAZER_PRESET_ID).unwrap()
}

fn custom(conn: &Connection, name: &str) -> Preset {
    let base = pdb::get_preset(conn, &stargazer()).unwrap().unwrap();
    pdb::duplicate_preset(conn, &base, name.into()).unwrap()
}

fn profile(conn: &Connection, name: &str) -> PenNameProfile {
    let p = PenNameProfile::new(name.into());
    pdb::insert_pen_name_profile(conn, &p).unwrap();
    p
}

fn names(conn: &Connection) -> Vec<String> {
    custom_presets(conn)
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect()
}

fn pen_names(conn: &Connection) -> Vec<String> {
    pdb::get_pen_name_profiles(conn)
        .unwrap()
        .into_iter()
        .map(|p| p.pen_name)
        .collect()
}

#[test]
fn a_new_book_item_reaches_the_library_and_then_other_books() {
    let lib = crate::library::open_in_memory();
    let (a, _) = book();
    let (b, _) = book();
    let preset = custom(&a, "Northlight trade");
    profile(&a, "Mara Quill");

    let report = sync_book(&lib, &a).unwrap();
    assert_eq!(report.to_library, 2);
    assert_eq!(report.to_book, 0);
    assert_eq!(names(&lib), ["Northlight trade"]);
    // The library keeps the base even though it holds no built-ins.
    assert_eq!(
        pdb::get_preset(&lib, &preset.id).unwrap().unwrap().based_on,
        Some(stargazer())
    );

    let report = sync_book(&lib, &b).unwrap();
    assert_eq!(report.to_book, 2);
    assert_eq!(names(&b), ["Northlight trade"]);
    assert_eq!(pen_names(&b), ["Mara Quill"]);
    let copied = pdb::get_preset(&b, &preset.id).unwrap().unwrap();
    assert_eq!(copied.based_on, Some(stargazer()));
    assert_eq!(copied.modified_at, preset.modified_at);

    // A second sync has nothing to do.
    assert_eq!(sync_book(&lib, &b).unwrap(), SyncReport::default());
}

#[test]
fn the_later_change_wins_on_either_side() {
    let lib = crate::library::open_in_memory();
    let (a, _) = book();
    let (b, _) = book();
    let mut preset = custom(&a, "Draft");
    let mut pen = profile(&a, "Mara Quill");
    sync_book(&lib, &a).unwrap();
    sync_book(&lib, &b).unwrap();

    // Changed in book A later: the library and then book B follow.
    preset.name = "Final".into();
    preset.modified_at = "2999-01-01T00:00:00+00:00".into();
    put_preset(&a, &preset).unwrap();
    pen.imprint = Some("Northlight Books".into());
    pen.modified_at = "2999-01-01T00:00:00.5+00:00".into();
    put_profile(&a, &pen).unwrap();
    let report = sync_book(&lib, &a).unwrap();
    assert_eq!(report.to_library, 2);
    sync_book(&lib, &b).unwrap();
    assert_eq!(names(&b), ["Final"]);
    assert_eq!(
        pdb::get_pen_name_profile(&b, &pen.id)
            .unwrap()
            .unwrap()
            .imprint
            .as_deref(),
        Some("Northlight Books")
    );

    // An older copy in a book never overwrites the library.
    preset.name = "Stale".into();
    preset.modified_at = "2000-01-01T00:00:00+00:00".into();
    put_preset(&b, &preset).unwrap();
    let report = sync_book(&lib, &b).unwrap();
    assert_eq!(report.to_library, 0);
    assert_eq!(report.to_book, 1);
    assert_eq!(names(&b), ["Final"]);
}

#[test]
fn deleted_items_leave_other_books_unless_an_edition_uses_them() {
    let lib = crate::library::open_in_memory();
    let (a, _) = book();
    let (b, b_id) = book();
    let unused = custom(&a, "Unused");
    let used = custom(&a, "Used");
    let pen = profile(&a, "Mara Quill");
    let spare = profile(&a, "Spare");
    sync_book(&lib, &a).unwrap();
    sync_book(&lib, &b).unwrap();

    let mut edition = Edition::new(b_id, "Paperback".into(), EditionKind::Paperback, 0);
    edition.preset_id = Some(used.id);
    edition.pen_name_profile_id = Some(pen.id);
    pdb::insert_edition(&b, &edition).unwrap();

    for (kind, id) in [
        (ItemKind::Preset, unused.id),
        (ItemKind::Preset, used.id),
        (ItemKind::PenName, pen.id),
        (ItemKind::PenName, spare.id),
    ] {
        forget_item(&lib, kind, &id).unwrap();
        // Forgetting twice is fine.
        forget_item(&lib, kind, &id).unwrap();
        assert!(is_deleted(&lib, &id).unwrap());
    }
    assert!(names(&lib).is_empty());

    let report = sync_book(&lib, &b).unwrap();
    assert_eq!(report.removed_from_book, 2);
    assert_eq!(report.to_library, 0);
    assert_eq!(names(&b), ["Used"]);
    assert_eq!(pen_names(&b), ["Mara Quill"]);
    // The kept ones don't come back to the library.
    assert!(names(&lib).is_empty());

    undelete(&lib, &unused.id).unwrap();
    assert!(!is_deleted(&lib, &unused.id).unwrap());
}

#[test]
fn built_ins_never_sync_and_a_book_copy_drops_a_base_it_lacks() {
    let lib = crate::library::open_in_memory();
    let (a, _) = book();
    let (b, _) = book();
    let parent = custom(&a, "Parent");
    let mut child = pdb::duplicate_preset(&a, &parent, "Child".into()).unwrap();
    sync_book(&lib, &a).unwrap();
    assert!(pdb::get_preset(&lib, &stargazer()).unwrap().is_none());

    // Write only the child into book B: its base isn't there, so it's dropped.
    child.modified_at = "2999-01-01T00:00:00+00:00".into();
    put_preset_in_book(&b, &child).unwrap();
    assert_eq!(
        pdb::get_preset(&b, &child.id).unwrap().unwrap().based_on,
        None
    );

    // A library item with a built-in's id never replaces the built-in.
    let mut fake = pdb::get_preset(&a, &stargazer()).unwrap().unwrap();
    fake.name = "Hijack".into();
    fake.modified_at = "2999-01-01T00:00:00+00:00".into();
    put_preset(&lib, &fake).unwrap();
    sync_book(&lib, &b).unwrap();
    assert_eq!(
        pdb::get_preset(&b, &stargazer()).unwrap().unwrap().name,
        "Stargazer"
    );
}

#[test]
fn timestamps_compare_as_times() {
    assert!(is_newer(
        "2026-01-01T00:00:00.5+00:00",
        "2026-01-01T00:00:00.123456789+00:00"
    ));
    assert!(is_newer(
        "2026-01-01T01:00:00+01:00",
        "2025-12-31T23:59:59Z"
    ));
    assert!(!is_newer("2026-01-01T00:00:00Z", "2026-01-01T00:00:00Z"));
    assert!(is_newer("b", "a"));
}

fn join(book: &Connection, id: Uuid, series: Uuid, n: &str) {
    pdb::series::set_book_series(
        book,
        &id,
        &pdb::BookSeries {
            series_id: Some(series),
            series_number: Some(n.into()),
        },
    )
    .unwrap();
}

#[test]
fn series_sync_and_each_book_lists_itself() {
    let lib = crate::library::open_in_memory();
    let (a, a_id) = book();
    let (b, b_id) = book();
    b.execute("UPDATE book SET title = 'Second Light'", [])
        .unwrap();
    let series = pdb::Series::new("The Lantern Ledger".into());
    pdb::series::put_series(&a, &series).unwrap();
    join(&a, a_id, series.id, "1");

    sync_book(&lib, &a).unwrap();
    let in_lib = pdb::series::get_series(&lib, &series.id).unwrap().unwrap();
    assert_eq!(in_lib.books.len(), 1);
    assert_eq!(in_lib.books[0].book_id, Some(a_id));

    // The second book gets the series, joins it, and the library follows.
    sync_book(&lib, &b).unwrap();
    join(&b, b_id, series.id, "2");
    let report = sync_book(&lib, &b).unwrap();
    assert_eq!(report.to_library, 1);
    let titles: Vec<_> = pdb::series::get_series(&lib, &series.id)
        .unwrap()
        .unwrap()
        .in_order()
        .iter()
        .map(|b| b.title.clone())
        .collect();
    assert_eq!(titles, ["The Lantern Ledger", "Second Light"]);

    // The first book picks up the second when it next opens.
    sync_book(&lib, &a).unwrap();
    assert_eq!(
        pdb::series::get_series(&a, &series.id)
            .unwrap()
            .unwrap()
            .books
            .len(),
        2
    );
}

#[test]
fn a_deleted_series_stays_only_where_a_book_is_in_it() {
    let lib = crate::library::open_in_memory();
    let (a, a_id) = book();
    let (b, _) = book();
    let series = pdb::Series::new("Northlight Tales".into());
    pdb::series::put_series(&a, &series).unwrap();
    join(&a, a_id, series.id, "1");
    sync_book(&lib, &a).unwrap();
    sync_book(&lib, &b).unwrap();
    assert!(pdb::series::get_series(&b, &series.id).unwrap().is_some());

    forget_item(&lib, ItemKind::Series, &series.id).unwrap();
    let report = sync_book(&lib, &b).unwrap();
    assert_eq!(report.removed_from_book, 1);
    assert!(pdb::series::get_series(&b, &series.id).unwrap().is_none());
    sync_book(&lib, &a).unwrap();
    assert!(
        pdb::series::get_series(&a, &series.id).unwrap().is_some(),
        "a book in the series keeps it"
    );
    assert!(pdb::series::get_series(&lib, &series.id).unwrap().is_none());
}

#[test]
fn an_older_library_learns_series_tombstones() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE deleted_items (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL CHECK (kind IN ('preset', 'pen_name')),
            deleted_at TEXT NOT NULL
        );
        INSERT INTO deleted_items VALUES ('x', 'preset', '2026-01-01T00:00:00Z');",
    )
    .unwrap();
    upgrade(&conn).unwrap();
    upgrade(&conn).unwrap();
    assert!(is_deleted(&conn, &Uuid::nil()).is_ok());
    let id = Uuid::new_v4();
    forget_item(&conn, ItemKind::Series, &id).unwrap();
    assert!(is_deleted(&conn, &id).unwrap());
    let kept: i64 = conn
        .query_row("SELECT COUNT(*) FROM deleted_items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, 2, "old tombstones are kept");
}
