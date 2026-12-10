//! App settings, kept in the library's `settings` table as one JSON value so
//! a new setting needs no migration. Unknown or malformed values fall back to
//! the defaults.

use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::{Deserialize, Serialize};

const KEY: &str = "app";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: Theme,
    /// Where the save dialog starts for a new book file.
    pub default_folder: Option<String>,
    /// An EPUBCheck jar or launcher to use instead of searching for one.
    pub epubcheck_path: Option<String>,
    /// When presets and pen names were last imported from Arnora Writer.
    pub arnora_writer_imported_at: Option<String>,
}

impl AppSettings {
    /// Blank paths become `None`, so clearing a field clears the setting.
    pub fn tidied(mut self) -> Self {
        fn tidy(v: Option<String>) -> Option<String> {
            v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        }
        self.default_folder = tidy(self.default_folder);
        self.epubcheck_path = tidy(self.epubcheck_path);
        self
    }
}

pub fn load(conn: &Connection) -> Result<AppSettings> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![KEY],
            |r| r.get(0),
        )
        .optional()?;
    Ok(raw
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

pub fn save(conn: &Connection, settings: &AppSettings) -> Result<()> {
    let raw = serde_json::to_string(settings)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![KEY, raw],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_until_saved_and_round_trip() {
        let conn = crate::library::open_in_memory();
        assert_eq!(load(&conn).unwrap(), AppSettings::default());
        let s = AppSettings {
            theme: Theme::Dark,
            default_folder: Some("/books".into()),
            epubcheck_path: Some("/tools/epubcheck.jar".into()),
            arnora_writer_imported_at: None,
        };
        save(&conn, &s).unwrap();
        save(&conn, &s).unwrap();
        assert_eq!(load(&conn).unwrap(), s);
    }

    #[test]
    fn malformed_or_partial_values_fall_back() {
        let conn = crate::library::open_in_memory();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app', 'not json')",
            [],
        )
        .unwrap();
        assert_eq!(load(&conn).unwrap(), AppSettings::default());
        conn.execute(
            "UPDATE settings SET value = '{\"theme\":\"light\"}' WHERE key = 'app'",
            [],
        )
        .unwrap();
        assert_eq!(load(&conn).unwrap().theme, Theme::Light);
    }

    #[test]
    fn blank_paths_are_cleared() {
        let s = AppSettings {
            default_folder: Some("  ".into()),
            epubcheck_path: Some(" /x.jar ".into()),
            ..Default::default()
        }
        .tidied();
        assert_eq!(s.default_folder, None);
        assert_eq!(s.epubcheck_path.as_deref(), Some("/x.jar"));
    }

    #[test]
    fn settings_use_the_field_names_the_frontend_reads() {
        let json = serde_json::to_value(AppSettings::default()).unwrap();
        for key in [
            "theme",
            "defaultFolder",
            "epubcheckPath",
            "arnoraWriterImportedAt",
        ] {
            assert!(json.get(key).is_some(), "{key}");
        }
        assert_eq!(json["theme"], "system");
    }
}
