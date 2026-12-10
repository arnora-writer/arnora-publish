use super::*;
use crate::commands::book::create_book;
use crate::commands::publish::create_edition_in;
use std::path::PathBuf;

#[test]
fn file_stems_match_the_single_export_names() {
    let mut e = Edition::new(
        uuid::Uuid::new_v4(),
        "Paperback".into(),
        EditionKind::Paperback,
        0,
    );
    assert_eq!(
        file_stem("The Lantern Ledger", &e),
        "The Lantern Ledger - Paperback"
    );
    e.title = Some("  Ledger: A Tale? ".into());
    e.name = "Large / print".into();
    assert_eq!(file_stem("x", &e), "Ledger A Tale - Large  print");
    e.title = Some("   ".into());
    e.name = "***".into();
    assert_eq!(file_stem("<>", &e), "Book");
}

/// A Markdown manuscript long enough to pass KDP's 24-page minimum.
fn long_manuscript(dir: &Path) -> PathBuf {
    let para = "The lantern swung on its hook while the ledger lay open on the desk. ".repeat(12);
    let mut md = String::from("# The Lantern Keeper\n\n");
    for n in 1..=16 {
        md.push_str(&format!("## Chapter {n}\n\n"));
        for _ in 0..4 {
            md.push_str(&para);
            md.push_str("\n\n");
        }
    }
    let path = dir.join("keeper.md");
    std::fs::write(&path, md).unwrap();
    path
}

#[test]
fn exports_every_edition_and_reports_the_ones_preflight_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let source = long_manuscript(dir.path());
    let open = create_book(&source, &dir.path().join("b.arnorabook"), None).unwrap();
    let id = open.book_id;
    // KDP exports; IngramSpark is blocked (it needs the writer's own ISBN).
    create_edition_in(&open.conn, &id, "KDP", EditionKind::Paperback).unwrap();
    create_edition_in(&open.conn, &id, "Ingram", EditionKind::Ingram).unwrap();
    create_edition_in(&open.conn, &id, "Ebook", EditionKind::Epub).unwrap();
    // A second edition with the same name gets its own files.
    create_edition_in(&open.conn, &id, "Ebook", EditionKind::Epub).unwrap();

    let jobs = gather(&open.conn, &id, 2026).unwrap();
    assert_eq!(jobs.len(), 4);
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let report = run(
        jobs,
        "The Lantern Keeper",
        &out,
        print_pdf::now_datetime(),
        "2026-12-10T12:00:00Z",
        None,
    )
    .unwrap();

    let by_name = |n: &str| report.editions.iter().find(|e| e.name == n).unwrap();
    let ingram = by_name("Ingram");
    assert!(ingram.files.is_empty());
    assert!(
        ingram.error.as_deref().unwrap().contains("ISBN"),
        "{ingram:?}"
    );

    let kdp = by_name("KDP");
    assert_eq!(kdp.error, None, "{kdp:?}");
    assert_eq!(kdp.files.len(), 3);
    assert!(kdp.files[0].ends_with("The Lantern Keeper - KDP.pdf"));
    assert!(kdp.files[1].ends_with("The Lantern Keeper - KDP - Cover spec.pdf"));
    assert!(kdp.files[2].ends_with(".md"));

    let ebooks: Vec<_> = report
        .editions
        .iter()
        .filter(|e| e.kind == EditionKind::Epub)
        .collect();
    assert!(ebooks[0].files[0].ends_with("The Lantern Keeper - Ebook.epub"));
    assert!(ebooks[1].files[0].ends_with("The Lantern Keeper - Ebook (2).epub"));
    assert_eq!(ebooks[0].epubcheck_passed, None);
    assert!(report.epubcheck_hint.is_some());

    for f in report.editions.iter().flat_map(|e| &e.files) {
        assert!(Path::new(f).is_file(), "{f}");
    }
    assert!(!out.join("The Lantern Keeper - Ingram.pdf").exists());
}

#[test]
fn a_bad_edition_or_folder_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let edition = Edition::new(uuid::Uuid::new_v4(), "Ebook".into(), EditionKind::Epub, 0);
    let jobs = vec![Job {
        edition: edition.clone(),
        inputs: Err("Edition not found".into()),
    }];
    let report = run(jobs, "T", dir.path(), print_pdf::now_datetime(), "x", None).unwrap();
    assert_eq!(
        report.editions[0].error.as_deref(),
        Some("Edition not found")
    );
    assert!(report.epubcheck_hint.is_none());

    let missing = dir.path().join("missing");
    let e = run(vec![], "T", &missing, print_pdf::now_datetime(), "x", None).unwrap_err();
    assert!(e.contains("isn't a folder"));
}
