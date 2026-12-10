use super::*;
use crate::db::initialize_schema;
use crate::db::publish::{
    EditionKind, MatterKind, Paper, Placement, MOONFISH_PRESET_ID, STARGAZER_PRESET_ID,
};
use rusqlite::params;

fn setup() -> (Connection, Uuid) {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    initialize_schema(&conn).unwrap();
    let book_id = Uuid::new_v4();
    crate::db::insert_test_book(&conn, book_id, "Book", None);
    (conn, book_id)
}

fn book_modified(conn: &Connection, book_id: &Uuid) -> String {
    conn.query_row(
        "SELECT modified_at FROM book WHERE id = ?1",
        params![book_id.to_string()],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn trim_sizes_parse_in_inches() {
    assert_eq!(parse_trim_size("6x9"), Some((6.0, 9.0)));
    assert_eq!(parse_trim_size("5.5 X 8.5"), Some((5.5, 8.5)));
    assert_eq!(parse_trim_size("5×8"), Some((5.0, 8.0)));
    for bad in [
        "",
        "6",
        "6x",
        "x9",
        "0x9",
        "-6x9",
        "six x nine",
        "NaNx9",
        "infx9",
    ] {
        assert_eq!(parse_trim_size(bad), None, "{bad:?}");
    }
}

#[test]
fn ids_are_validated() {
    assert!(parse_id("not-a-uuid").unwrap_err().contains("Invalid id"));
    let id = Uuid::new_v4();
    assert_eq!(parse_id(&id.to_string()).unwrap(), id);
}

#[test]
fn create_edition_appends_and_touches_the_project() {
    let (conn, book_id) = setup();
    let first = create_edition_in(&conn, &book_id, "  Paperback ", EditionKind::Paperback).unwrap();
    let second = create_edition_in(&conn, &book_id, "Ebook", EditionKind::Epub).unwrap();
    assert_eq!(first.name, "Paperback");
    assert_eq!((first.position, second.position), (0, 1));
    assert_ne!(book_modified(&conn, &book_id), "2000-01-01");

    assert!(create_edition_in(&conn, &book_id, "  ", EditionKind::Epub)
        .unwrap_err()
        .contains("can't be empty"));
    assert!(
        create_edition_in(&conn, &Uuid::new_v4(), "X", EditionKind::Epub)
            .unwrap_err()
            .contains("Book not found")
    );
}

#[test]
fn update_edition_validates_trim_and_clears_print_fields_for_epub() {
    let (conn, book_id) = setup();
    let mut print = create_edition_in(&conn, &book_id, "Print", EditionKind::Hardcover).unwrap();
    print.trim_size = Some("nine by six".into());
    assert!(update_edition_in(&conn, print.clone())
        .unwrap_err()
        .contains("Trim size"));

    print.trim_size = Some("5.5x8.5".into());
    print.preset_id = Some(Uuid::parse_str(STARGAZER_PRESET_ID).unwrap());
    let stored = update_edition_in(&conn, print.clone()).unwrap();
    assert_eq!(stored.trim_size.as_deref(), Some("5.5x8.5"));
    assert_eq!(stored.preset_id, print.preset_id);

    // Switching to EPUB drops trim and paper.
    let mut ebook = stored;
    ebook.kind = EditionKind::Epub;
    ebook.paper = Some(Paper::White);
    let stored = update_edition_in(&conn, ebook).unwrap();
    assert_eq!(stored.trim_size, None);
    assert_eq!(stored.paper, None);

    let mut blank = stored.clone();
    blank.name = " ".into();
    assert!(update_edition_in(&conn, blank).is_err());

    let ghost = Edition::new(book_id, "Ghost".into(), EditionKind::Epub, 9);
    assert!(update_edition_in(&conn, ghost)
        .unwrap_err()
        .contains("Edition not found"));

    // A preset id that doesn't exist is refused by the database.
    let mut bad_preset = print;
    bad_preset.preset_id = Some(Uuid::new_v4());
    assert!(update_edition_in(&conn, bad_preset).is_err());
}

#[test]
fn matter_items_default_their_placement_and_move_to_the_end() {
    let (conn, book_id) = setup();
    let title = create_matter_item_in(&conn, &book_id, MatterKind::Title, None).unwrap();
    let about = create_matter_item_in(&conn, &book_id, MatterKind::AboutAuthor, None).unwrap();
    let acks = create_matter_item_in(&conn, &book_id, MatterKind::Acknowledgments, None).unwrap();
    let custom =
        create_matter_item_in(&conn, &book_id, MatterKind::Custom, Some(Placement::Back)).unwrap();
    assert_eq!(title.placement, Placement::Front);
    assert_eq!(about.placement, Placement::Back);
    assert_eq!(custom.placement, Placement::Back);
    assert_eq!((about.position, acks.position, custom.position), (0, 1, 2));

    // Moving the title to the back puts it last there.
    let mut moved = title.clone();
    moved.placement = Placement::Back;
    moved.content_html = "<p>The Book</p>".into();
    let stored = update_matter_item_in(&conn, moved).unwrap();
    assert_eq!(stored.placement, Placement::Back);
    assert_eq!(stored.content_html, "<p>The Book</p>");
    let order: Vec<Uuid> = pdb::get_matter_items(&conn, &book_id)
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(order, vec![about.id, acks.id, custom.id, title.id]);

    // Editing without moving keeps the position.
    let mut edited = stored;
    edited.title = Some("Title page".into());
    let stored = update_matter_item_in(&conn, edited).unwrap();
    assert_eq!(stored.position, 3);

    assert!(
        create_matter_item_in(&conn, &Uuid::new_v4(), MatterKind::Title, None)
            .unwrap_err()
            .contains("Book not found")
    );
    let ghost = MatterItem::new(book_id, MatterKind::Title, Placement::Front, 0);
    assert!(update_matter_item_in(&conn, ghost)
        .unwrap_err()
        .contains("not found"));
}

#[test]
fn builtin_presets_are_protected_and_copies_are_editable() {
    let (conn, _) = setup();
    let builtin_id = Uuid::parse_str(MOONFISH_PRESET_ID).unwrap();
    let builtin = pdb::get_preset(&conn, &builtin_id).unwrap().unwrap();
    assert!(update_preset_in(&conn, builtin.clone())
        .unwrap_err()
        .contains("Duplicate it"));
    assert!(delete_preset_in(&conn, &builtin_id)
        .unwrap_err()
        .contains("built-in"));

    let mut copy = duplicate_preset_in(&conn, &builtin_id, " My Moonfish ").unwrap();
    assert_eq!(copy.name, "My Moonfish");
    copy.settings.drop_cap = true;
    let stored = update_preset_in(&conn, copy.clone()).unwrap();
    assert!(stored.settings.drop_cap);

    let mut unnamed = stored.clone();
    unnamed.name = "".into();
    assert!(update_preset_in(&conn, unnamed).is_err());
    assert!(duplicate_preset_in(&conn, &builtin_id, "").is_err());
    assert!(duplicate_preset_in(&conn, &Uuid::new_v4(), "X")
        .unwrap_err()
        .contains("Preset not found"));

    delete_preset_in(&conn, &copy.id).unwrap();
    assert!(delete_preset_in(&conn, &copy.id)
        .unwrap_err()
        .contains("Preset not found"));
}

#[test]
fn pen_name_profiles_need_a_name() {
    let (conn, _) = setup();
    assert!(create_pen_name_profile_in(&conn, " ").is_err());
    let mut profile = create_pen_name_profile_in(&conn, " Ada Thorne ").unwrap();
    assert_eq!(profile.pen_name, "Ada Thorne");
    profile.imprint = Some("Harbor Lane Press".into());
    let stored = update_pen_name_profile_in(&conn, profile.clone()).unwrap();
    assert_eq!(stored.imprint.as_deref(), Some("Harbor Lane Press"));

    let mut unnamed = stored;
    unnamed.pen_name = "".into();
    assert!(update_pen_name_profile_in(&conn, unnamed).is_err());
    assert!(
        update_pen_name_profile_in(&conn, PenNameProfile::new("Ghost".into()))
            .unwrap_err()
            .contains("not found")
    );
}

#[test]
fn ipc_payloads_deserialize_from_the_shapes_the_frontend_sends() {
    let kind: EditionKind = serde_json::from_str("\"ingram\"").unwrap();
    assert_eq!(kind, EditionKind::Ingram);
    let kind: MatterKind = serde_json::from_str("\"about-author\"").unwrap();
    assert_eq!(kind, MatterKind::AboutAuthor);
    assert!(serde_json::from_str::<EditionKind>("\"audiobook\"").is_err());

    let flags: PrintFlags = serde_json::from_value(serde_json::json!({
        "target": "scene",
        "target_id": Uuid::nil(),
        "overrides": { "ornament": false }
    }))
    .unwrap();
    assert_eq!(flags.overrides.ornament, Some(false));
    assert_eq!(flags.overrides.drop_cap, None);

    // An edition round-trips through JSON unchanged.
    let edition = Edition::new(Uuid::new_v4(), "Print".into(), EditionKind::Paperback, 0);
    let json = serde_json::to_string(&edition).unwrap();
    assert_eq!(serde_json::from_str::<Edition>(&json).unwrap(), edition);
}
