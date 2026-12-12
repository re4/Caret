fn main() {
    for path in ["../App.ico", "app.manifest", "wizard.rc"] {
        println!("cargo:rerun-if-changed={path}");
    }
    tauri_winres::WindowsResource::new()
        .set("ProductName", "Caret Setup")
        .set("FileDescription", "Caret Setup")
        .set("CompanyName", "Caret")
        .set_icon("../App.ico")
        .set_manifest_file("app.manifest")
        .append_rc_content(include_str!("wizard.rc"))
        // Only the interactive setup and uninstaller require elevation.
        .compile_for(&["CaretSetup"])
        .expect("Failed to compile Windows setup resources");
}
