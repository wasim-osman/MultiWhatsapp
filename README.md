# MultiWhatsapp

A lightweight macOS desktop client for WhatsApp Web, built with Rust + Tauri v2 —
an alternative to [whatRust](https://github.com/karem505/whatRust) whose headline
feature is **native multi-account support**:

- **Add as many WhatsApp accounts as you want.** Each account is its own
  `WKWebsiteDataStore` (a persisted v4 UUID identifier, macOS 14+), so every
  account keeps its own cookies, localStorage and IndexedDB — a truly separate
  space. The first (`default`) account uses the shared default store, so an
  existing login carries over.
- **Switch on the fly.** Accounts are stacked child webviews inside one window;
  switching shows one and hides the rest — no reload, no new window. Hidden
  accounts keep running (`background_throttling: Throttle`), so WhatsApp's
  socket stays alive and switching back is instant.
- **Unread badges** are read from each page's document title (`(N) WhatsApp`)
  every few seconds and shown on the account bar — works for hidden accounts
  too, with no DOM scraping.
- **Cmd/Ctrl+1..9** jumps to the Nth account, like browser tabs (works inside
  the WhatsApp page as well as the shell bar).
- Click the active tab (or right-click any tab) to **rename** or **remove**
  (removal wipes that account's session data).

## Layout

```
src/index.html            placeholder only — never shown
src-tauri/
  src/accounts.rs         accounts.json persistence + pure, tested mutations
  src/views.rs            per-account child webviews, data-store isolation, layout
  src/commands.rs         IPC: app_state / add / switch / rename / remove / report_title
  src/lib.rs              app setup: one window, one child webview per account
  resources/bar.js        the account bar injected into every WhatsApp page
  capabilities/           ACL for the remote WhatsApp pages
  Info.plist              mic/camera usage strings (WhatsApp calls)
```

The main window is a plain window whose content is entirely child webviews —
one per account, each filling it. Every page injects its own account bar
(`resources/bar.js`): account pills with unread badges, add/rename/remove,
in-page dialogs, the Cmd/Ctrl+1..9 shortcut and the unread title reporter.
Switching shows one page and hides the rest; hidden pages keep running
(`background_throttling: Throttle`), so both accounts stay logged in and
connected in their own persistent web data stores.

Accounts live in `~/Library/Application Support/com.multiwhatsapp.desktop/accounts.json`.

## First run

Each account's data store asks macOS for keychain access once ("MultiWhatsapp
WebCrypto Master Key" — WhatsApp Web uses WebCrypto to bind the session).
Enter your login password and choose **Always Allow**; it happens once per
account. Until then the QR code stays in its loading state.

## Build

```bash
npm install
npx tauri build        # produces .app + .dmg
```

Output: `src-tauri/target/release/bundle/macos/MultiWhatsapp.app` and
`src-tauri/target/release/bundle/dmg/MultiWhatsapp_0.1.0_aarch64.dmg`.

## Notes

- macOS 14+ required (per-account `WKWebsiteDataStore` identifiers).
- WhatsApp Web runs with a Safari user agent so voice/video calls use the
  WebRTC path WebKit can actually run.
- OS-level notification banners are left to WhatsApp Web itself (in-app badges
  and alert tones work); no native notification bridge is bundled.
- Downloads land in `~/Downloads` with a timestamp prefix.

## Credits

Architecture and the macOS isolation/throttling techniques were reverse
engineered from whatRust 0.7.1 (the shipped `whatRust.app` binary, analyzed
with [REA](https://github.com/morluto/rea)) and its open-source successor
codebase. whatRust is MIT-licensed by Abo-Elmakarem Shohoud.