use super::*;
use crate::db::{delete_chapter, delete_scene, initialize_schema, insert_chapter, insert_scene};
use crate::db::{Chapter, Scene};
use rusqlite::Connection;

fn setup() -> (Connection, Uuid) {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    initialize_schema(&conn).unwrap();
    let book_id = Uuid::new_v4();
    crate::db::insert_test_book(&conn, book_id, "Book", None);
    (conn, book_id)
}

fn chapter_with_scene(conn: &Connection, book_id: Uuid) -> (Uuid, Uuid) {
    let chapter = Chapter::new(book_id, "One", 0);
    insert_chapter(conn, &chapter).unwrap();
    let scene = Scene::new(chapter.id, "Scene", 0);
    insert_scene(conn, &scene).unwrap();
    (chapter.id, scene.id)
}

#[test]
fn initialize_is_idempotent_and_seeds_the_builtins() {
    let (conn, _) = setup();
    initialize(&conn).unwrap();
    initialize(&conn).unwrap();
    let presets = get_presets(&conn).unwrap();
    let names: Vec<_> = presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Bitterling",
            "Grayling",
            "Lyretail",
            "Minnow",
            "Moonfish",
            "Stargazer",
            "Sunfish"
        ]
    );
    assert!(presets.iter().all(|p| p.imprint.is_none()));
    assert!(presets.iter().all(|p| p.builtin));
}

#[test]
fn builtin_presets_are_refreshed_but_keep_created_at() {
    let (conn, _) = setup();
    let id = Uuid::parse_str(STARGAZER_PRESET_ID).unwrap();
    let before = get_preset(&conn, &id).unwrap().unwrap();
    conn.execute(
        "UPDATE presets SET settings = '{\"drop_cap\": false}', name = 'Old' WHERE id = ?1",
        params![STARGAZER_PRESET_ID],
    )
    .unwrap();
    initialize(&conn).unwrap();
    let after = get_preset(&conn, &id).unwrap().unwrap();
    assert_eq!(after.name, "Stargazer");
    assert!(after.settings.drop_cap);
    assert_eq!(after.created_at, before.created_at);
}

#[test]
fn editions_on_builtins_with_an_older_name_survive_the_rename() {
    // A database from before the built-ins were renamed: same ids, older
    // names and an imprint. Editions point at the ids, so they keep working.
    let (conn, book_id) = setup();
    for id in [
        STARGAZER_PRESET_ID,
        MOONFISH_PRESET_ID,
        BITTERLING_PRESET_ID,
    ] {
        conn.execute(
            "UPDATE presets SET name = 'Old name', imprint = 'Old Imprint Books' WHERE id = ?1",
            params![id],
        )
        .unwrap();
    }
    let mut edition = Edition::new(book_id, "Paperback".into(), EditionKind::Paperback, 0);
    edition.preset_id = Some(Uuid::parse_str(MOONFISH_PRESET_ID).unwrap());
    insert_edition(&conn, &edition).unwrap();

    initialize(&conn).unwrap();

    let stored = get_edition(&conn, &edition.id).unwrap().unwrap();
    assert_eq!(stored.preset_id, edition.preset_id);
    let preset = get_preset(&conn, &stored.preset_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(preset.name, "Moonfish");
    assert_eq!(preset.imprint, None);
    let names: Vec<_> = get_presets(&conn)
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert!(!names.iter().any(|n| n == "Old name"), "{names:?}");
}

#[test]
fn edition_crud_round_trips_every_field() {
    let (conn, book_id) = setup();
    let mut edition = Edition::new(book_id, "Paperback".into(), EditionKind::Paperback, 0);
    assert_eq!(edition.trim_size.as_deref(), Some("6x9"));
    assert_eq!(edition.paper, Some(Paper::Cream));
    insert_edition(&conn, &edition).unwrap();

    let profile = PenNameProfile::new("Ada Thorne".into());
    insert_pen_name_profile(&conn, &profile).unwrap();
    edition.name = "Paperback 5x8".into();
    edition.trim_size = Some("5x8".into());
    edition.paper = Some(Paper::White);
    edition.preset_id = Some(Uuid::parse_str(MOONFISH_PRESET_ID).unwrap());
    edition.pen_name_profile_id = Some(profile.id);
    edition.title = Some("The Least Haunted House".into());
    edition.subtitle = Some("A cozy novel".into());
    edition.series_name = Some("Hollow Lane".into());
    edition.series_number = Some("1".into());
    edition.isbn = Some("978-0-000-00000-0".into());
    edition.settings.bleed = true;
    edition.settings.hyphenation = Some(false);
    edition.settings.custom_margins_in = Some(MarginsIn {
        top: 0.75,
        bottom: 0.75,
        inside: 0.875,
        outside: 0.5,
    });
    edition
        .settings
        .preset_overrides
        .insert("body_size_pt".into(), serde_json::json!(12));
    assert!(update_edition(&conn, &edition).unwrap());

    let stored = get_edition(&conn, &edition.id).unwrap().unwrap();
    assert_eq!(
        Edition {
            modified_at: edition.modified_at.clone(),
            ..stored.clone()
        },
        edition
    );
    assert_eq!(get_editions(&conn, &book_id).unwrap(), vec![stored]);

    assert!(delete_edition(&conn, &edition.id).unwrap());
    assert!(!delete_edition(&conn, &edition.id).unwrap());
    assert!(get_edition(&conn, &edition.id).unwrap().is_none());
    let ghost = Edition::new(book_id, "x".into(), EditionKind::Epub, 0);
    assert!(!update_edition(&conn, &ghost).unwrap());
}

#[test]
fn epub_edition_has_no_trim_or_paper() {
    let edition = Edition::new(Uuid::new_v4(), "Ebook".into(), EditionKind::Epub, 0);
    assert_eq!(edition.trim_size, None);
    assert_eq!(edition.paper, None);
    assert!(!edition.kind.is_print());
}

#[test]
fn editions_reorder_and_next_position() {
    let (conn, book_id) = setup();
    assert_eq!(next_edition_position(&conn, &book_id).unwrap(), 0);
    let a = Edition::new(book_id, "A".into(), EditionKind::Paperback, 0);
    let b = Edition::new(book_id, "B".into(), EditionKind::Epub, 1);
    insert_edition(&conn, &a).unwrap();
    insert_edition(&conn, &b).unwrap();
    assert_eq!(next_edition_position(&conn, &book_id).unwrap(), 2);
    reorder_editions(&conn, &book_id, &[b.id, a.id]).unwrap();
    let names: Vec<_> = get_editions(&conn, &book_id)
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["B", "A"]);
}

#[test]
fn malformed_edition_settings_fall_back_to_defaults() {
    let (conn, book_id) = setup();
    let edition = Edition::new(book_id, "A".into(), EditionKind::Ingram, 0);
    insert_edition(&conn, &edition).unwrap();
    conn.execute(
        "UPDATE editions SET settings = 'not json' WHERE id = ?1",
        params![edition.id.to_string()],
    )
    .unwrap();
    let stored = get_edition(&conn, &edition.id).unwrap().unwrap();
    assert_eq!(stored.settings, EditionSettings::default());
}

#[test]
fn unknown_edition_kind_is_an_error_not_a_guess() {
    let (conn, book_id) = setup();
    let edition = Edition::new(book_id, "A".into(), EditionKind::Epub, 0);
    insert_edition(&conn, &edition).unwrap();
    // Kinds aren't fixed in the schema (new platforms are data), so a kind
    // this build doesn't know fails to load instead of becoming another kind.
    conn.execute(
        "UPDATE editions SET kind = 'audiobook' WHERE id = ?1",
        params![edition.id.to_string()],
    )
    .unwrap();
    assert!(get_edition(&conn, &edition.id).is_err());
    assert!(get_editions(&conn, &book_id).is_err());
}

#[test]
fn deleting_the_book_removes_its_editions_and_matter() {
    let (conn, book_id) = setup();
    let edition = Edition::new(book_id, "A".into(), EditionKind::Epub, 0);
    insert_edition(&conn, &edition).unwrap();
    let item = MatterItem::new(book_id, MatterKind::Dedication, Placement::Front, 0);
    insert_matter_item(&conn, &item).unwrap();
    conn.execute(
        "DELETE FROM book WHERE id = ?1",
        params![book_id.to_string()],
    )
    .unwrap();
    assert!(get_editions(&conn, &book_id).unwrap().is_empty());
    assert!(get_matter_items(&conn, &book_id).unwrap().is_empty());
}

#[test]
fn deleting_a_preset_or_profile_unlinks_editions() {
    let (conn, book_id) = setup();
    let builtin = get_preset(&conn, &Uuid::parse_str(BITTERLING_PRESET_ID).unwrap())
        .unwrap()
        .unwrap();
    let mine = duplicate_preset(&conn, &builtin, "Mine".into()).unwrap();
    let profile = PenNameProfile::new("Mara Quill".into());
    insert_pen_name_profile(&conn, &profile).unwrap();
    let mut edition = Edition::new(book_id, "A".into(), EditionKind::Paperback, 0);
    edition.preset_id = Some(mine.id);
    edition.pen_name_profile_id = Some(profile.id);
    insert_edition(&conn, &edition).unwrap();

    assert!(delete_preset(&conn, &mine.id).unwrap());
    assert!(delete_pen_name_profile(&conn, &profile.id).unwrap());
    let stored = get_edition(&conn, &edition.id).unwrap().unwrap();
    assert_eq!(stored.preset_id, None);
    assert_eq!(stored.pen_name_profile_id, None);
}

#[test]
fn builtin_presets_cannot_be_edited_or_deleted() {
    let (conn, _) = setup();
    let id = Uuid::parse_str(MOONFISH_PRESET_ID).unwrap();
    let mut builtin = get_preset(&conn, &id).unwrap().unwrap();
    builtin.name = "Changed".into();
    assert!(!update_preset(&conn, &builtin).unwrap());
    assert!(!delete_preset(&conn, &id).unwrap());
    assert_eq!(get_preset(&conn, &id).unwrap().unwrap().name, "Moonfish");
}

#[test]
fn duplicated_presets_are_editable_copies() {
    let (conn, _) = setup();
    let source = get_preset(&conn, &Uuid::parse_str(MOONFISH_PRESET_ID).unwrap())
        .unwrap()
        .unwrap();
    let mut copy = duplicate_preset(&conn, &source, "Moonfish (large print)".into()).unwrap();
    assert!(!copy.builtin);
    assert_eq!(copy.based_on, Some(source.id));
    assert_eq!(copy.settings, source.settings);

    copy.settings.body_size_pt = 14.0;
    copy.imprint = None;
    assert!(update_preset(&conn, &copy).unwrap());
    let stored = get_preset(&conn, &copy.id).unwrap().unwrap();
    assert_eq!(stored.settings.body_size_pt, 14.0);
    assert_eq!(stored.imprint, None);
    // User presets sort after built-ins.
    assert_eq!(get_presets(&conn).unwrap().last().unwrap().id, copy.id);
}

#[test]
fn malformed_preset_settings_fall_back_to_defaults() {
    let (conn, _) = setup();
    let source = get_preset(&conn, &Uuid::parse_str(MOONFISH_PRESET_ID).unwrap())
        .unwrap()
        .unwrap();
    let copy = duplicate_preset(&conn, &source, "Broken".into()).unwrap();
    conn.execute(
        "UPDATE presets SET settings = '[]' WHERE id = ?1",
        params![copy.id.to_string()],
    )
    .unwrap();
    let stored = get_preset(&conn, &copy.id).unwrap().unwrap();
    assert_eq!(stored.settings, PresetSettings::default());
}

#[test]
fn pen_name_profile_crud() {
    let (conn, _) = setup();
    let mut profile = PenNameProfile::new("Ines Holloway".into());
    insert_pen_name_profile(&conn, &profile).unwrap();
    profile.imprint = Some("Northlight Books".into());
    profile.copyright_template = Some("Copyright © {year} {pen_name}".into());
    profile.also_by = vec![AlsoByEntry {
        title: "The Lantern Collection".into(),
        series: None,
        url: Some("https://example.com/book".into()),
    }];
    profile.bio_html = Some("<p>Bio</p>".into());
    profile.website = Some("https://example.com".into());
    profile.newsletter_url = Some("https://example.com/news".into());
    profile.logo_path = Some("/tmp/logo.png".into());
    assert!(update_pen_name_profile(&conn, &profile).unwrap());

    let stored = get_pen_name_profile(&conn, &profile.id).unwrap().unwrap();
    assert_eq!(
        PenNameProfile {
            modified_at: profile.modified_at.clone(),
            ..stored
        },
        profile
    );
    let other = PenNameProfile::new("aaa first".into());
    insert_pen_name_profile(&conn, &other).unwrap();
    let names: Vec<_> = get_pen_name_profiles(&conn)
        .unwrap()
        .into_iter()
        .map(|p| p.pen_name)
        .collect();
    assert_eq!(names, ["aaa first", "Ines Holloway"]);
    assert!(!update_pen_name_profile(&conn, &PenNameProfile::new("ghost".into())).unwrap());
}

#[test]
fn matter_items_sort_front_then_back_and_reorder_within_placement() {
    let (conn, book_id) = setup();
    let about = MatterItem::new(book_id, MatterKind::AboutAuthor, Placement::Back, 0);
    let title = MatterItem::new(book_id, MatterKind::Title, Placement::Front, 0);
    let copyright = MatterItem::new(book_id, MatterKind::Copyright, Placement::Front, 1);
    for item in [&about, &title, &copyright] {
        insert_matter_item(&conn, item).unwrap();
    }
    assert_eq!(
        next_matter_position(&conn, &book_id, Placement::Front).unwrap(),
        2
    );
    assert_eq!(
        next_matter_position(&conn, &book_id, Placement::Back).unwrap(),
        1
    );

    let kinds = |conn: &Connection| -> Vec<MatterKind> {
        get_matter_items(conn, &book_id)
            .unwrap()
            .into_iter()
            .map(|m| m.kind)
            .collect()
    };
    assert_eq!(
        kinds(&conn),
        [
            MatterKind::Title,
            MatterKind::Copyright,
            MatterKind::AboutAuthor
        ]
    );

    // The back item in the list is ignored when reordering front matter.
    reorder_matter_items(
        &conn,
        &book_id,
        Placement::Front,
        &[copyright.id, about.id, title.id],
    )
    .unwrap();
    assert_eq!(
        kinds(&conn),
        [
            MatterKind::Copyright,
            MatterKind::Title,
            MatterKind::AboutAuthor
        ]
    );
}

#[test]
fn matter_item_edition_membership() {
    let (conn, book_id) = setup();
    let print = Edition::new(book_id, "Print".into(), EditionKind::Paperback, 0);
    let ebook = Edition::new(book_id, "Ebook".into(), EditionKind::Epub, 1);
    insert_edition(&conn, &print).unwrap();
    insert_edition(&conn, &ebook).unwrap();
    let (other_book, foreign) = {
        let other = Uuid::new_v4();
        crate::db::insert_test_book(&conn, other, "Other", None);
        let e = Edition::new(other, "Other".into(), EditionKind::Epub, 0);
        insert_edition(&conn, &e).unwrap();
        (other, e.id)
    };
    assert_ne!(other_book, book_id);

    let mut item = MatterItem::new(book_id, MatterKind::Newsletter, Placement::Back, 0);
    item.title = Some("Join the newsletter".into());
    item.content_html = "<p>Sign up</p>".into();
    item.all_editions = false;
    item.edition_ids = vec![ebook.id, foreign];
    insert_matter_item(&conn, &item).unwrap();

    let stored = get_matter_item(&conn, &item.id).unwrap().unwrap();
    // Another project's edition is never linked.
    assert_eq!(stored.edition_ids, vec![ebook.id]);
    assert!(stored.in_edition(&ebook.id));
    assert!(!stored.in_edition(&print.id));

    // Switching back to all editions clears the links.
    let mut all = stored.clone();
    all.all_editions = true;
    all.kind = MatterKind::Custom;
    all.placement = Placement::Front;
    assert!(update_matter_item(&conn, &all).unwrap());
    let stored = get_matter_item(&conn, &item.id).unwrap().unwrap();
    assert!(stored.edition_ids.is_empty());
    assert!(stored.in_edition(&print.id));
    assert_eq!(stored.placement, Placement::Front);
    assert_eq!(stored.kind, MatterKind::Custom);

    // Deleting an edition drops it from items limited to it.
    let mut limited = stored;
    limited.all_editions = false;
    limited.edition_ids = vec![print.id, ebook.id];
    assert!(update_matter_item(&conn, &limited).unwrap());
    assert_eq!(
        get_matter_item(&conn, &item.id)
            .unwrap()
            .unwrap()
            .edition_ids,
        vec![print.id, ebook.id]
    );
    delete_edition(&conn, &print.id).unwrap();
    assert_eq!(
        get_matter_item(&conn, &item.id)
            .unwrap()
            .unwrap()
            .edition_ids,
        vec![ebook.id]
    );

    assert!(delete_matter_item(&conn, &item.id).unwrap());
    assert!(get_matter_item(&conn, &item.id).unwrap().is_none());
    assert!(!update_matter_item(&conn, &limited).unwrap());
    assert!(!delete_matter_item(&conn, &item.id).unwrap());
}

#[test]
fn unknown_matter_kind_reads_as_custom() {
    let (conn, book_id) = setup();
    let item = MatterItem::new(book_id, MatterKind::Epigraph, Placement::Front, 0);
    insert_matter_item(&conn, &item).unwrap();
    conn.execute(
        "UPDATE matter_items SET kind = 'map' WHERE id = ?1",
        params![item.id.to_string()],
    )
    .unwrap();
    let stored = get_matter_item(&conn, &item.id).unwrap().unwrap();
    assert_eq!(stored.kind, MatterKind::Custom);
}

#[test]
fn matter_kinds_default_to_the_right_placement() {
    assert_eq!(MatterKind::Title.default_placement(), Placement::Front);
    assert_eq!(MatterKind::AlsoBy.default_placement(), Placement::Front);
    for kind in [
        MatterKind::Acknowledgments,
        MatterKind::AboutAuthor,
        MatterKind::Newsletter,
    ] {
        assert_eq!(kind.default_placement(), Placement::Back);
    }
}

#[test]
fn text_enums_round_trip_and_reject_unknown_text() {
    for kind in EditionKind::ALL {
        assert_eq!(EditionKind::parse(kind.as_str()), Some(kind));
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, format!("\"{}\"", kind.as_str()));
    }
    for kind in [
        MatterKind::HalfTitle,
        MatterKind::Title,
        MatterKind::Copyright,
        MatterKind::Dedication,
        MatterKind::Epigraph,
        MatterKind::Contents,
        MatterKind::AlsoBy,
        MatterKind::Acknowledgments,
        MatterKind::AboutAuthor,
        MatterKind::Newsletter,
        MatterKind::Custom,
    ] {
        assert_eq!(MatterKind::parse(kind.as_str()), Some(kind));
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, format!("\"{}\"", kind.as_str()));
    }
    for paper in [Paper::White, Paper::Cream] {
        assert_eq!(Paper::parse(paper.as_str()), Some(paper));
    }
    for placement in [Placement::Front, Placement::Back] {
        assert_eq!(Placement::parse(placement.as_str()), Some(placement));
    }
    for target in [FlagTarget::Chapter, FlagTarget::Scene] {
        assert_eq!(FlagTarget::parse(target.as_str()), Some(target));
    }
    assert_eq!(EditionKind::parse("Paperback"), None);
    assert_eq!(Paper::parse("gloss"), None);
}

#[test]
fn print_flags_upsert_clear_and_cascade() {
    let (conn, book_id) = setup();
    let (chapter_id, scene_id) = chapter_with_scene(&conn, book_id);
    let chapter_flags = PrintFlags {
        target: FlagTarget::Chapter,
        target_id: chapter_id,
        overrides: PrintOverrides {
            start_on_recto: Some(true),
            ..Default::default()
        },
    };
    let scene_flags = PrintFlags {
        target: FlagTarget::Scene,
        target_id: scene_id,
        overrides: PrintOverrides {
            drop_cap: Some(false),
            ornament: Some(false),
            ..Default::default()
        },
    };
    set_print_flags(&conn, &chapter_flags).unwrap();
    set_print_flags(&conn, &scene_flags).unwrap();
    // Setting again replaces, never duplicates.
    set_print_flags(&conn, &scene_flags).unwrap();

    let map = print_flags_map(&conn, &book_id).unwrap();
    assert_eq!(map.len(), 2);
    assert_eq!(
        map[&(FlagTarget::Chapter, chapter_id)],
        chapter_flags.overrides
    );
    assert_eq!(map[&(FlagTarget::Scene, scene_id)], scene_flags.overrides);

    // All-None overrides delete the row.
    set_print_flags(
        &conn,
        &PrintFlags {
            overrides: PrintOverrides::default(),
            ..scene_flags
        },
    )
    .unwrap();
    assert_eq!(get_print_flags(&conn, &book_id).unwrap().len(), 1);

    // Flags go with their scene or chapter.
    set_print_flags(&conn, &scene_flags).unwrap();
    delete_scene(&conn, &scene_id).unwrap();
    assert_eq!(get_print_flags(&conn, &book_id).unwrap().len(), 1);
    delete_chapter(&conn, &chapter_id).unwrap();
    assert!(get_print_flags(&conn, &book_id).unwrap().is_empty());
}

#[test]
fn print_flags_for_a_missing_target_fail() {
    let (conn, _) = setup();
    let flags = PrintFlags {
        target: FlagTarget::Scene,
        target_id: Uuid::new_v4(),
        overrides: PrintOverrides {
            ornament: Some(true),
            ..Default::default()
        },
    };
    assert!(set_print_flags(&conn, &flags).is_err());
}

#[test]
fn print_overrides_fall_back_field_by_field() {
    let scene = PrintOverrides {
        drop_cap: Some(false),
        ..Default::default()
    };
    let chapter = PrintOverrides {
        start_on_recto: Some(true),
        drop_cap: Some(true),
        ornament: None,
    };
    assert_eq!(
        scene.or(chapter),
        PrintOverrides {
            start_on_recto: Some(true),
            drop_cap: Some(false),
            ornament: None,
        }
    );
    assert!(PrintOverrides::default().is_empty());
    assert!(!scene.is_empty());
}

#[test]
fn preset_overrides_apply_known_keys_with_valid_values_only() {
    let base = PresetSettings::default();
    let overrides = serde_json::json!({
        "body_size_pt": 12,
        "drop_cap": true,
        "heading_align": "left",
        "leading_pt": "loose",
        "no_such_field": 1
    });
    let merged = base.with_overrides(overrides.as_object().unwrap());
    assert_eq!(merged.body_size_pt, 12.0);
    assert!(merged.drop_cap);
    assert_eq!(merged.heading_align, HeadingAlign::Left);
    // A wrong-typed value leaves the preset value in place.
    assert_eq!(merged.leading_pt, base.leading_pt);
    assert_eq!(
        base.with_overrides(&serde_json::Map::new()),
        base,
        "no overrides is a no-op"
    );
}

#[test]
fn preset_settings_fill_missing_fields_from_defaults() {
    let partial: PresetSettings =
        serde_json::from_str(r#"{"body_font": "Spectral", "running_heads": "none"}"#).unwrap();
    assert_eq!(partial.body_font, "Spectral");
    assert_eq!(partial.running_heads, RunningHeads::None);
    assert_eq!(partial.leading_pt, PresetSettings::default().leading_pt);
    assert_eq!(partial.chapter_number_style, ChapterNumberStyle::Word);
}

#[test]
fn builtin_presets_differ_from_each_other() {
    let presets = builtin_presets();
    assert_eq!(presets.len(), 7);
    let ids: std::collections::HashSet<_> = presets.iter().map(|p| p.0).collect();
    assert_eq!(ids.len(), 7);
    // Nonfiction: footnotes, headings set left, no drop caps.
    assert_eq!(presets[6].0, GRAYLING_PRESET_ID);
    assert_eq!(presets[6].2.notes, NoteStyle::Footnotes);
    assert!(!presets[6].2.drop_cap && presets[6].2.heading_align == HeadingAlign::Left);
    // Large print, compact and poetry each set their own switch.
    assert!(presets[3].2.large_print && presets[3].2.body_size_pt >= LARGE_PRINT_MIN_PT);
    assert!(presets[4].2.compact_margins);
    assert!(presets[5].2.verse && !presets[5].2.justify && !presets[5].2.hyphenation);
    assert!(presets[0].2.drop_cap);
    assert_eq!(
        presets[1].2.chapter_number_style,
        ChapterNumberStyle::Numeral
    );
    assert_eq!(presets[2].2.heading_align, HeadingAlign::Left);
    assert_eq!(FrontMatterFolios::default(), FrontMatterFolios::Roman);
    assert_eq!(RunningHeads::default(), RunningHeads::AuthorTitle);
}

#[test]
fn ebook_store_defaults_to_generic_and_round_trips() {
    let old: EbookSettings = serde_json::from_str("{\"embed_fonts\": true}").unwrap();
    assert_eq!(old.store, Store::Generic);
    let kobo: EbookSettings = serde_json::from_str("{\"store\": \"kobo\"}").unwrap();
    assert_eq!(kobo.store, Store::Kobo);
    for store in Store::ALL {
        let json = serde_json::to_value(store).unwrap();
        assert_eq!(serde_json::from_value::<Store>(json).unwrap(), store);
    }
}
