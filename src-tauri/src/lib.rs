mod accounts;
mod commands;
mod views;

use accounts::AccountsFile;
use commands::Mutations;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(views::UnreadMap::default())
        .manage(views::ActiveView::default())
        .manage(Mutations(std::sync::Mutex::new(())))
        .invoke_handler(tauri::generate_handler![
            commands::app_state,
            commands::add_account,
            commands::switch_account,
            commands::switch_index,
            commands::rename_account,
            commands::remove_account,
            commands::report_title
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // Guarantee at least the default account exists.
            {
                let mut file = accounts::load(&handle);
                if file.accounts.is_empty() {
                    file = AccountsFile::default();
                    accounts::save(&handle, &file)?;
                }
            }

            // The main window is a plain window; its content is entirely made
            // of child webviews: one WhatsApp Web view per account, each
            // drawing the account bar. Every account stays loaded and logged
            // in in its own space; only the active one is visible.
            let window = tauri::window::WindowBuilder::new(&handle, "main")
                .title("MultiWhatsapp")
                .inner_size(1100.0, 800.0)
                .min_inner_size(520.0, 600.0)
                .center()
                .visible(true)
                // Content spans the whole frame (traffic lights float over the
                // account bar), so child webview coordinates need no title-bar
                // offset.
                .title_bar_style(tauri::TitleBarStyle::Transparent)
                .background_color(tauri::utils::config::Color(17, 27, 33, 255))
                .build()?;

            // One child webview per account, filling the window. Each page
            // draws its own account bar at the top (resources/bar.js).
            let file = accounts::load(&handle);
            for account in accounts::sorted(&file) {
                if let Err(e) = views::build_account_view(&handle, &window, &account) {
                    eprintln!("MultiWhatsapp: account view failed: {e}");
                }
            }
            let active = file
                .active
                .clone()
                .unwrap_or_else(|| "default".to_string());
            views::layout_accounts(&handle);
            views::show_only(&handle, &active);

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    let app = window.app_handle().clone();
                    views::layout_accounts(&app);
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running MultiWhatsapp");
}