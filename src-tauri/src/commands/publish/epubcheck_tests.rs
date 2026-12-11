use super::*;
use crate::commands::publish::{validate_into, EpubReport};

const SAMPLE_REPORT: &str = r#"{
  "messages": [
    {"ID": "RSC-005", "severity": "ERROR", "message": "Error while parsing file: element \"p\" not allowed here",
     "locations": [{"path": "OEBPS/chapter-001.xhtml", "line": 12, "column": 5}]},
    {"ID": "OPF-085", "severity": "WARNING", "message": "dc:identifier is not a valid UUID",
     "locations": [{"path": "OEBPS/content.opf", "line": -1, "column": -1}]},
    {"ID": "PKG-001", "severity": "FATAL", "message": "Bad zip", "locations": []},
    {"ID": "ACC-009", "severity": "USAGE", "message": "Just a suggestion", "locations": []},
    {"ID": "INF-001", "severity": "INFO", "message": "Info", "locations": []}
  ],
  "checker": {"checkerVersion": "5.4.0", "nFatal": 1, "nError": 1, "nWarning": 1}
}"#;

#[test]
fn reports_parse_and_drop_suggestions() {
    let report = parse_report(SAMPLE_REPORT).unwrap();
    assert_eq!(report.version, "5.4.0");
    assert_eq!((report.fatal, report.errors, report.warnings), (1, 1, 1));
    assert_eq!(report.messages.len(), 3);
    assert_eq!(
        report.messages[0].location.as_deref(),
        Some("OEBPS/chapter-001.xhtml:12:5")
    );
    assert_eq!(
        report.messages[1].location.as_deref(),
        Some("OEBPS/content.opf")
    );
    assert_eq!(report.messages[2].location, None);
    assert!(!report.passed());

    let lines = describe_messages(&report);
    assert_eq!(
        lines[0],
        "EPUBCheck Error RSC-005 in OEBPS/chapter-001.xhtml:12:5: Error while parsing file: element \"p\" not allowed here"
    );
    assert!(lines[1].starts_with("EPUBCheck Warning OPF-085 in OEBPS/content.opf"));
    assert_eq!(lines[2], "EPUBCheck Error PKG-001: Bad zip");

    let clean =
        parse_report(r#"{"messages": [], "checker": {"checkerVersion": "5.4.0"}}"#).unwrap();
    assert!(clean.passed());
    assert!(parse_report("not json")
        .unwrap_err()
        .contains("didn't parse"));
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"").unwrap();
}

fn exe(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(exe_names(name).remove(0));
    touch(&path);
    path
}

#[test]
fn nothing_installed_finds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SearchPaths {
        home: Some(dir.path().to_path_buf()),
        ..SearchPaths::default()
    };
    assert_eq!(find(&paths), None);
    let s = status(&paths);
    assert!(!s.found);
    assert!(s.path.is_none());
    assert!(s.install_hint.contains("EPUBCheck isn't installed"));
}

#[test]
fn a_command_on_the_path_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let cmd = exe(&bin, "epubcheck");
    let paths = SearchPaths {
        path_dirs: vec![dir.path().join("empty"), bin],
        ..SearchPaths::default()
    };
    assert_eq!(find(&paths), Some(Tool::Command(cmd.clone())));
    let s = status(&paths);
    assert!(s.found);
    assert_eq!(s.path, Some(cmd.display().to_string()));
}

#[test]
fn the_override_wins_and_a_jar_needs_java() {
    let dir = tempfile::tempdir().unwrap();
    let on_path = exe(&dir.path().join("bin"), "epubcheck");
    let custom = exe(&dir.path().join("custom"), "my-epubcheck");
    let mut paths = SearchPaths {
        override_path: Some(custom.clone()),
        path_dirs: vec![dir.path().join("bin")],
        ..SearchPaths::default()
    };
    assert_eq!(find(&paths), Some(Tool::Command(custom)));

    let jar = dir.path().join("tools/epubcheck.jar");
    touch(&jar);
    paths.override_path = Some(jar.clone());
    paths.path_dirs = vec![];
    assert_eq!(find(&paths), None, "a jar without Java can't run");

    let java_home = dir.path().join("jdk");
    let java = exe(&java_home.join("bin"), "java");
    paths.java_home = Some(java_home);
    assert_eq!(
        find(&paths),
        Some(Tool::Jar {
            java,
            jar: jar.clone()
        })
    );

    // An override that doesn't exist falls through to the normal search.
    paths.override_path = Some(dir.path().join("missing"));
    paths.path_dirs = vec![dir.path().join("bin")];
    assert_eq!(find(&paths), Some(Tool::Command(on_path)));
}

#[test]
fn an_unzipped_release_in_downloads_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().to_path_buf();
    touch(&home.join("Downloads/epubcheck-5.1.0/epubcheck.jar"));
    let newest = home.join("Downloads/epubcheck-5.4.0/epubcheck.jar");
    touch(&newest);
    touch(&home.join("Downloads/other/epubcheck.jar"));
    let bin = dir.path().join("usr/bin");
    let java = exe(&bin, "java");
    let paths = SearchPaths {
        path_dirs: vec![bin],
        home: Some(home),
        ..SearchPaths::default()
    };
    let tool = find(&paths).unwrap();
    assert_eq!(
        tool,
        Tool::Jar {
            java,
            jar: newest.clone()
        }
    );
    assert_eq!(tool.describe(), newest.display().to_string());
}

#[test]
fn from_env_adds_the_usual_folders() {
    let paths = SearchPaths::from_env();
    assert!(paths
        .path_dirs
        .contains(&PathBuf::from("/opt/homebrew/bin")));
}

#[test]
fn install_hint_names_this_platform() {
    let hint = install_hint();
    if cfg!(target_os = "macos") {
        assert!(hint.contains("brew install epubcheck"));
    } else if cfg!(windows) {
        assert!(hint.contains("w3.org"));
    } else {
        assert!(hint.contains("apt install epubcheck"));
    }
}

fn report_for(path: &str) -> EpubReport {
    EpubReport {
        path: path.into(),
        document_count: 1,
        warnings: vec!["No cover image.".into()],
        epubcheck: None,
        epubcheck_hint: None,
        kobo_path: None,
    }
}

#[test]
fn missing_epubcheck_gives_the_install_hint() {
    let mut report = report_for("/tmp/x.epub");
    validate_into(&mut report, None);
    assert!(report.epubcheck.is_none());
    assert_eq!(report.epubcheck_hint, Some(install_hint()));
    assert_eq!(report.warnings.len(), 1);
}

#[test]
fn a_tool_that_cant_start_is_a_warning() {
    let mut report = report_for("/tmp/x.epub");
    validate_into(
        &mut report,
        Some(Tool::Command(PathBuf::from("/definitely/not/epubcheck"))),
    );
    assert!(report.epubcheck.is_none());
    assert!(report.warnings[1].contains("EPUBCheck couldn't start"));
}

/// A stand-in EPUBCheck: a shell script that writes a canned report to the
/// path after `--json`, as the real one does.
#[cfg(unix)]
fn fake_epubcheck(dir: &Path, report: &str) -> Tool {
    use std::os::unix::fs::PermissionsExt;
    let json = dir.join("canned.json");
    std::fs::write(&json, report).unwrap();
    let script = dir.join("epubcheck");
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncp '{}' \"$3\"\n", json.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    Tool::Command(script)
}

#[cfg(unix)]
#[test]
fn messages_land_in_the_report_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let tool = fake_epubcheck(dir.path(), SAMPLE_REPORT);
    let mut report = report_for("/tmp/x.epub");
    validate_into(&mut report, Some(tool));
    let result = report.epubcheck.as_ref().unwrap();
    assert_eq!(result.errors, 1);
    assert_eq!(report.warnings.len(), 4);
    assert!(report.warnings[1].starts_with("EPUBCheck Error RSC-005"));
}

#[cfg(unix)]
#[test]
fn a_run_without_a_report_says_why() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("epubcheck");
    std::fs::write(
        &script,
        "#!/bin/sh\necho 'Picked up JAVA_TOOL_OPTIONS' >&2\necho 'java: not found' >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = run(&Tool::Command(script), Path::new("/tmp/x.epub")).unwrap_err();
    assert_eq!(err, "EPUBCheck didn't produce a report: java: not found");
}

#[test]
fn jar_tools_run_through_java() {
    let tool = Tool::Jar {
        java: PathBuf::from("/usr/bin/java"),
        jar: PathBuf::from("/x/epubcheck.jar"),
    };
    let cmd = tool.command();
    assert_eq!(cmd.get_program(), "/usr/bin/java");
    let args: Vec<_> = cmd.get_args().collect();
    assert_eq!(args, ["-jar", "/x/epubcheck.jar"]);
}
