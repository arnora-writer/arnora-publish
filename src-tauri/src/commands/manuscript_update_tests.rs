use super::*;
use crate::commands::book::create_book;
use crate::db::publish::{
    get_print_flags, set_print_flags, FlagTarget, PrintFlags, PrintOverrides,
};

const ORIGINAL: &str = "# The Lantern Ledger

## Chapter One: The Lamp Room

Mara climbed the stairs at dusk.

* * *

The ledger lay open on the chart table.

## Chapter Two: Low Tide

Low tide came early that week.

## Chapter Three: Fog

The horn began its slow complaint.
";

struct Fixture {
    _dir: tempfile::TempDir,
    source: PathBuf,
    open: OpenBook,
}

fn book_from(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("ledger.md");
    std::fs::write(&source, text).unwrap();
    let open = create_book(&source, &dir.path().join("ledger.arnorabook"), None).unwrap();
    Fixture {
        _dir: dir,
        source,
        open,
    }
}

fn titles(f: &Fixture) -> Vec<String> {
    db::get_chapters(&f.open.conn, &f.open.book_id)
        .unwrap()
        .into_iter()
        .map(|c| c.title)
        .collect()
}

fn chapter_id(f: &Fixture, title: &str) -> Uuid {
    db::get_chapters(&f.open.conn, &f.open.book_id)
        .unwrap()
        .into_iter()
        .find(|c| c.title == title)
        .unwrap_or_else(|| panic!("no chapter {title} in {:?}", titles(f)))
        .id
}

fn flag(f: &Fixture, target: FlagTarget, id: Uuid) {
    set_print_flags(
        &f.open.conn,
        &PrintFlags {
            target,
            target_id: id,
            overrides: PrintOverrides {
                drop_cap: Some(false),
                ..Default::default()
            },
        },
    )
    .unwrap();
}

fn update(f: &mut Fixture) -> ManuscriptUpdate {
    let id = f.open.book_id;
    apply_update(&mut f.open.conn, &id, None, None).unwrap()
}

#[test]
fn an_unchanged_source_changes_nothing() {
    let mut f = book_from(ORIGINAL);
    let preview = preview_update(&f.open.conn, &f.open.book_id, None, None).unwrap();
    assert!(!preview.source_changed);
    assert!(preview.is_empty(), "{preview:?}");
    assert_eq!(preview.unchanged, 3);

    let before = load_manuscript(&f.open.conn, &f.open.book_id).unwrap();
    let applied = update(&mut f);
    assert_eq!(applied, preview);
    assert_eq!(
        load_manuscript(&f.open.conn, &f.open.book_id).unwrap(),
        before
    );
}

#[test]
fn a_typo_fix_updates_the_text_and_keeps_ids_and_flags() {
    let mut f = book_from(ORIGINAL);
    let ch1 = chapter_id(&f, "The Lamp Room");
    let scenes = db::get_scenes(&f.open.conn, &ch1).unwrap();
    flag(&f, FlagTarget::Chapter, ch1);
    flag(&f, FlagTarget::Scene, scenes[1].id);

    std::fs::write(&f.source, ORIGINAL.replace("chart table", "chart-table")).unwrap();
    let preview = preview_update(&f.open.conn, &f.open.book_id, None, None).unwrap();
    assert!(preview.source_changed);
    assert_eq!((preview.changed, preview.added, preview.removed), (1, 0, 0));
    assert_eq!(preview.unchanged, 2);
    assert_eq!(preview.chapters[0].kind, ChangeKind::Changed);
    assert_eq!(preview.chapters[0].scenes_changed, 1);
    assert_eq!(preview.flags_dropped, 0);

    update(&mut f);
    let after = db::get_scenes(&f.open.conn, &ch1).unwrap();
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].id, scenes[0].id);
    assert_eq!(after[1].id, scenes[1].id);
    assert!(after[1].html.contains("chart-table"));
    assert_eq!(
        get_print_flags(&f.open.conn, &f.open.book_id)
            .unwrap()
            .len(),
        2
    );

    // The source row now matches the file, so a second update is a no-op.
    let again = preview_update(&f.open.conn, &f.open.book_id, None, None).unwrap();
    assert!(!again.source_changed);
    assert!(again.is_empty());
}

#[test]
fn a_renamed_chapter_keeps_its_place_and_settings() {
    let mut f = book_from(ORIGINAL);
    let ch2 = chapter_id(&f, "Low Tide");
    flag(&f, FlagTarget::Chapter, ch2);

    std::fs::write(
        &f.source,
        ORIGINAL.replace("Two: Low Tide", "Two: Slack Water"),
    )
    .unwrap();
    let summary = update(&mut f);
    assert_eq!(summary.renamed, 1);
    assert_eq!(summary.changed, 0, "{summary:?}");
    let change = &summary.chapters[1];
    assert_eq!(change.title, "Slack Water");
    assert_eq!(change.kind, ChangeKind::Unchanged);
    assert_eq!(change.renamed_from.as_deref(), Some("Low Tide"));
    assert_eq!(chapter_id(&f, "Slack Water"), ch2);
    assert_eq!(
        get_print_flags(&f.open.conn, &f.open.book_id)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn added_and_removed_chapters_are_reported_and_applied() {
    let mut f = book_from(ORIGINAL);
    let ch3 = chapter_id(&f, "Fog");
    flag(&f, FlagTarget::Chapter, ch3);

    let edited = ORIGINAL
        .replace(
            "## Chapter Three: Fog\n\nThe horn began its slow complaint.\n",
            "",
        )
        .replace(
            "## Chapter Two",
            "## Interlude\n\nThe keeper slept.\n\n## Chapter Two",
        )
        + "\n## Epilogue\n\nSpring came.\n";
    std::fs::write(&f.source, edited).unwrap();

    let preview = preview_update(&f.open.conn, &f.open.book_id, None, None).unwrap();
    // The gap after Chapter Two holds old "Fog" and new "Epilogue": they pair
    // up as a rename, so a chapter moved to the end keeps settings.
    assert_eq!(preview.added, 1, "{preview:?}");
    assert_eq!(preview.renamed, 1);
    assert_eq!(preview.removed, 0);
    let kinds: Vec<(&str, ChangeKind)> = preview
        .chapters
        .iter()
        .map(|c| (c.title.as_str(), c.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("The Lamp Room", ChangeKind::Unchanged),
            ("Interlude", ChangeKind::Added),
            ("Low Tide", ChangeKind::Unchanged),
            ("Epilogue", ChangeKind::Changed),
        ]
    );

    update(&mut f);
    assert_eq!(
        titles(&f),
        ["The Lamp Room", "Interlude", "Low Tide", "Epilogue"]
    );
}

#[test]
fn a_deleted_chapter_takes_its_flags_and_says_so() {
    let mut f = book_from(ORIGINAL);
    let ch2 = chapter_id(&f, "Low Tide");
    flag(&f, FlagTarget::Chapter, ch2);
    let scene = db::get_scenes(&f.open.conn, &ch2).unwrap()[0].id;
    flag(&f, FlagTarget::Scene, scene);

    std::fs::write(
        &f.source,
        ORIGINAL.replace(
            "## Chapter Two: Low Tide\n\nLow tide came early that week.\n\n",
            "",
        ),
    )
    .unwrap();
    let summary = update(&mut f);
    assert_eq!(summary.removed, 1);
    assert_eq!(summary.flags_dropped, 2);
    let removed = summary.chapters.last().unwrap();
    assert_eq!(removed.kind, ChangeKind::Removed);
    assert_eq!(removed.scenes_removed, 1);
    assert_eq!(titles(&f), ["The Lamp Room", "Fog"]);
    assert!(get_print_flags(&f.open.conn, &f.open.book_id)
        .unwrap()
        .is_empty());
}

#[test]
fn scenes_added_and_removed_inside_a_chapter() {
    let mut f = book_from(ORIGINAL);
    let ch1 = chapter_id(&f, "The Lamp Room");
    let first = db::get_scenes(&f.open.conn, &ch1).unwrap()[0].id;

    let edited = ORIGINAL.replace(
        "The ledger lay open on the chart table.",
        "The ledger lay open on the chart table.\n\n* * *\n\nShe read until the lamp guttered.",
    );
    std::fs::write(&f.source, &edited).unwrap();
    let summary = update(&mut f);
    assert_eq!(summary.chapters[0].scenes_added, 1);
    assert_eq!(summary.chapters[0].kind, ChangeKind::Changed);
    let scenes = db::get_scenes(&f.open.conn, &ch1).unwrap();
    assert_eq!(scenes.len(), 3);
    assert_eq!(scenes[0].id, first);
    assert!(scenes[2].html.contains("guttered"));

    std::fs::write(&f.source, ORIGINAL).unwrap();
    let summary = update(&mut f);
    assert_eq!(summary.chapters[0].scenes_removed, 1);
    assert_eq!(db::get_scenes(&f.open.conn, &ch1).unwrap().len(), 2);
}

#[test]
fn reordered_chapters_keep_their_ids() {
    let mut f = book_from(ORIGINAL);
    let ch3 = chapter_id(&f, "Fog");
    let swapped = "# The Lantern Ledger

## Chapter Three: Fog

The horn began its slow complaint.

## Chapter One: The Lamp Room

Mara climbed the stairs at dusk.

* * *

The ledger lay open on the chart table.

## Chapter Two: Low Tide

Low tide came early that week.
";
    std::fs::write(&f.source, swapped).unwrap();
    let summary = update(&mut f);
    assert!(summary.reordered);
    assert!(!summary.is_empty());
    assert_eq!((summary.added, summary.removed), (0, 0));
    assert_eq!(titles(&f)[0], "Fog");
    assert_eq!(chapter_id(&f, "Fog"), ch3);
}

#[test]
fn a_moved_source_can_be_pointed_at() {
    let mut f = book_from(ORIGINAL);
    let moved = f.source.with_file_name("ledger-final.md");
    std::fs::rename(&f.source, &moved).unwrap();

    let id = f.open.book_id;
    let missing = preview_update(&f.open.conn, &id, None, None).unwrap_err();
    assert!(
        missing.contains("Couldn't find the manuscript"),
        "{missing}"
    );

    let summary = apply_update(&mut f.open.conn, &id, Some(&moved), None).unwrap();
    assert!(summary.source_changed, "a new path counts as a change");
    assert!(summary.is_empty());
    let source = db::get_source(&f.open.conn, &id).unwrap().unwrap();
    assert!(source.path.ends_with("ledger-final.md"));
    // From now on the new path is used.
    assert!(preview_update(&f.open.conn, &id, None, None).is_ok());
}

#[test]
fn stored_import_options_are_reused() {
    let mut f = book_from(ORIGINAL);
    let id = f.open.book_id;
    // Turn ## headings into scenes instead of chapters for this update.
    let mut options: DocxOptions =
        serde_json::from_str(&db::get_source(&f.open.conn, &id).unwrap().unwrap().options).unwrap();
    options
        .heading_roles
        .insert(2, crate::parsers::docx::HeadingRole::Scene);
    let summary = apply_update(&mut f.open.conn, &id, None, Some(options.clone())).unwrap();
    assert!(summary.removed > 0 || summary.added > 0, "{summary:?}");
    let stored: DocxOptions =
        serde_json::from_str(&db::get_source(&f.open.conn, &id).unwrap().unwrap().options).unwrap();
    assert_eq!(stored, options);
}

#[test]
fn a_book_without_a_source_says_so() {
    let mut conn = db::open_in_memory().unwrap();
    let id = Uuid::new_v4();
    db::insert_test_book(&conn, id, "Northlight", None);
    let e = apply_update(&mut conn, &id, None, None).unwrap_err();
    assert!(e.contains("no manuscript file"), "{e}");
}

#[test]
fn a_scrivener_book_updates_from_its_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/scrivener/The Lantern Ledger.scriv");
    let scriv = dir.path().join("The Lantern Ledger.scriv");
    copy_dir(&fixture, &scriv);
    let mut open = create_book(&scriv, &dir.path().join("ledger.arnorabook"), None).unwrap();
    let id = open.book_id;
    let source = db::get_source(&open.conn, &id).unwrap().unwrap();
    assert_eq!(source.kind, crate::db::SourceKind::Scrivener);

    let rtf = scriv.join("Files/Data/A1B2C3D4-0007-4000-8000-000000000007/content.rtf");
    let text = std::fs::read_to_string(&rtf).unwrap();
    std::fs::write(&rtf, text.replace("slow complaint", "slow lament")).unwrap();

    let summary = apply_update(&mut open.conn, &id, None, None).unwrap();
    assert!(summary.source_changed);
    assert_eq!(summary.changed, 1, "{summary:?}");
    assert_eq!(summary.chapters[2].title, "Low Tide");
    assert_eq!(summary.chapters[2].scenes_changed, 1);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn align_matches_titles_then_gaps_in_order() {
    let key = |s: &&str| s.to_string();
    let any = |_: &&str, _: &&str| true;
    let old = ["a", "b", "c", "d"];
    assert_eq!(
        align(&old, &["a", "x", "c", "y"], key, any),
        [Some(0), Some(1), Some(2), Some(3)]
    );
    assert_eq!(
        align(&old, &["d", "a"], key, any),
        [Some(3), Some(0)],
        "reordered titles still match"
    );
    assert_eq!(
        align(&old, &["a", "x", "y", "z", "d"], key, any),
        [Some(0), Some(1), Some(2), None, Some(3)]
    );
    assert_eq!(align(&[] as &[&str], &["a"], key, any), [None]);
    let never = |_: &&str, _: &&str| false;
    assert_eq!(align(&old, &["a", "x"], key, never), [Some(0), None]);
}

#[test]
fn titles_match_ignoring_case_and_spacing() {
    assert_eq!(normalise("  Chapter   One "), normalise("chapter one"));
}

#[test]
fn images_follow_the_manuscript() {
    let text = format!("{ORIGINAL}\n![The lamp](lamp.png)\n");
    let mut f = book_from("# placeholder\n");
    let dir = f.source.parent().unwrap().to_path_buf();
    let lamp = crate::test_images::png(12, 8, (20, 20, 20));
    let fog = crate::test_images::png(8, 12, (90, 90, 90));
    std::fs::write(dir.join("lamp.png"), &lamp).unwrap();
    std::fs::write(dir.join("fog.png"), &fog).unwrap();
    std::fs::write(&f.source, &text).unwrap();
    update(&mut f);
    let stored = db::get_assets(&f.open.conn, &f.open.book_id).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].1, lamp);

    // Swapping the picture replaces the stored image.
    std::fs::write(&f.source, text.replace("lamp.png", "fog.png")).unwrap();
    let summary = update(&mut f);
    assert_eq!(summary.changed, 1, "{summary:?}");
    let stored = db::get_assets(&f.open.conn, &f.open.book_id).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].1, fog);

    // Taking it out removes it.
    std::fs::write(&f.source, ORIGINAL).unwrap();
    update(&mut f);
    assert!(db::get_assets(&f.open.conn, &f.open.book_id)
        .unwrap()
        .is_empty());
}

#[test]
fn a_new_book_keeps_its_images() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.png"),
        crate::test_images::png(5, 5, (1, 1, 1)),
    )
    .unwrap();
    let source = dir.path().join("book.md");
    std::fs::write(&source, "# One\n\n![](a.png)\n\nText.\n").unwrap();
    let open = create_book(&source, &dir.path().join("b.arnorabook"), None).unwrap();
    assert_eq!(db::get_assets(&open.conn, &open.book_id).unwrap().len(), 1);
}

#[test]
fn an_update_gives_a_book_without_matter_the_manuscripts_pages() {
    let mut f = book_from(ORIGINAL);
    assert!(pdb::get_matter_items(&f.open.conn, &f.open.book_id)
        .unwrap()
        .is_empty());
    let with_matter = ORIGINAL.replace(
        "## Chapter One",
        "## Dedication\n\nFor the harbour keepers.\n\n## Acknowledgements\n\nThanks to the crew.\n\n## Chapter One",
    );
    std::fs::write(&f.source, &with_matter).unwrap();
    let id = f.open.book_id;
    let preview = preview_update(&f.open.conn, &id, None, None).unwrap();
    assert_eq!(
        preview.matter_added,
        vec![
            AddedMatter {
                kind: MatterKind::Dedication,
                title: None
            },
            AddedMatter {
                kind: MatterKind::Acknowledgments,
                title: None
            },
        ]
    );
    assert!(!preview.is_empty());
    let summary = update(&mut f);
    assert_eq!(summary.matter_added.len(), 2);
    // The matter sections didn't become chapters.
    assert_eq!(
        titles(&f),
        ["The Lamp Room", "Low Tide", "Fog"].map(String::from)
    );
    let items = pdb::get_matter_items(&f.open.conn, &id).unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|m| m.book_id == id));
    assert_eq!(items[0].content_html, "<p>For the harbour keepers.</p>");

    // Once the book has pages, an update leaves them to the writer.
    pdb::delete_matter_item(&f.open.conn, &items[1].id).unwrap();
    let again = preview_update(&f.open.conn, &id, None, None).unwrap();
    assert!(again.matter_added.is_empty());
    assert!(again.is_empty());
}

#[test]
fn an_epub_update_keeps_the_sections_the_writer_chose() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("ledger.epub");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/epub/lantern-ledger.epub"),
        &source,
    )
    .unwrap();
    let mut options = DocxOptions::default();
    options.section_roles.insert(
        "Also by Mara Quill".into(),
        crate::parsers::matter::SectionRole::Chapter,
    );
    let mut open = create_book(
        &source,
        &dir.path().join("ledger.arnorabook"),
        Some(&options),
    )
    .unwrap();
    let id = open.book_id;
    let chapters = db::get_chapters(&open.conn, &id).unwrap();
    assert!(chapters.iter().any(|c| c.title == "Also by Mara Quill"));
    let update = apply_update(&mut open.conn, &id, None, None).unwrap();
    assert_eq!((update.added, update.removed, update.changed), (0, 0, 0));
    assert!(update.matter_added.is_empty());
}

#[test]
fn an_update_adds_a_new_title_page_picture_once() {
    use crate::db::publish::{get_matter_items, MatterKind};
    let text = "# Dedication\n\nFor the keepers.\n\n# Chapter One\n\nThe lamp was lit.\n\n# Chapter Two\n\nFog.\n";
    let mut f = book_from(text);
    let kinds = |f: &Fixture| -> Vec<(MatterKind, bool)> {
        get_matter_items(&f.open.conn, &f.open.book_id)
            .unwrap()
            .into_iter()
            .map(|m| (m.kind, m.content_html.contains("<figure>")))
            .collect()
    };
    assert_eq!(kinds(&f), [(MatterKind::Dedication, false)]);

    // The writer adds a title page picture at the start of the manuscript.
    let dir = f.source.parent().unwrap().to_path_buf();
    std::fs::write(
        dir.join("title.png"),
        crate::test_images::png(20, 30, (0, 0, 0)),
    )
    .unwrap();
    std::fs::write(&f.source, format!("![Title](title.png)\n\n{text}")).unwrap();
    let summary = update(&mut f);
    assert_eq!(summary.matter_added.len(), 1);
    assert_eq!(summary.matter_added[0].kind, MatterKind::Title);
    assert_eq!(
        kinds(&f),
        [(MatterKind::Title, true), (MatterKind::Dedication, false)]
    );
    // Its picture is now known, so a later update doesn't add it again,
    // even after the writer deletes the page.
    let title = get_matter_items(&f.open.conn, &f.open.book_id).unwrap()[0].clone();
    crate::db::publish::delete_matter_item(&f.open.conn, &title.id).unwrap();
    let summary = update(&mut f);
    assert!(summary.matter_added.is_empty());
    assert_eq!(kinds(&f), [(MatterKind::Dedication, false)]);
}

#[test]
fn a_title_page_picture_fills_an_empty_title_page() {
    use crate::db::publish::{
        get_matter_items, insert_matter_item_in, MatterItem, MatterKind, Placement,
    };
    let mut f = book_from(ORIGINAL);
    let title = MatterItem::new(f.open.book_id, MatterKind::Title, Placement::Front, 0);
    insert_matter_item_in(&f.open.conn, &title).unwrap();
    let dir = f.source.parent().unwrap().to_path_buf();
    std::fs::write(
        dir.join("title.png"),
        crate::test_images::png(20, 30, (0, 0, 0)),
    )
    .unwrap();
    std::fs::write(&f.source, format!("![Title](title.png)\n\n{ORIGINAL}")).unwrap();
    update(&mut f);
    let items = get_matter_items(&f.open.conn, &f.open.book_id).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, title.id);
    assert!(items[0].content_html.starts_with("<figure>"));
}
