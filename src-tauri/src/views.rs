use crate::accounts::{self, Account};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::webview::DownloadEvent;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl, Wry};

/// Height of the injected in-page account bar, in logical pixels. The main
/// window is just a stack of WhatsApp pages, each drawing this bar itself.
pub const BAR_HEIGHT: f64 = 44.0;

const WA_URL: &str = "https://web.whatsapp.com/";

/// Per-account unread counts, keyed by account id. Managed app state.
pub type UnreadMap = Mutex<HashMap<String, u32>>;

/// Currently visible account id. Managed app state, so switching hides only
/// the one view that is actually on screen instead of issuing a hide to every
/// other WKWebView on every click.
#[derive(Default)]
pub struct ActiveView(pub Mutex<Option<String>>);

/// Injected into every WhatsApp page: the account bar (switch, add, rename,
/// remove, dialogs), the Cmd/Ctrl+1..9 shortcut and the unread title reporter.
/// Remote pages reach these commands via ACL (capabilities/whatsapp-pages.json).
const BAR_JS: &str = include_str!("../resources/bar.js");

/// Safari's UA for a macOS major version. Presenting a Chrome UA on macOS makes
/// WhatsApp pick its Chromium calling path, which WebKit cannot run ("Your
/// browser doesn't support calling") even though WebRTC is present — with a
/// Safari UA calls work. Safari freezes the OS token at `10_15_7`; its own
/// version is the OS major + 3 up to macOS 15, and equal to it from macOS 26 on
/// (year-based numbering).
#[cfg(any(target_os = "macos", test))]
pub fn safari_ua(macos_major: u64) -> String {
    let safari = if macos_major >= 26 {
        macos_major
    } else {
        macos_major.max(11) + 3
    };
    format!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/{safari}.0 Safari/605.1.15"
    )
}

#[cfg(target_os = "macos")]
pub fn user_agent() -> String {
    use objc2_foundation::NSProcessInfo;
    let major = NSProcessInfo::processInfo()
        .operatingSystemVersion()
        .majorVersion;
    safari_ua(major.max(0) as u64)
}

#[cfg(not(target_os = "macos"))]
pub fn user_agent() -> String {
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15".to_string()
}

/// Apply per-account session isolation to a webview builder.
///
/// The `default` account uses the default webview store (no override). Every
/// other account gets an isolated, persistent store: on macOS a persisted v4
/// UUID identifier (`WKWebsiteDataStore(forIdentifier:)`, macOS 14+), on other
/// platforms a per-account `data_directory` under the app data dir.
fn apply_isolation(builder: WebviewBuilder<Wry>, account: &Account, app: &AppHandle) -> WebviewBuilder<Wry> {
    if account.id == "default" {
        return builder;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        // A persisted, non-nil v4 UUID; fall back to a fresh one rather than
        // risk the nil-UUID exception. On macOS this is the
        // `WKWebsiteDataStore(forIdentifier:)` identifier.
        let uuid = account.store_uuid.unwrap_or_else(accounts::gen_store_uuid);
        builder.profile_identifier(uuid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let dir = app
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| std::env::temp_dir())
            .join("profiles")
            .join(&account.id);
        let _ = std::fs::create_dir_all(&dir);
        builder.data_directory(dir)
    }
}

/// Build (but do not show) one account's child webview inside the main window.
pub fn build_account_view(
    app: &AppHandle,
    parent: &tauri::Window,
    account: &Account,
) -> tauri::Result<tauri::Webview> {
    let label = accounts::window_label(&account.id);
    let (w, h) = parent
        .inner_size()
        .map(|s| ((s.width as f64).max(520.0), (s.height as f64).max(400.0)))
        .unwrap_or((1100.0, 800.0));

    let builder = WebviewBuilder::new(
        &label,
        WebviewUrl::External(WA_URL.parse().expect("valid url")),
    )
    .user_agent(&user_agent())
    // Keep the page running while hidden: WebKit suspends an inactive WKWebView,
    // which drops WhatsApp's socket after a few minutes on a non-visible
    // account. `Throttle` still clamps timers but the page stays alive, so
    // switching back is instant and background accounts keep receiving.
    .background_throttling(BackgroundThrottlingPolicy::Throttle)
    .zoom_hotkeys_enabled(false)
    .initialization_script(BAR_JS)
    // Never navigate away from WhatsApp Web.
    .on_navigation(|url| {
        url.scheme() == "https" && url.host_str() == Some("web.whatsapp.com")
    })
    // WhatsApp opens chat/invite links in new tabs; answer the request by
    // loading it in the account that is currently visible instead.
    .on_new_window({
        let app = app.clone();
        move |url, _| {
            route_new_window(&app, url);
            tauri::webview::NewWindowResponse::Deny
        }
    })
    // Downloads land in the system Downloads folder with a timestamp prefix so
    // repeated names never collide.
    .on_download(|webview, event| {
        if let DownloadEvent::Requested { destination, .. } = event {
            let base = webview
                .app_handle()
                .path()
                .download_dir()
                .unwrap_or_else(|_| std::env::temp_dir());
            let name = destination
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("download");
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            *destination = base.join(format!("{stamp}_{name}"));
        }
        true
    });

    let builder = apply_isolation(builder, account, app);

    let view = parent.add_child(
        builder,
        LogicalPosition::new(0.0, 0.0),
        LogicalSize::new(w, h),
    )?;
    // Layout is ours: children must follow window resizes (see
    // `layout_accounts`). Visibility is driven by `show_only` so startup and
    // account changes share one code path.
    view.set_auto_resize(false)?;
    let _ = view.hide();
    Ok(view)
}

/// WhatsApp `target=_blank` links: load the URL in the currently visible
/// account view; if none is visible, in the first account view.
fn route_new_window(app: &AppHandle, url: tauri::Url) {
    let file = accounts::load(app);
    let ids: Vec<String> = accounts::sorted(&file).into_iter().map(|a| a.id).collect();
    let active = file.active.filter(|id| ids.contains(id));
    let target = active.or_else(|| ids.first().cloned());
    let Some(id) = target else { return };
    let Some(view) = app.get_webview(&accounts::window_label(&id)) else {
        return;
    };
    let js = format!(
        "window.location.assign({});",
        serde_json::to_string(url.as_str()).unwrap()
    );
    let _ = view.eval(js);
}

/// Show exactly one account view (the active one) and hide the previously
/// visible one. Showing the incoming view before hiding the outgoing one keeps
/// the window from flashing empty during a switch.
pub fn show_only(app: &AppHandle, active_id: &str) {
    let prev = {
        let state = app.state::<ActiveView>();
        let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.replace(active_id.to_string())
    };

    if let Some(view) = app.get_webview(&accounts::window_label(active_id)) {
        let _ = view.show();
    }
    if let Some(prev_id) = prev {
        if prev_id != active_id {
            if let Some(view) = app.get_webview(&accounts::window_label(&prev_id)) {
                let _ = view.hide();
            }
        }
    }
}

/// Resize every account view to fill the main window.
pub fn layout_accounts(app: &AppHandle) {
    let Some(window) = app.get_window("main") else {
        return;
    };
    let Ok(inner) = window.inner_size() else {
        return;
    };
    let Ok(scale) = window.scale_factor() else {
        return;
    };
    let w = inner.width as f64 / scale;
    let h = inner.height as f64 / scale;

    let file = accounts::load(app);
    for account in accounts::sorted(&file) {
        if let Some(view) = app.get_webview(&accounts::window_label(&account.id)) {
            let _ = view.set_position(LogicalPosition::new(0.0, 0.0));
            let _ = view.set_size(LogicalSize::new(w, h));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safari_ua_tracks_os_major() {
        assert!(safari_ua(14).contains("Version/17.0"));
        assert!(safari_ua(15).contains("Version/18.0"));
        assert!(safari_ua(26).contains("Version/26.0"));
        assert!(safari_ua(27).contains("Version/27.0"));
        assert!(safari_ua(0).contains("Version/14.0"));
    }
}