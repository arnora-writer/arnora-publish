//! EPUBCheck, the W3C validator every retailer runs on upload.
//!
//! EPUBCheck is a Java program and isn't bundled. Arnora Publish looks for a
//! copy that's already installed and never downloads one (no network). It
//! looks, in order, at:
//!
//! 1. `ARNORA_EPUBCHECK`: the path to an `epubcheck` command or to
//!    `epubcheck.jar`.
//! 2. An `epubcheck` command on `PATH`, or in the usual Homebrew and Linux
//!    folders (apps started from the Dock or Start menu don't see the shell's
//!    `PATH`).
//! 3. `epubcheck.jar` in an `epubcheck*` folder in the home or Downloads
//!    folder (the unzipped W3C release), run with Java.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// How to start EPUBCheck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    /// A launcher such as Homebrew's or Debian's `epubcheck`.
    Command(PathBuf),
    /// The W3C release jar, run with this Java.
    Jar { java: PathBuf, jar: PathBuf },
}

impl Tool {
    pub fn describe(&self) -> String {
        match self {
            Tool::Command(p) => p.display().to_string(),
            Tool::Jar { jar, .. } => jar.display().to_string(),
        }
    }

    fn command(&self) -> Command {
        match self {
            Tool::Command(p) => Command::new(p),
            Tool::Jar { java, jar } => {
                let mut c = Command::new(java);
                c.arg("-jar").arg(jar);
                c
            }
        }
    }
}

/// Where to look. Split out so tests can point it at a temp folder.
#[derive(Debug, Clone, Default)]
pub struct SearchPaths {
    pub override_path: Option<PathBuf>,
    pub path_dirs: Vec<PathBuf>,
    pub home: Option<PathBuf>,
    pub java_home: Option<PathBuf>,
}

impl SearchPaths {
    pub fn from_env() -> Self {
        let mut path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        for extra in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/bin",
            "/opt/homebrew/opt/openjdk/bin",
            "/usr/local/opt/openjdk/bin",
        ] {
            let extra = PathBuf::from(extra);
            if !path_dirs.contains(&extra) {
                path_dirs.push(extra);
            }
        }
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        Self {
            override_path: std::env::var_os("ARNORA_EPUBCHECK")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            path_dirs,
            home,
            java_home: std::env::var_os("JAVA_HOME").map(PathBuf::from),
        }
    }
}

fn exe_names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
        ]
    } else {
        vec![name.to_string()]
    }
}

fn find_in(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    dirs.iter()
        .flat_map(|d| exe_names(name).into_iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

fn find_java(paths: &SearchPaths) -> Option<PathBuf> {
    if let Some(home) = &paths.java_home {
        if let Some(java) = find_in(&[home.join("bin")], "java") {
            return Some(java);
        }
    }
    find_in(&paths.path_dirs, "java")
}

fn is_jar(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("jar"))
}

/// Unzipped W3C releases (`epubcheck-5.x.x/epubcheck.jar`) in the home or
/// Downloads folder, newest name first.
fn release_jars(home: &Path) -> Vec<PathBuf> {
    let mut jars: Vec<PathBuf> = Vec::new();
    for base in [home.to_path_buf(), home.join("Downloads")] {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("epubcheck") {
                let jar = entry.path().join("epubcheck.jar");
                if jar.is_file() {
                    jars.push(jar);
                }
            }
        }
    }
    jars.sort();
    jars.reverse();
    jars
}

/// Find an installed EPUBCheck. `None` if there isn't one (or a jar is
/// found but Java isn't).
pub fn find(paths: &SearchPaths) -> Option<Tool> {
    if let Some(p) = &paths.override_path {
        if p.is_file() {
            return if is_jar(p) {
                find_java(paths).map(|java| Tool::Jar {
                    java,
                    jar: p.clone(),
                })
            } else {
                Some(Tool::Command(p.clone()))
            };
        }
    }
    if let Some(cmd) = find_in(&paths.path_dirs, "epubcheck") {
        return Some(Tool::Command(cmd));
    }
    let jar = paths
        .home
        .as_deref()
        .and_then(|h| release_jars(h).into_iter().next())?;
    find_java(paths).map(|java| Tool::Jar { java, jar })
}

/// The one-line install tip for this computer.
pub fn install_hint() -> String {
    let how = if cfg!(target_os = "macos") {
        "In Terminal, run: brew install epubcheck"
    } else if cfg!(target_os = "windows") {
        "Install Java, then download EPUBCheck from https://www.w3.org/publishing/epubcheck/ and unzip it into your Downloads folder"
    } else {
        "In a terminal, run: sudo apt install epubcheck (or your system's package manager)"
    };
    format!(
        "EPUBCheck isn't installed, so the EPUB wasn't validated. Stores run it on every upload. {how}, then export again."
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub found: bool,
    pub path: Option<String>,
    pub install_hint: String,
}

pub fn status(paths: &SearchPaths) -> Status {
    let tool = find(paths);
    Status {
        found: tool.is_some(),
        path: tool.map(|t| t.describe()),
        install_hint: install_hint(),
    }
}

// ============================================================================
// Report
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    /// `FATAL`, `ERROR`, `WARNING`, `USAGE` or `INFO`.
    pub severity: String,
    /// EPUBCheck's message id, e.g. `RSC-005`.
    pub id: String,
    pub message: String,
    /// `OEBPS/chapter-001.xhtml:12:5`, when EPUBCheck gives one.
    pub location: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub version: String,
    pub fatal: usize,
    pub errors: usize,
    pub warnings: usize,
    pub messages: Vec<Message>,
}

impl Report {
    /// Whether stores will accept it: no fatal errors and no errors.
    pub fn passed(&self) -> bool {
        self.fatal == 0 && self.errors == 0
    }
}

#[derive(Deserialize)]
struct RawReport {
    #[serde(default)]
    checker: RawChecker,
    #[serde(default)]
    messages: Vec<RawMessage>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawChecker {
    #[serde(default)]
    checker_version: String,
}

#[derive(Deserialize)]
struct RawMessage {
    #[serde(rename = "ID", default)]
    id: String,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    locations: Vec<RawLocation>,
}

#[derive(Deserialize)]
struct RawLocation {
    #[serde(default)]
    path: String,
    #[serde(default)]
    line: i64,
    #[serde(default)]
    column: i64,
}

/// Parse EPUBCheck's `--json` report. Usage and info messages (suggestions,
/// not problems) are dropped.
pub fn parse_report(json: &str) -> Result<Report, String> {
    let raw: RawReport =
        serde_json::from_str(json).map_err(|e| format!("EPUBCheck's report didn't parse: {e}"))?;
    let mut report = Report {
        version: raw.checker.checker_version,
        fatal: 0,
        errors: 0,
        warnings: 0,
        messages: Vec::new(),
    };
    for m in raw.messages {
        let severity = m.severity.to_uppercase();
        match severity.as_str() {
            "FATAL" => report.fatal += 1,
            "ERROR" => report.errors += 1,
            "WARNING" => report.warnings += 1,
            _ => continue,
        }
        let location = m.locations.first().map(|l| {
            if l.line > 0 {
                format!("{}:{}:{}", l.path, l.line, l.column.max(0))
            } else {
                l.path.clone()
            }
        });
        report.messages.push(Message {
            severity,
            id: m.id,
            message: m.message,
            location,
        });
    }
    Ok(report)
}

/// Run EPUBCheck on `epub` and read its JSON report.
pub fn run(tool: &Tool, epub: &Path) -> Result<Report, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let json_path = dir.path().join("report.json");
    let output = tool
        .command()
        .arg(epub)
        .arg("--json")
        .arg(&json_path)
        .output()
        .map_err(|e| format!("EPUBCheck couldn't start ({}): {e}", tool.describe()))?;
    match std::fs::read_to_string(&json_path) {
        Ok(json) => parse_report(&json),
        Err(_) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty() && !l.starts_with("Picked up"))
                .unwrap_or("no output");
            Err(format!("EPUBCheck didn't produce a report: {detail}"))
        }
    }
}

/// One line per message for the workspace's warnings list.
pub fn describe_messages(report: &Report) -> Vec<String> {
    report
        .messages
        .iter()
        .map(|m| {
            let level = match m.severity.as_str() {
                "FATAL" | "ERROR" => "Error",
                _ => "Warning",
            };
            match &m.location {
                Some(loc) => format!("EPUBCheck {level} {} in {loc}: {}", m.id, m.message),
                None => format!("EPUBCheck {level} {}: {}", m.id, m.message),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "epubcheck_tests.rs"]
mod tests;
