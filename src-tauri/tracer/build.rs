fn main() {
    println!("cargo:rerun-if-changed=../icons/icon.ico");
    tauri_winres::WindowsResource::new()
        .set_icon("../icons/icon.ico")
        .set("CompanyName", "AppZero")
        .set("ProductName", "AppZero Trace")
        .set("FileDescription", "AppZero 净空 · 安装跟踪服务")
        .set("OriginalFilename", "AppZeroTrace.exe")
        .compile_for(&["AppZeroTrace"])
        .expect("trace version resource");
}
