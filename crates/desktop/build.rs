fn main() {
    // Listing the commands makes them off by default: capabilities/ allows them for the
    // settings window only, never for the window showing the board's web page.
    let commands = tauri_build::AppManifest::new().commands(&[
        "load_settings",
        "save_settings",
        "show_settings_file",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("tauri build script");
}
