fn main() {
    if std::env::var_os("CARGO_FEATURE_PAYLOAD").is_none() {
        return;
    }
    println!("cargo:rerun-if-env-changed=APPZERO_MSI_DIR");
    let dir =
        std::path::PathBuf::from(std::env::var_os("APPZERO_MSI_DIR").expect("Use tools/build-installer.ps1"));
    for file in ["AppZero.msi", "payload.json"] {
        println!("cargo:rerun-if-changed={}", dir.join(file).display());
    }
    let commands = &["read_setup", "inspect_folder", "choose_folder", "apply_setup", "start_installed"];
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(commands)),
    )
    .expect("Build setup resources");
}
