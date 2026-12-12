fn main() {
    tauri_build::build();
    // Tauri links Common Controls v6 to binaries only. Its hidden WebView2 smoke
    // example needs the same manifest for TaskDialogIndirect on Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!(
            "cargo:rustc-link-arg-examples={}/resource.lib",
            std::env::var("OUT_DIR").unwrap()
        );
    }
}
