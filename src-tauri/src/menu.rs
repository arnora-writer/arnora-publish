//! The app menu: File (new, open, recent, update, export, close), Edit,
//! Window and Help.
//!
//! Menu items that act on the book send a `menu` event with the item's id to
//! the frontend, which runs the same action as the matching button. Help
//! items open a page on GitHub in the system browser; the app itself never
//! goes online. The frontend calls `refresh_menu` whenever the open book or
//! the recent list changes. The menu is built once; a refresh refills Open
//! Recent and turns the book items on or off in place (rebuilding it would
//! re-register every shortcut, which GTK complains about).

use crate::commands::AppState;
use crate::library::{self, RecentBook};
use std::sync::Mutex;
use tauri::menu::{
    AboutMetadataBuilder, Menu, MenuBuilder, MenuItem, MenuItemBuilder, PredefinedMenuItem,
    Submenu, SubmenuBuilder,
};
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// The event the frontend listens for; its payload is the item id.
pub const MENU_EVENT: &str = "menu";

pub const NEW_BOOK: &str = "new_book";
pub const OPEN_BOOK: &str = "open_book";
pub const UPDATE_MANUSCRIPT: &str = "update_manuscript";
pub const EXPORT_ALL: &str = "export_all";
pub const NARRATION: &str = "narration";
pub const CLOSE_BOOK: &str = "close_book";
pub const SETTINGS: &str = "settings";
/// Open Recent items are `recent:<path>`.
pub const RECENT_PREFIX: &str = "recent:";

const REPO: &str = "https://github.com/arnora-writer/arnora-publish";

/// The page a Help item opens, by item id.
pub fn help_url(id: &str) -> Option<String> {
    match id {
        "help_updates" => Some(format!("{REPO}/releases/latest")),
        "help_release_notes" => Some(format!("{REPO}/blob/main/CHANGELOG.md")),
        "help_user_guide" => Some(format!("{REPO}/blob/main/docs/user-guide.md")),
        _ => None,
    }
}

/// How many recent books the menu lists.
pub const RECENT_LIMIT: usize = 10;

/// Open Recent's items: (id, label, enabled), newest first. A missing file
/// stays listed but greyed out, as on the Library screen.
pub fn recent_items(recent: &[RecentBook]) -> Vec<(String, String, bool)> {
    recent
        .iter()
        .take(RECENT_LIMIT)
        .map(|b| {
            let file = std::path::Path::new(&b.path)
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| b.path.clone());
            let title = if b.title.trim().is_empty() {
                file
            } else {
                format!("{} ({file})", b.title.trim())
            };
            (format!("{RECENT_PREFIX}{}", b.path), title, b.exists)
        })
        .collect()
}

/// The parts of the menu a refresh changes.
pub struct MenuHandles<R: Runtime> {
    recent: Submenu<R>,
    book_items: Vec<MenuItem<R>>,
}

fn plain_item<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    label: &str,
    accel: Option<&str>,
    enabled: bool,
) -> tauri::Result<MenuItem<R>> {
    let mut b = MenuItemBuilder::with_id(id, label).enabled(enabled);
    if let Some(a) = accel {
        b = b.accelerator(a);
    }
    b.build(app)
}

/// Build the whole menu bar, with an empty Open Recent and no book open.
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<(Menu<R>, MenuHandles<R>)> {
    let item = |id: &str, label: &str, accel: Option<&str>, enabled: bool| {
        plain_item(app, id, label, accel, enabled)
    };

    let open_recent = SubmenuBuilder::new(app, "Open Recent").build()?;
    let update = item(
        UPDATE_MANUSCRIPT,
        "Update Manuscript\u{2026}",
        Some("CmdOrCtrl+U"),
        false,
    )?;
    let export_all = item(
        EXPORT_ALL,
        "Export All\u{2026}",
        Some("CmdOrCtrl+Shift+E"),
        false,
    )?;
    let narration = item(
        NARRATION,
        "Narrator\u{2019}s Manuscript\u{2026}",
        Some("CmdOrCtrl+Shift+N"),
        false,
    )?;
    let close = item(CLOSE_BOOK, "Close Book", Some("CmdOrCtrl+W"), false)?;

    let mut file = SubmenuBuilder::new(app, "File")
        .item(&item(
            NEW_BOOK,
            "New Book from Manuscript\u{2026}",
            Some("CmdOrCtrl+N"),
            true,
        )?)
        .item(&item(
            OPEN_BOOK,
            "Open Book\u{2026}",
            Some("CmdOrCtrl+O"),
            true,
        )?)
        .item(&open_recent)
        .separator()
        .item(&update)
        .item(&export_all)
        .item(&narration)
        .separator()
        .item(&close);
    if !cfg!(target_os = "macos") {
        file = file
            .separator()
            .item(&item(SETTINGS, "Settings\u{2026}", Some("Ctrl+,"), true)?)
            .separator()
            .item(&PredefinedMenuItem::quit(app, Some("Quit"))?);
    }

    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;

    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .fullscreen()
        .build()?;

    let help = SubmenuBuilder::new(app, "Help")
        .item(&item("help_user_guide", "User Guide", None, true)?)
        .item(&item("help_release_notes", "Release Notes", None, true)?)
        .separator()
        .item(&item(
            "help_updates",
            "Check for Updates\u{2026}",
            None,
            true,
        )?)
        .build()?;

    let mut bar = MenuBuilder::new(app);
    if cfg!(target_os = "macos") {
        let about = AboutMetadataBuilder::new()
            .name(Some("Arnora Publish"))
            .version(Some(app.package_info().version.to_string()))
            .build();
        let app_menu = SubmenuBuilder::new(app, "Arnora Publish")
            .about(Some(about))
            .separator()
            .item(&item(SETTINGS, "Settings\u{2026}", Some("Cmd+,"), true)?)
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .quit()
            .build()?;
        bar = bar.item(&app_menu);
    }
    let menu = bar
        .item(&file.build()?)
        .item(&edit)
        .item(&window)
        .item(&help)
        .build()?;
    let handles = MenuHandles {
        recent: open_recent,
        book_items: vec![update, export_all, narration, close],
    };
    Ok((menu, handles))
}

/// Refill Open Recent and turn the book items on or off.
fn update<R: Runtime>(
    app: &AppHandle<R>,
    handles: &MenuHandles<R>,
    recent: &[RecentBook],
    book_open: bool,
) -> tauri::Result<()> {
    for old in handles.recent.items()? {
        handles.recent.remove(&old)?;
    }
    let items = recent_items(recent);
    if items.is_empty() {
        handles.recent.append(&plain_item(
            app,
            "recent_none",
            "No Recent Books",
            None,
            false,
        )?)?;
    }
    for (id, label, enabled) in &items {
        handles
            .recent
            .append(&plain_item(app, id, label, None, *enabled)?)?;
    }
    for item in &handles.book_items {
        item.set_enabled(book_open)?;
    }
    Ok(())
}

/// Build the menu, set it on the app and keep its handles for refreshes.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let (menu, handles) = build(app)?;
    app.set_menu(menu)?;
    app.manage(Mutex::new(handles));
    refresh(app)
}

/// Bring Open Recent and the book items up to date.
pub fn refresh(app: &AppHandle) -> tauri::Result<()> {
    let Some(handles) = app.try_state::<Mutex<MenuHandles<tauri::Wry>>>() else {
        return Ok(());
    };
    let state = app.state::<AppState>();
    let recent = state
        .with_library(|conn| library::list_recent(conn).map_err(|e| e.to_string()))
        .ok()
        .flatten()
        .unwrap_or_default();
    let handles = handles.lock().unwrap_or_else(|e| e.into_inner());
    update(app, &handles, &recent, state.is_open())
}

/// Route a menu click: Help items open their page, the rest go to the
/// frontend.
pub fn handle<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if let Some(url) = help_url(id) {
        use tauri_plugin_opener::OpenerExt;
        if let Err(e) = app.opener().open_url(url, None::<&str>) {
            eprintln!("Couldn't open the browser: {e}");
        }
        return;
    }
    let _ = app.emit(MENU_EVENT, id.to_string());
}

/// Rebuild the menu after the open book or the recent list changed.
#[tauri::command]
pub async fn refresh_menu(app: AppHandle) -> Result<(), String> {
    refresh(&app).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(path: &str, title: &str, exists: bool) -> RecentBook {
        RecentBook {
            path: path.into(),
            title: title.into(),
            author: None,
            opened_at: "2026-12-11T00:00:00Z".into(),
            exists,
        }
    }

    #[test]
    fn help_items_open_pages_on_github() {
        assert_eq!(
            help_url("help_updates").as_deref(),
            Some("https://github.com/arnora-writer/arnora-publish/releases/latest")
        );
        assert!(help_url("help_release_notes")
            .unwrap()
            .ends_with("/CHANGELOG.md"));
        assert!(help_url("help_user_guide")
            .unwrap()
            .ends_with("/docs/user-guide.md"));
        assert_eq!(help_url(NEW_BOOK), None);
    }

    #[test]
    fn recent_items_name_the_book_and_its_file() {
        let items = recent_items(&[
            book("/books/ledger.arnorabook", "The Lantern Ledger", true),
            book("/gone/old.arnorabook", "  ", false),
        ]);
        assert_eq!(
            items,
            vec![
                (
                    "recent:/books/ledger.arnorabook".to_string(),
                    "The Lantern Ledger (ledger.arnorabook)".to_string(),
                    true
                ),
                (
                    "recent:/gone/old.arnorabook".to_string(),
                    "old.arnorabook".to_string(),
                    false
                ),
            ]
        );
        let many: Vec<RecentBook> = (0..15)
            .map(|i| book(&format!("/b/{i}.arnorabook"), "B", true))
            .collect();
        assert_eq!(recent_items(&many).len(), RECENT_LIMIT);
    }
}
