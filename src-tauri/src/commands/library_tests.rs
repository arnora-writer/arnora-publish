use super::*;
use crate::commands::state::OpenBook;
use crate::db::publish as pdb;

fn state_with_library() -> AppState {
    let state = AppState::default();
    state.set_library(crate::library::open_in_memory()).unwrap();
    state
}

fn open_book(state: &AppState) {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    crate::db::initialize_schema(&conn).unwrap();
    let id = uuid::Uuid::new_v4();
    crate::db::insert_test_book(&conn, id, "The Lantern Ledger", None);
    state
        .set_book(OpenBook {
            path: PathBuf::from("/tmp/ledger.arnorabook"),
            book_id: id,
            conn,
        })
        .unwrap();
}

#[test]
fn settings_save_and_keep_the_import_date() {
    let state = state_with_library();
    assert_eq!(current_settings(&state), AppSettings::default());
    let saved = save_settings(
        &state,
        AppSettings {
            theme: settings::Theme::Dark,
            default_folder: Some(" /books ".into()),
            arnora_writer_imported_at: Some("forged".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(saved.default_folder.as_deref(), Some("/books"));
    assert_eq!(saved.arnora_writer_imported_at, None);
    assert_eq!(current_settings(&state), saved);
}

#[test]
fn without_a_library_settings_default_and_saving_explains() {
    let state = AppState::default();
    assert_eq!(current_settings(&state), AppSettings::default());
    assert_eq!(
        save_settings(&state, AppSettings::default()).unwrap_err(),
        NO_LIBRARY
    );
    // Mirroring and syncing quietly do nothing.
    let preset = Preset {
        id: uuid::Uuid::new_v4(),
        name: "Lantern".into(),
        imprint: None,
        builtin: false,
        based_on: None,
        settings: Default::default(),
        created_at: "2026-01-01T00:00:00Z".into(),
        modified_at: "2026-01-01T00:00:00Z".into(),
    };
    mirror_preset(&state, &preset);
    assert_eq!(sync_open_book(&state), None);
    open_book(&state);
    assert_eq!(sync_open_book(&state), Some(SyncReport::default()));
    let status = status_for(&state, Some(PathBuf::from("/nowhere/kindling.db"))).unwrap();
    assert_eq!(status.available, None);
    assert_eq!(status.problem, None);
}

#[test]
fn the_settings_epubcheck_path_is_used_unless_the_environment_sets_one() {
    let from_env = epubcheck::SearchPaths {
        override_path: Some(PathBuf::from("/env/epubcheck")),
        ..Default::default()
    };
    let setting = Some("/settings/epubcheck.jar".to_string());
    assert_eq!(
        with_settings_path(from_env, setting.clone()).override_path,
        Some(PathBuf::from("/env/epubcheck"))
    );
    assert_eq!(
        with_settings_path(epubcheck::SearchPaths::default(), setting).override_path,
        Some(PathBuf::from("/settings/epubcheck.jar"))
    );
}

#[test]
fn changes_in_the_open_book_reach_the_library() {
    let state = state_with_library();
    open_book(&state);
    let profile = state
        .with_book(|b| crate::commands::publish::create_pen_name_profile_in(&b.conn, "Mara Quill"))
        .unwrap();
    mirror_profile(&state, &profile);
    let in_lib = |id| {
        state
            .with_library(|lib| Ok(pdb::get_pen_name_profile(lib, id).unwrap().is_some()))
            .unwrap()
            .unwrap()
    };
    assert!(in_lib(&profile.id));
    mirror_delete(&state, ItemKind::PenName, &profile.id);
    assert!(!in_lib(&profile.id));

    // Built-ins are never mirrored.
    let builtin = state
        .with_book(|b| Ok(pdb::get_presets(&b.conn).unwrap()[0].clone()))
        .unwrap();
    mirror_preset(&state, &builtin);
    let count = state
        .with_library(|lib| Ok(pdb::get_presets(lib).unwrap().len()))
        .unwrap()
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn importing_from_arnora_writer_fills_the_library_and_the_open_book() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kindling.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        crate::db::initialize_schema(&conn).unwrap();
        pdb::insert_pen_name_profile(&conn, &PenNameProfile::new("Mara Quill".into())).unwrap();
    }
    let state = state_with_library();
    open_book(&state);

    let status = status_for(&state, Some(path.clone())).unwrap();
    assert_eq!(status.available.as_ref().unwrap().pen_names, 1);
    assert_eq!(status.imported_at, None);
    assert_eq!(status.path.as_deref(), Some(path.to_str().unwrap()));

    let done = import_from(&state, &path).unwrap();
    assert_eq!(done.report.pen_names, 1);
    assert_eq!(done.book.unwrap().to_book, 1);
    let names = state
        .with_book(|b| Ok(pdb::get_pen_name_profiles(&b.conn).unwrap()))
        .unwrap();
    assert_eq!(names[0].pen_name, "Mara Quill");
    assert_eq!(
        current_settings(&state).arnora_writer_imported_at,
        Some(done.imported_at.clone())
    );
    let status = status_for(&state, Some(path.clone())).unwrap();
    assert_eq!(status.available.unwrap().skipped, 1);
    assert_eq!(status.imported_at, Some(done.imported_at));

    assert_eq!(
        status_for(&state, None).unwrap(),
        ArnoraWriterStatus {
            path: None,
            available: None,
            problem: None,
            imported_at: current_settings(&state).arnora_writer_imported_at,
        }
    );
    // With no library, an import explains why it can't run.
    assert_eq!(
        import_from(&AppState::default(), &path).unwrap_err(),
        NO_LIBRARY
    );
}

#[test]
fn an_unreadable_writer_file_is_reported_in_the_status() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kindling.db");
    std::fs::write(&path, "this is not a database at all, not even close").unwrap();
    let state = state_with_library();
    let status = status_for(&state, Some(path.clone())).unwrap();
    assert_eq!(status.available, None);
    assert!(status.problem.is_some());
    let status = status_for(&AppState::default(), Some(path)).unwrap();
    assert_eq!(status.problem.as_deref(), Some(NO_LIBRARY));
}
