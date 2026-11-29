fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "player_open",
            "player_bounds",
            "player_close",
            "player_event",
        ]),
    ))
    .expect("failed to run tauri-build");
}
