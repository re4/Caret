fn main() {
    for source in [
        "ui",
        "build.mjs",
        "tsconfig.json",
        "package.json",
        "package-lock.json",
        "App.ico",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }
    assert!(
        std::path::Path::new("node_modules/monaco-editor").is_dir(),
        "Install the editor dependencies with npm ci --prefix Caret from the repository root."
    );
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let status = std::process::Command::new(npm)
        .args(["run", "build"])
        .status()
        .expect("Node.js and npm are required to build Caret");
    assert!(status.success(), "Could not build the editor UI");
    tauri_build::build()
}
