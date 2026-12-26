fn main() {
    // Only these commands exist, and the capability file has to allow each of them.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
        "engine",
        "opened_files",
        "open_media",
        "unsaved",
    ])))
    .expect("the configuration of the app");
}
