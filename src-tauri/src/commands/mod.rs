//! Tauri commands. Every command here must also be listed in `generate_handler!` in
//! `lib.rs`, or it compiles and then fails only at runtime.

pub mod book;
pub mod library;
pub mod manuscript_update;
pub mod publish;
pub mod state;

pub use state::AppState;

use serde::Serialize;

/// What the frontend's start screen shows. Mirrors `AppInfo` in `src/lib/appInfo.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

/// The app's display name, the one place Rust spells it out.
pub const APP_NAME: &str = "Arnora Publish";

pub fn app_info_value() -> AppInfo {
    AppInfo {
        name: APP_NAME.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    app_info_value()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_name_and_crate_version() {
        let info = app_info_value();
        assert_eq!(info.name, "Arnora Publish");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn app_info_serializes_with_the_field_names_the_frontend_reads() {
        let json = serde_json::to_value(app_info_value()).unwrap();
        assert!(json.get("name").is_some());
        assert!(json.get("version").is_some());
    }

    #[test]
    fn crate_version_matches_tauri_config_and_package_json() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        let pkg: serde_json::Value =
            serde_json::from_str(include_str!("../../../package.json")).unwrap();
        assert_eq!(conf["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(pkg["version"], env!("CARGO_PKG_VERSION"));
    }
}
