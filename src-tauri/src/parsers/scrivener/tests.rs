use super::*;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/scrivener/The Lantern Ledger.scriv")
}

/// A one-off bundle with this binder XML (inside `<Binder>`) and these
/// documents, as (uuid, rtf).
fn bundle(binder: &str, docs: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let scriv = dir.path().join("Test Book.scriv");
    std::fs::create_dir_all(scriv.join("Files/Data")).unwrap();
    std::fs::write(
        scriv.join("Test Book.scrivx"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<ScrivenerProject Version="2.0"><Binder>{binder}</Binder></ScrivenerProject>"#
        ),
    )
    .unwrap();
    for (id, rtf) in docs {
        std::fs::create_dir_all(scriv.join("Files/Data").join(id)).unwrap();
        std::fs::write(scriv.join("Files/Data").join(id).join("content.rtf"), rtf).unwrap();
    }
    (dir, scriv)
}

#[test]
fn fixture_maps_parts_chapters_and_scenes() {
    let parsed = parse_scrivener(&fixture()).unwrap();
    assert_eq!(parsed.book.title, "The Lantern Ledger");
    assert_eq!(parsed.source_kind, SourceKind::Scrivener);

    let outline: Vec<(&str, bool)> = parsed
        .chapters
        .iter()
        .map(|c| (c.title.as_str(), c.is_part))
        .collect();
    assert_eq!(
        outline,
        [
            ("Part One: The Harbour", true),
            ("The Lamp Room", false),
            ("Low Tide", false),
            ("Epilogue", false),
        ]
    );
    let positions: Vec<i32> = parsed.chapters.iter().map(|c| c.position).collect();
    assert_eq!(positions, [0, 1, 2, 3]);

    let scenes_of = |i: usize| -> Vec<&Scene> {
        let mut s: Vec<&Scene> = parsed
            .scenes
            .iter()
            .filter(|s| s.chapter_id == parsed.chapters[i].id)
            .collect();
        s.sort_by_key(|s| s.position);
        s
    };
    assert!(scenes_of(0).is_empty(), "a part holds no scenes");

    // Sub-documents follow their parent document, in binder order.
    let ch1: Vec<&str> = scenes_of(1).iter().map(|s| s.title.as_str()).collect();
    assert_eq!(ch1, ["Arrival", "The Ledger", "Margin note"]);
    assert!(scenes_of(1)[1]
        .html
        .contains("<em>Fog at four bells. Lamp lit. No ships.</em>"));
    assert!(scenes_of(1)[1].html.contains("didn\u{2019}t"));

    // The folder's own text opens the chapter; the unticked note is left out.
    let ch2 = scenes_of(2);
    assert_eq!(ch2.len(), 2);
    assert!(ch2[0].html.contains("Low tide came early"));
    assert_eq!(ch2[1].title, "Fog");
    assert!(ch2[1].html.contains("\u{2014}"));
    assert_eq!(ch2[1].position, 1);

    assert_eq!(scenes_of(3).len(), 1);
    let all_html: String = parsed.scenes.iter().map(|s| s.html.as_str()).collect();
    assert!(!all_html.contains("tide tables"), "excluded from compile");
    assert!(!all_html.contains("cut from the draft"), "excluded folder");
    assert!(!all_html.contains("Research"), "only the Draft is read");
}

#[test]
fn fixture_preview_lists_what_was_left_out() {
    let preview = parse_scrivener(&fixture()).unwrap().preview;
    assert_eq!(preview.book_title, "The Lantern Ledger");
    assert_eq!(preview.part_count, 1);
    assert_eq!(preview.chapter_count, 3);
    assert_eq!(preview.scene_count, 6);
    assert_eq!(preview.chapters.len(), 4);
    assert_eq!(preview.chapters[1].scene_count, 3);
    assert!(preview.word_count > 50);
    assert_eq!(
        preview.chapters.iter().map(|c| c.word_count).sum::<u32>(),
        preview.word_count
    );
    assert_eq!(preview.skipped_documents, ["Notes to self", "Cut scenes"]);
    assert!(preview.levels.is_empty());
}

#[test]
fn the_scrivx_path_reads_its_bundle() {
    let scrivx = fixture().join("The Lantern Ledger.scrivx");
    assert!(is_scrivener(&scrivx));
    assert_eq!(bundle_dir(&scrivx), fixture());
    let parsed = parse_scrivener(&scrivx).unwrap();
    assert_eq!(parsed.book.title, "The Lantern Ledger");
    assert_eq!(parsed.chapters.len(), 4);
}

#[test]
fn scrivener_paths_are_recognised_by_extension() {
    assert!(is_scrivener(Path::new("/books/Book.scriv")));
    assert!(is_scrivener(Path::new("C:/books/Book.SCRIVX")));
    assert!(!is_scrivener(Path::new("/books/Book.docx")));
    assert!(!is_scrivener(Path::new("/books/scriv")));
    assert_eq!(
        bundle_dir(Path::new("/books/Book.scriv")),
        PathBuf::from("/books/Book.scriv")
    );
}

#[test]
fn projects_without_compile_tags_include_everything() {
    let (_dir, scriv) = bundle(
        r#"<BinderItem UUID="D" Type="DraftFolder"><Title>Draft</Title><Children>
             <BinderItem UUID="C1" Type="Folder"><Title>One</Title><Children>
               <BinderItem UUID="S1" Type="Text"><Title>A</Title></BinderItem>
             </Children></BinderItem>
             <BinderItem UUID="S2" Type="Text"><Title>Two</Title></BinderItem>
           </Children></BinderItem>"#,
        &[
            ("S1", r"{\rtf1\ansi First.}"),
            ("S2", r"{\rtf1\ansi Second.}"),
        ],
    );
    let parsed = parse_scrivener(&scriv).unwrap();
    assert_eq!(parsed.chapters.len(), 2);
    assert_eq!(parsed.scenes.len(), 2);
    assert!(parsed.preview.skipped_documents.is_empty());
}

#[test]
fn an_explicit_no_is_left_out_even_without_other_tags() {
    let (_dir, scriv) = bundle(
        r#"<BinderItem UUID="D" Type="DraftFolder"><Title>Draft</Title><Children>
             <BinderItem UUID="S1" Type="Text"><Title>Kept</Title></BinderItem>
             <BinderItem UUID="S2" Type="Text"><Title>Dropped</Title>
               <MetaData><IncludeInCompile>No</IncludeInCompile></MetaData></BinderItem>
           </Children></BinderItem>"#,
        &[],
    );
    // One item is tagged, so untagged items count as unticked too.
    let parsed = parse_scrivener(&scriv).unwrap();
    assert!(parsed.chapters.is_empty());
    assert_eq!(parsed.preview.skipped_documents, ["Kept", "Dropped"]);
}

#[test]
fn documents_without_text_import_as_empty_scenes() {
    let (_dir, scriv) = bundle(
        r#"<BinderItem UUID="D" Type="DraftFolder"><Title>Draft</Title><Children>
             <BinderItem UUID="S1" Type="Text"><Title>Blank</Title></BinderItem>
             <BinderItem UUID="IMG" Type="Image"><Title>Map</Title></BinderItem>
           </Children></BinderItem>"#,
        &[],
    );
    let parsed = parse_scrivener(&scriv).unwrap();
    assert_eq!(parsed.chapters.len(), 1, "images in the Draft are skipped");
    assert_eq!(parsed.scenes.len(), 1);
    assert_eq!(parsed.scenes[0].html, "");
}

#[test]
fn raw_8bit_rtf_keeps_its_prose() {
    let (_dir, scriv) = bundle(
        r#"<BinderItem UUID="D" Type="DraftFolder"><Title>Draft</Title><Children>
             <BinderItem UUID="TXT1" Type="Text"><Title>Scene</Title></BinderItem>
           </Children></BinderItem>"#,
        &[],
    );
    let mut rtf = br"{\rtf1\ansi\ansicpg1252 It".to_vec();
    rtf.push(0x92);
    rtf.extend_from_slice(b"s caf");
    rtf.push(0xE9);
    rtf.extend_from_slice(b".}");
    std::fs::create_dir_all(scriv.join("Files/Data/TXT1")).unwrap();
    std::fs::write(scriv.join("Files/Data/TXT1/content.rtf"), rtf).unwrap();
    let parsed = parse_scrivener(&scriv).unwrap();
    assert_eq!(parsed.scenes[0].html, "<p>It\u{2019}s caf\u{e9}.</p>");
}

#[test]
fn folders_that_are_not_projects_say_so() {
    let dir = tempfile::tempdir().unwrap();
    let err = parse_scrivener(dir.path()).unwrap_err();
    assert!(matches!(err, ScrivenerError::NoScrivx), "{err}");
    assert!(err.to_string().contains("isn't a Scrivener project"));
}

#[test]
fn a_project_without_a_draft_folder_is_refused() {
    let (_dir, scriv) = bundle(
        r#"<BinderItem UUID="R" Type="ResearchFolder"><Title>Research</Title></BinderItem>"#,
        &[],
    );
    assert!(matches!(
        parse_scrivener(&scriv),
        Err(ScrivenerError::NoDraft)
    ));
}

#[test]
fn scrivener_2_projects_ask_for_an_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let scriv = dir.path().join("Old.scriv");
    std::fs::create_dir_all(scriv.join("Files/Docs")).unwrap();
    std::fs::write(
        scriv.join("Old.scrivx"),
        r#"<ScrivenerProject Version="1.0"><Binder>
             <BinderItem ID="0" Type="DraftFolder"><Title>Draft</Title></BinderItem>
           </Binder></ScrivenerProject>"#,
    )
    .unwrap();
    let err = parse_scrivener(&scriv).unwrap_err();
    assert!(matches!(err, ScrivenerError::Scrivener2));
    assert!(err.to_string().contains("Scrivener 3"));
}

#[test]
fn bundle_hash_follows_text_not_scrivener_settings() {
    let (_dir, scriv) = bundle(
        r#"<BinderItem UUID="D" Type="DraftFolder"><Title>Draft</Title><Children>
             <BinderItem UUID="S1" Type="Text"><Title>A</Title></BinderItem>
           </Children></BinderItem>"#,
        &[("S1", r"{\rtf1\ansi First.}")],
    );
    let before = bundle_hash(&scriv).unwrap();
    assert_eq!(before.len(), 64);
    assert_eq!(
        bundle_hash(&scriv.join("Test Book.scrivx")).unwrap(),
        before
    );

    std::fs::create_dir_all(scriv.join("Settings")).unwrap();
    std::fs::write(scriv.join("Settings/ui.plist"), "window").unwrap();
    std::fs::write(scriv.join("Files/search.indexes"), "index").unwrap();
    assert_eq!(bundle_hash(&scriv).unwrap(), before);

    std::fs::write(
        scriv.join("Files/Data/S1/content.rtf"),
        r"{\rtf1\ansi First, fixed.}",
    )
    .unwrap();
    assert_ne!(bundle_hash(&scriv).unwrap(), before);
}

#[test]
fn content_identifiers_cannot_escape_the_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    std::fs::create_dir_all(data.join("SC-1")).unwrap();
    std::fs::write(data.join("SC-1/content.rtf"), "{\\rtf1 Safe prose}").unwrap();
    std::fs::write(dir.path().join("content.rtf"), "{\\rtf1 Outside prose}").unwrap();
    for id in [
        "..",
        "../",
        "../Data/SC-1",
        "/tmp",
        "C:\\outside",
        "..\\outside",
    ] {
        assert!(
            read_rtf_content(&data, id, &mut Pictures::default()).is_err(),
            "{id}"
        );
    }
    assert!(read_rtf_content(&data, "SC-1", &mut Pictures::default())
        .unwrap()
        .unwrap()
        .contains("Safe prose"));
    assert!(read_rtf_content(&data, "MISSING", &mut Pictures::default())
        .unwrap()
        .is_none());
    // An absent UUID must not resolve to Data/content.rtf.
    std::fs::write(data.join("content.rtf"), "{\\rtf1 Not this document}").unwrap();
    assert!(read_rtf_content(&data, "", &mut Pictures::default())
        .unwrap()
        .is_none());
}

#[test]
fn unreadable_documents_import_empty() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    // A content.rtf that cannot be read (here, a directory) imports empty.
    std::fs::create_dir_all(data.join("LEGACY/content.rtf")).unwrap();
    assert!(read_rtf_content(&data, "LEGACY", &mut Pictures::default())
        .unwrap()
        .is_none());
}

#[test]
#[cfg(unix)]
fn content_symlinks_cannot_escape_the_data_directory() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    std::fs::create_dir_all(data.join("SC-1")).unwrap();
    let outside = dir.path().join("outside.rtf");
    std::fs::write(&outside, "{\\rtf1 Outside prose}").unwrap();
    std::os::unix::fs::symlink(&outside, data.join("SC-1/content.rtf")).unwrap();
    assert!(read_rtf_content(&data, "SC-1", &mut Pictures::default()).is_err());
}

#[test]
fn pictures_are_stored_once_and_files_stay_in_their_folder() {
    let dir = tempfile::tempdir().unwrap();
    let png = crate::test_images::png(6, 3, (5, 5, 5));
    std::fs::write(dir.path().join("pic.png"), &png).unwrap();
    std::fs::write(dir.path().join("pic.tiff"), b"II*\0").unwrap();
    let mut pictures = Pictures::default();
    let html = pictures
        .resolve(
            dir.path(),
            rtf::RtfPicture::File {
                name: "pic.png".into(),
                width_in: Some(2.0),
            },
        )
        .unwrap();
    let id = pictures.images[0].id;
    assert_eq!(
        html,
        format!("<figure><img src=\"asset:{id}\" alt=\"\" data-width-in=\"2.00\"/></figure>")
    );
    // The same bytes as data are the same image.
    let again = pictures
        .resolve(
            dir.path(),
            rtf::RtfPicture::Data {
                bytes: png,
                width_in: None,
            },
        )
        .unwrap();
    assert!(again.contains(&id.to_string()) && !again.contains("data-width-in"));
    assert_eq!(pictures.images.len(), 1);
    for name in ["pic.tiff", "missing.png", "../pic.png", "sub/pic.png", ".."] {
        let picture = rtf::RtfPicture::File {
            name: name.into(),
            width_in: None,
        };
        assert!(pictures.resolve(dir.path(), picture).is_none(), "{name}");
    }
    assert_eq!(pictures.dropped, 5);
}

#[test]
fn a_document_with_a_picture_file_imports_it() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    std::fs::create_dir_all(data.join("SC-1")).unwrap();
    std::fs::write(
        data.join("SC-1/content.rtf"),
        "{\\rtf1 Text.\\par {{\\NeXTGraphic map.png \\width2880 \\height1440}\u{AC}}}",
    )
    .unwrap();
    std::fs::write(
        data.join("SC-1/map.png"),
        crate::test_images::png(4, 2, (0, 0, 0)),
    )
    .unwrap();
    let mut pictures = Pictures::default();
    let html = read_rtf_content(&data, "SC-1", &mut pictures)
        .unwrap()
        .unwrap();
    assert!(
        html.starts_with("<p>Text.</p><figure><img src=\"asset:"),
        "{html}"
    );
    assert_eq!(pictures.images.len(), 1);
}
