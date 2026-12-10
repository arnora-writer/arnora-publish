//! Arnora Publish: turns a finished manuscript into upload-ready print PDFs and EPUBs.
//! Offline only: no network calls, accounts, telemetry or AI.

pub mod commands;
pub mod db;
pub mod kindling_derived;
pub mod parsers;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init());

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        use tauri::Manager;
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));

    builder
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::book::close_book,
            commands::book::create_book_from_manuscript,
            commands::publish::create_edition,
            commands::publish::create_matter_item,
            commands::publish::create_pen_name_profile,
            commands::publish::delete_edition,
            commands::publish::delete_matter_item,
            commands::publish::delete_pen_name_profile,
            commands::publish::delete_preset,
            commands::publish::duplicate_preset,
            commands::publish::epubcheck_status,
            commands::publish::export_cover_spec,
            commands::publish::export_epub,
            commands::publish::export_print_pdf,
            commands::publish::get_book_ir,
            commands::book::get_open_book,
            commands::publish::get_print_flags,
            commands::publish::list_editions,
            commands::publish::list_matter_items,
            commands::publish::list_pen_name_profiles,
            commands::publish::list_presets,
            commands::book::open_book,
            commands::publish::preview_epub_edition,
            commands::book::preview_manuscript_import,
            commands::publish::preview_print_edition,
            commands::publish::render_print_preview,
            commands::publish::reorder_editions,
            commands::publish::reorder_matter_items,
            commands::publish::set_print_flags,
            commands::book::update_book_details,
            commands::manuscript_update::preview_manuscript_update,
            commands::manuscript_update::update_manuscript,
            commands::publish::update_edition,
            commands::publish::update_matter_item,
            commands::publish::update_pen_name_profile,
            commands::publish::update_preset,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Arnora Publish");
}
