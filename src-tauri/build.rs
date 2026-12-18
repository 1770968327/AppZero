fn main() {
    println!("cargo:rerun-if-env-changed=APPZERO_TRACE_SHA256");
    println!("cargo:rerun-if-env-changed=APPZERO_TRACE_SIZE");
    let manifest = tauri_build::AppManifest::new().commands(&["request", "cancel_task", "set_exit_guard"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("Tauri build");
}
