#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod files;
mod language;
mod session;

use anyhow::{Context, Result, ensure};
use rfd::FileDialog;
use semver::Version;
use serde::Serialize;
use session::Session;
use std::{
    env,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow};

type CommandResult<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| err.to_string())?
        .map_err(|err| format!("{err:#}"))
}

fn profile(window: &WebviewWindow) -> CommandResult<PathBuf> {
    if let Some(path) = env::var_os("CARET_PROFILE") {
        return Ok(path.into());
    }
    window
        .path()
        .config_dir()
        .map(|dir| dir.join("Caret"))
        .map_err(|err| err.to_string())
}

#[derive(Serialize)]
struct Startup {
    session: Session,
    warnings: Vec<String>,
    version: &'static str,
}

#[tauri::command]
async fn startup(window: WebviewWindow) -> CommandResult<Startup> {
    let dir = profile(&window)?;
    let (session, warnings) = blocking(move || Ok(session::load(&dir))).await?;
    let _ = window.set_size(LogicalSize::new(
        session.window_width.clamp(620.0, 10000.0),
        session.window_height.clamp(400.0, 10000.0),
    ));
    if let (Some(x), Some(y)) = (session.window_left, session.window_top) {
        let pos = PhysicalPosition::new(x as i32, y as i32);
        let visible = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .any(|m| {
                let origin = m.position();
                pos.x >= origin.x
                    && pos.y >= origin.y
                    && pos.x < origin.x + m.size().width as i32 - 100
                    && pos.y < origin.y + m.size().height as i32 - 40
            });
        if visible {
            let _ = window.set_position(pos);
        } else {
            let _ = window.center();
        }
    }
    if session.is_maximized {
        let _ = window.maximize();
    }
    let _ = window.set_always_on_top(session.always_on_top);
    Ok(Startup {
        session,
        warnings,
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
async fn finish(window: WebviewWindow, mut session: Session) -> CommandResult<()> {
    session.is_maximized = window.is_maximized().unwrap_or(false);
    if !session.is_maximized && !window.is_minimized().unwrap_or(false) {
        if let Ok(pos) = window.outer_position() {
            session.window_left = Some(pos.x.into());
            session.window_top = Some(pos.y.into());
        }
        if let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) {
            let size = size.to_logical::<f64>(scale);
            session.window_width = size.width;
            session.window_height = size.height;
        }
    }
    let dir = profile(&window)?;
    blocking(move || session::save(&dir, &session)).await?;
    window.destroy().map_err(|err| err.to_string())
}

#[derive(Default)]
struct Pending(Mutex<Vec<PathBuf>>);

#[tauri::command]
fn take_paths(queue: State<'_, Pending>) -> Vec<PathBuf> {
    std::mem::take(&mut *queue.0.lock().unwrap())
}

#[tauri::command]
async fn pick_files(
    window: WebviewWindow,
    directory: Option<PathBuf>,
) -> CommandResult<Vec<PathBuf>> {
    blocking(move || {
        let mut dialog = FileDialog::new()
            .set_parent(&window)
            .set_title("Open in Caret");
        if let Some(dir) = directory {
            dialog = dialog.set_directory(dir);
        }
        Ok(dialog.pick_files().unwrap_or_default())
    })
    .await
}

#[derive(Serialize)]
#[serde(untagged)]
enum Opened {
    File(files::Document),
    Folder { directory: PathBuf },
}

#[tauri::command]
async fn open_file(path: PathBuf) -> CommandResult<Opened> {
    blocking(move || {
        if path.is_dir() {
            return Ok(Opened::Folder { directory: path });
        }
        files::read(&path)
            .map(Opened::File)
            .with_context(|| format!("Could not open {}", path.display()))
    })
    .await
}

#[tauri::command]
async fn save_file(
    window: WebviewWindow,
    document: files::SaveRequest,
    save_as: bool,
    other_paths: Vec<PathBuf>,
) -> CommandResult<Option<files::Saved>> {
    blocking(move || {
        let path = match &document.file_path {
            Some(path) if !save_as => path.clone(),
            _ => {
                let mut dialog = FileDialog::new()
                    .set_parent(&window)
                    .set_title("Save as")
                    .set_file_name(&document.file_name);
                if let Some(dir) = document.file_path.as_deref().and_then(Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                let Some(path) = dialog.save_file() else {
                    return Ok(None);
                };
                path
            }
        };
        let target = dunce::canonicalize(&path).unwrap_or_else(|_| path.clone());
        ensure!(
            !other_paths.iter().any(|p| p
                .to_string_lossy()
                .eq_ignore_ascii_case(&target.to_string_lossy())),
            "That file is open in another tab."
        );
        files::save(&path, &document)
            .map(Some)
            .with_context(|| format!("Could not save {}", path.display()))
    })
    .await
}

#[tauri::command]
fn reveal_file(path: PathBuf) -> CommandResult<()> {
    if !path.is_file() {
        return Err("This file no longer exists.".into());
    }
    std::process::Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_releases() -> CommandResult<()> {
    open::that("https://github.com/re4/Caret/releases").map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_updates() -> CommandResult<Option<String>> {
    blocking(|| {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        let body = agent
            .get("https://api.github.com/repos/re4/Caret/releases/latest")
            .header("User-Agent", "Caret-UpdateCheck")
            .call()?
            .body_mut()
            .read_to_string()?;
        let release: serde_json::Value = serde_json::from_str(&body)?;
        let latest = Version::parse(
            release["tag_name"]
                .as_str()
                .context("Missing version")?
                .trim_start_matches('v'),
        )?;
        Ok((latest > Version::parse(env!("CARGO_PKG_VERSION"))?).then(|| latest.to_string()))
    })
    .await
}

fn main() {
    let paths = env::args_os().skip(1).map(PathBuf::from).collect();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let queue = app.state::<Pending>();
            let paths = args.into_iter().skip(1).map(|p| Path::new(&cwd).join(p));
            queue.0.lock().unwrap().extend(paths);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
                let _ = window.emit("open-pending", ());
            }
        }))
        .manage(Pending(Mutex::new(paths)))
        .invoke_handler(tauri::generate_handler![
            startup,
            finish,
            take_paths,
            pick_files,
            open_file,
            save_file,
            reveal_file,
            language::detect_language,
            backup::backup,
            check_updates,
            open_releases,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Caret");
}
