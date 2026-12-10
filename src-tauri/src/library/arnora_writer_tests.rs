use super::*;
use crate::db::publish::{PenNameProfile, STARGAZER_PRESET_ID};
use uuid::Uuid;

/// An Arnora Writer data file: the same publish tables, plus a table of its
/// own so it isn't just a book file.
fn writer_db(dir: &Path) -> (PathBuf, uuid::Uuid, uuid::Uuid) {
    let path = dir.join(IDENTIFIER).join(DB_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let conn = Connection::open(&path).unwrap();
    crate::db::initialize_schema(&conn).unwrap();
    conn.execute_batch("CREATE TABLE projects (id TEXT PRIMARY KEY)")
        .unwrap();
    let base = pdb::get_preset(&conn, &Uuid::parse_str(STARGAZER_PRESET_ID).unwrap())
        .unwrap()
        .unwrap();
    let preset = pdb::duplicate_preset(&conn, &base, "Lantern trade".into()).unwrap();
    let pen = PenNameProfile::new("Mara Quill".into());
    pdb::insert_pen_name_profile(&conn, &pen).unwrap();
    (path, preset.id, pen.id)
}

#[test]
fn the_default_path_sits_beside_our_data_folder() {
    let ours = Path::new("/data/com.arnorapublish.desktop");
    assert_eq!(
        default_path(ours).unwrap(),
        Path::new("/data/com.arnorawriter.app/kindling.db")
    );
    assert_eq!(default_path(Path::new("")), None);
}

#[test]
fn imports_custom_presets_and_pen_names_once() {
    let dir = tempfile::tempdir().unwrap();
    let (path, preset_id, pen_id) = writer_db(dir.path());
    let lib = crate::library::open_in_memory();

    let expected = ImportReport {
        presets: 1,
        pen_names: 1,
        skipped: 0,
    };
    assert_eq!(preview(&lib, &path).unwrap(), expected);
    assert!(pdb::get_preset(&lib, &preset_id).unwrap().is_none());

    assert_eq!(import(&lib, &path).unwrap(), expected);
    let preset = pdb::get_preset(&lib, &preset_id).unwrap().unwrap();
    assert_eq!(preset.name, "Lantern trade");
    assert!(!preset.builtin);
    assert!(pdb::get_pen_name_profile(&lib, &pen_id).unwrap().is_some());
    // Built-ins stay out of the library.
    assert_eq!(shared::custom_presets(&lib).unwrap().len(), 1);
    assert_eq!(pdb::get_presets(&lib).unwrap().len(), 1);

    // A second import skips what's there.
    assert_eq!(
        import(&lib, &path).unwrap(),
        ImportReport {
            presets: 0,
            pen_names: 0,
            skipped: 2,
        }
    );
}

#[test]
fn an_import_brings_back_a_deleted_item() {
    let dir = tempfile::tempdir().unwrap();
    let (path, preset_id, _) = writer_db(dir.path());
    let lib = crate::library::open_in_memory();
    import(&lib, &path).unwrap();
    shared::forget_item(&lib, shared::ItemKind::Preset, &preset_id).unwrap();
    assert_eq!(import(&lib, &path).unwrap().presets, 1);
    assert!(!shared::is_deleted(&lib, &preset_id).unwrap());
}

#[test]
fn a_missing_or_foreign_file_is_explained() {
    let dir = tempfile::tempdir().unwrap();
    let lib = crate::library::open_in_memory();
    let missing = import(&lib, &dir.path().join("nope.db")).unwrap_err();
    assert!(missing.contains("wasn't found"), "{missing}");

    let other = dir.path().join("other.db");
    Connection::open(&other)
        .unwrap()
        .execute_batch("CREATE TABLE notes (id TEXT)")
        .unwrap();
    let foreign = import(&lib, &other).unwrap_err();
    assert!(foreign.contains("no presets or pen names"), "{foreign}");

    let junk = dir.path().join("junk.db");
    std::fs::write(&junk, "this is not a database at all, not even close").unwrap();
    assert!(import(&lib, &junk).is_err());
}
