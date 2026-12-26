fn main() {
    // App permission manifest: every command below gets `allow-<command>` /
    // `deny-<command>` ACL entries. `capabilities/whatsapp-pages.json` grants
    // exactly these commands to the remote WhatsApp Web origin, where the
    // injected account bar (resources/bar.js) calls them.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "app_state",
            "add_account",
            "switch_account",
            "switch_index",
            "rename_account",
            "remove_account",
            "report_title",
        ]),
    ))
    .expect("task failed");
}