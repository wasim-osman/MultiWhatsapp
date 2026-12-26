use crate::accounts::{self, Account, AccountsFile};
use crate::views::{self, UnreadMap};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// Held across each account command's load-modify-save (and its window build),
/// so two account commands running at once cannot interleave and lose a change.
pub struct Mutations(pub Mutex<()>);

#[derive(Serialize)]
pub struct AccountState {
    pub id: String,
    pub name: String,
    pub unread: u32,
    pub active: bool,
}

#[derive(Serialize)]
pub struct AppState {
    pub accounts: Vec<AccountState>,
    pub active: Option<String>,
}

fn state_from(app: &AppHandle, file: &AccountsFile) -> AppState {
    let map = app.state::<UnreadMap>();
    let unread = map.lock().unwrap_or_else(|e| e.into_inner());
    AppState {
        accounts: accounts::sorted(file)
            .into_iter()
            .map(|a: Account| AccountState {
                unread: unread.get(&a.id).copied().unwrap_or(0),
                active: file.active.as_deref() == Some(a.id.as_str()),
                id: a.id,
                name: a.name,
            })
            .collect(),
        active: file.active.clone(),
    }
}

fn state(app: &AppHandle) -> AppState {
    let file = accounts::load(app);
    state_from(app, &file)
}

/// Parse WhatsApp Web's document title, e.g. `(3) WhatsApp` -> 3.
fn parse_unread(title: &str) -> Option<u32> {
    let rest = title.strip_prefix('(')?;
    let end = rest.find(')')?;
    rest[..end].parse().ok()
}

#[tauri::command]
pub fn app_state(app: AppHandle) -> AppState {
    state(&app)
}

#[tauri::command]
pub fn report_title(window: tauri::Webview, app: AppHandle, title: String) {
    let Some(id) = accounts::id_from_label(window.label()) else {
        return;
    };
    let unread_state = app.state::<UnreadMap>();
    let mut map = unread_state.lock().unwrap_or_else(|e| e.into_inner());
    match parse_unread(&title) {
        Some(n) => {
            map.insert(id.to_string(), n);
        }
        None => {
            map.remove(id);
        }
    }
}

#[tauri::command]
pub async fn add_account(
    app: AppHandle,
    mutations: tauri::State<'_, Mutations>,
    name: Option<String>,
) -> Result<AppState, String> {
    let _guard = mutations.0.lock().unwrap_or_else(|e| e.into_inner());

    let mut file = accounts::load(&app);
    let account = accounts::add(&mut file, name.as_deref());
    accounts::set_active(&mut file, &account.id);
    accounts::save(&app, &file)?;

    let Some(main) = app.get_window("main") else {
        return Err("main window is missing".into());
    };
    // Build the new account's view first; only then switch to it, so a failed
    // build does not leave the shell pointing at a view that does not exist.
    let view = views::build_account_view(&app, &main, &account).map_err(|e| e.to_string())?;
    views::layout_accounts(&app);
    views::show_only(&app, &account.id);
    let _ = view;
    Ok(state(&app))
}

#[tauri::command]
pub async fn switch_account(
    app: AppHandle,
    mutations: tauri::State<'_, Mutations>,
    id: String,
) -> Result<AppState, String> {
    let _guard = mutations.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = accounts::load(&app);
    if !file.accounts.iter().any(|a| a.id == id) {
        return Err(format!("account not found: {id}"));
    }
    accounts::set_active(&mut file, &id);
    // Flip the visible webview first — this is the only part the user sees,
    // and executing it before the disk write/focus call avoids a stutter.
    views::show_only(&app, &id);
    accounts::save(&app, &file)?;
    if let Some(w) = app.get_window("main") {
        let _ = w.set_focus();
    }
    Ok(state_from(&app, &file))
}

/// Cmd/Ctrl+1..9: switch to the Nth account (by display order). Returns
/// `switched: false` when the index is out of range so the page can leave the
/// keypress to WhatsApp untouched.
#[tauri::command]
pub async fn switch_index(
    app: AppHandle,
    mutations: tauri::State<'_, Mutations>,
    index: u32,
) -> Result<serde_json::Value, String> {
    let _guard = mutations.0.lock().unwrap_or_else(|e| e.into_inner());
    let file = accounts::load(&app);
    let sorted = accounts::sorted(&file);
    match sorted.get(index as usize) {
        Some(account) => {
            let mut file = file;
            accounts::set_active(&mut file, &account.id);
            accounts::save(&app, &file)?;
            views::show_only(&app, &account.id);
            Ok(serde_json::json!({ "switched": true, "id": account.id }))
        }
        None => Ok(serde_json::json!({ "switched": false })),
    }
}

#[tauri::command]
pub async fn rename_account(
    app: AppHandle,
    mutations: tauri::State<'_, Mutations>,
    id: String,
    name: String,
) -> Result<AppState, String> {
    let _guard = mutations.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = accounts::load(&app);
    if !accounts::rename(&mut file, &id, &name) {
        return Err("could not rename account".into());
    }
    accounts::save(&app, &file)?;
    Ok(state(&app))
}

#[tauri::command]
pub async fn remove_account(
    app: AppHandle,
    mutations: tauri::State<'_, Mutations>,
    id: String,
) -> Result<AppState, String> {
    let _guard = mutations.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = accounts::load(&app);
    if file.accounts.len() <= 1 {
        return Err("keep at least one account".into());
    }
    let removed = accounts::remove(&mut file, &id)
        .ok_or_else(|| format!("account not found: {id}"))?;
    accounts::save(&app, &file)?;

    // Tear down the webview and wipe its session data (cookies, IndexedDB),
    // matching whatRust's removal behaviour.
    let label = accounts::window_label(&removed.id);
    if let Some(view) = app.get_webview(&label) {
        let _ = view.clear_all_browsing_data();
        let _ = view.close();
    }
    app.state::<UnreadMap>()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&removed.id);

    // If the removed account was active, show the new first account.
    let file = accounts::load(&app);
    if let Some(active) = file.active.clone() {
        views::show_only(&app, &active);
    }
    Ok(state(&app))
}