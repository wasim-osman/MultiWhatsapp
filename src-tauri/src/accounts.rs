use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// A single WhatsApp account.
///
/// `store_uuid` is `Some` for every non-default account and is used on macOS as
/// the `WKWebsiteDataStore(forIdentifier:)` identifier, so each account keeps its
/// own persistent cookies / localStorage / IndexedDB ("separate space"). It is
/// persisted so the identifier is stable across launches. The `default` account
/// keeps `None` and uses the shared default webview store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub order: u32,
    #[serde(default)]
    pub store_uuid: Option<[u8; 16]>,
}

/// The persisted accounts file. `next_seq` is a monotonic counter so a removed
/// then re-added account never reuses a stale id (and thus a stale data store).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountsFile {
    pub accounts: Vec<Account>,
    pub next_seq: u32,
    /// Account shown at startup, if any.
    pub active: Option<String>,
}

impl Default for AccountsFile {
    fn default() -> Self {
        Self {
            accounts: vec![Account {
                id: "default".to_string(),
                name: "WhatsApp".to_string(),
                order: 0,
                store_uuid: None,
            }],
            next_seq: 1,
            active: Some("default".to_string()),
        }
    }
}

fn accounts_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join("accounts.json"))
}

pub fn load(app: &AppHandle) -> AccountsFile {
    let Ok(path) = accounts_path(app) else {
        return AccountsFile::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<AccountsFile>(&s).ok())
        .unwrap_or_default()
}

/// Atomic save: write a temp file, then rename over the target.
pub fn save(app: &AppHandle, f: &AccountsFile) -> Result<(), String> {
    let path = accounts_path(app).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(f).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Pure mutations (no I/O) — unit-tested below.
// ---------------------------------------------------------------------------

/// Append a new account. Allocates `acct-{next_seq}`, bumps `next_seq`, places
/// it after the current highest `order`, and gives it a fresh persisted store
/// UUID. `name` falls back to "Account {n}" where n is the allocated sequence.
pub fn add(f: &mut AccountsFile, name: Option<&str>) -> Account {
    let seq = f.next_seq;
    let id = format!("acct-{seq}");
    f.next_seq += 1;
    let order = f.accounts.iter().map(|a| a.order).max().map_or(0, |m| m + 1);
    let name = match name.map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => n.to_string(),
        None => format!("Account {seq}"),
    };
    let account = Account {
        id,
        name,
        order,
        store_uuid: Some(gen_store_uuid()),
    };
    f.accounts.push(account.clone());
    account
}

/// Remove an account by id. Returns the removed account, or `None` if unknown.
pub fn remove(f: &mut AccountsFile, id: &str) -> Option<Account> {
    let idx = f.accounts.iter().position(|a| a.id == id)?;
    let removed = f.accounts.remove(idx);
    if f.active.as_deref() == Some(id) {
        f.active = f.accounts.first().map(|a| a.id.clone());
    }
    // Re-pack orders so they stay contiguous.
    for (i, a) in f.accounts.iter_mut().enumerate() {
        a.order = i as u32;
    }
    Some(removed)
}

/// Rename an account. Returns false when the id is unknown or the name is blank.
pub fn rename(f: &mut AccountsFile, id: &str, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    match f.accounts.iter_mut().find(|a| a.id == id) {
        Some(a) => {
            a.name = name.to_string();
            true
        }
        None => false,
    }
}

/// Mark an account active (startup + current view). No-op on unknown id.
pub fn set_active(f: &mut AccountsFile, id: &str) {
    if f.accounts.iter().any(|a| a.id == id) {
        f.active = Some(id.to_string());
    }
}

/// Accounts sorted by `order`.
pub fn sorted(f: &AccountsFile) -> Vec<Account> {
    let mut v = f.accounts.clone();
    v.sort_by_key(|a| a.order);
    v
}

// ---------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------

/// Window (child webview) label for an account, e.g. `wa-default`.
pub fn window_label(id: &str) -> String {
    format!("wa-{id}")
}

/// Extract the account id from a webview label.
pub fn id_from_label(label: &str) -> Option<&str> {
    label.strip_prefix("wa-")
}

/// macOS's `WKWebsiteDataStore.dataStoreForIdentifier:` raises
/// `NSInvalidArgumentException` on the all-zeros UUID and wry does not guard it,
/// so this must never return `[0; 16]`. Current `SystemTime` nanos XORed with a
/// process-local monotonic counter — not `DefaultHasher`, which is nil-prone and
/// hash-unstable across Rust versions.
pub fn gen_store_uuid() -> [u8; 16] {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);

    let hi = nanos.rotate_left(17) ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let lo = counter
        .rotate_left(31)
        .wrapping_add(nanos.wrapping_mul(0xD6E8_FEB8_6659_FD93));

    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_le_bytes());
    b[8..].copy_from_slice(&lo.to_le_bytes());

    // RFC-4122 v4 bits.
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_has_one_default_account() {
        let f = AccountsFile::default();
        assert_eq!(f.accounts.len(), 1);
        assert_eq!(f.accounts[0].id, "default");
        assert_eq!(f.accounts[0].store_uuid, None);
    }

    #[test]
    fn add_allocates_sequential_ids_and_names() {
        let mut f = AccountsFile::default();
        let a = add(&mut f, None);
        assert_eq!(a.id, "acct-1");
        assert_eq!(a.name, "Account 1");
        assert_eq!(a.order, 1);
        assert!(a.store_uuid.is_some());
        let b = add(&mut f, Some("  Work  "));
        assert_eq!(b.id, "acct-2");
        assert_eq!(b.name, "Work");
        assert_eq!(b.order, 2);
        assert_eq!(f.next_seq, 3);
    }

    #[test]
    fn add_blank_name_falls_back() {
        let mut f = AccountsFile::default();
        let a = add(&mut f, Some("   "));
        assert_eq!(a.name, "Account 1");
    }

    #[test]
    fn remove_repacks_orders_and_moves_active() {
        let mut f = AccountsFile::default();
        add(&mut f, None);
        add(&mut f, None);
        f.active = Some("acct-2".into());
        let removed = remove(&mut f, "acct-2");
        assert!(removed.is_some());
        assert_eq!(f.accounts.len(), 2);
        assert_eq!(f.active.as_deref(), Some("default"));
        assert!(f.accounts.iter().enumerate().all(|(i, a)| a.order == i as u32));
    }

    #[test]
    fn rename_rejects_blank_and_unknown() {
        let mut f = AccountsFile::default();
        assert!(rename(&mut f, "default", "Home"));
        assert!(!rename(&mut f, "default", "  "));
        assert!(!rename(&mut f, "nope", "X"));
    }

    #[test]
    fn gen_uuid_is_non_nil_and_v4_shaped() {
        for _ in 0..1000 {
            let u = gen_store_uuid();
            assert_ne!(u, [0u8; 16]);
            assert_eq!(u[6] & 0xF0, 0x40);
            assert_eq!(u[8] & 0xC0, 0x80);
        }
    }

    #[test]
    fn window_label_roundtrips() {
        assert_eq!(window_label("acct-3"), "wa-acct-3");
        assert_eq!(id_from_label("wa-acct-3"), Some("acct-3"));
        assert_eq!(id_from_label("main"), None);
    }
}