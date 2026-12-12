use crate::files::{self, Encoding, Ending};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const CURRENT: &str = "session-v2.json";
const BACKUP: &str = "session-v2.backup.json";
const MAX_SESSION: u64 = 100 * 1024 * 1024;

// Retain the original PascalCase property names to import WPF sessions.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Tab {
    file_path: Option<PathBuf>,
    file_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    is_modified: bool,
    caret_offset: usize,
    scroll_offset_x: f64,
    scroll_offset_y: f64,
    font_size: f64,
    language: String,
    auto_detect_language: bool,
    encoding_name: Encoding,
    line_ending: Ending,
    file_size: u64,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Session {
    tabs: Vec<Tab>,
    active_tab_index: i32,
    pub window_left: Option<f64>,
    pub window_top: Option<f64>,
    pub window_width: f64,
    pub window_height: f64,
    pub is_maximized: bool,
    pub always_on_top: bool,
    theme: Theme,
    word_wrap: bool,
    show_white_space: bool,
    show_end_of_line: bool,
    show_line_numbers: bool,
    show_indent_guide: bool,
    show_minimap: bool,
    show_sidebar: bool,
    recent: Vec<PathBuf>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            tabs: vec![],
            active_tab_index: 0,
            window_left: None,
            window_top: None,
            window_width: 1200.0,
            window_height: 750.0,
            is_maximized: false,
            always_on_top: false,
            theme: Theme::default(),
            word_wrap: false,
            show_white_space: false,
            show_end_of_line: false,
            show_line_numbers: true,
            show_indent_guide: true,
            show_minimap: false,
            show_sidebar: false,
            recent: vec![],
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    ensure!(
        fs::metadata(path)?.len() <= MAX_SESSION,
        "Session exceeds 100 MB."
    );
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn load(dir: &Path) -> (Session, Vec<String>) {
    let mut warnings = Vec::new();
    let mut session = Session::default();
    for name in [CURRENT, BACKUP, "session.json", "session.backup.json"] {
        let path = dir.join(name);
        if !path.exists() {
            continue;
        }
        match read_json::<Session>(&path) {
            Ok(data) => {
                session = data;
                if !name.starts_with("session-v2") {
                    session.recent = read_json(&dir.join("recent_files.json")).unwrap_or_default();
                    for tab in &mut session.tabs {
                        // WPF used the JS grammar even for TS/TSX files.
                        if tab.language == "JavaScript / TypeScript" {
                            tab.auto_detect_language = true;
                        }
                    }
                }
                break;
            }
            Err(err) => warnings.push(format!("Could not read {name}. {err}")),
        }
    }
    session.recent.truncate(15);
    let active = session.active_tab_index.max(0) as usize;
    let mut tabs = Vec::new();
    for (index, mut tab) in session.tabs.into_iter().enumerate() {
        if index == active {
            session.active_tab_index = tabs.len() as i32;
        }
        if let Some(path) = &tab.file_path {
            if tab.content.is_none() {
                match files::read(path) {
                    Ok(doc) => {
                        tab.file_size = doc.file_size;
                        tab.file_name = doc.file_name;
                        tab.content = Some(doc.content);
                        tab.encoding_name = doc.encoding_name;
                        tab.line_ending = doc.line_ending;
                        tab.is_modified = false;
                    }
                    Err(err) => {
                        warnings.push(format!("Could not restore {}. {err}", path.display()));
                        continue;
                    }
                }
            } else if !path.is_file() {
                // A recovered draft must survive even if the original was moved.
                tab.file_path = None;
                tab.is_modified = true;
            }
        }
        if tab.font_size == 0.0 {
            tab.font_size = 14.0;
        }
        tabs.push(tab);
    }
    session.tabs = tabs;
    (session, warnings)
}

pub fn save(dir: &Path, session: &Session) -> Result<()> {
    fs::create_dir_all(dir)?;
    for tab in &session.tabs {
        ensure!(
            !(tab.is_modified || tab.file_path.is_none()) || tab.content.is_some(),
            "Missing unsaved text for {}.",
            tab.file_name
        );
    }
    let data = serde_json::to_vec(session)?;
    ensure!(
        data.len() as u64 <= MAX_SESSION,
        "The session exceeds 100 MB. Save large drafts to disk before exiting."
    );
    let path = dir.join(CURRENT);
    if path.exists() && read_json::<Session>(&path).is_ok() {
        files::atomic_write(&dir.join(BACKUP), &fs::read(&path)?)?;
    }
    files::atomic_write(&path, &data).context("Could not save this session")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_wpf_session_without_writing_legacy_files() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("session.json");
        let json = r#"{"Tabs":[{"FilePath":"gone.rs","FileName":"gone.rs","Content":"draft","IsModified":true,
            "EncodingName":"UCS-2 LE BOM","LineEnding":"Unix (LF)","CaretOffset":3}],"WordWrap":true}"#;
        fs::write(&legacy, json).unwrap();
        fs::write(dir.path().join("recent_files.json"), r#"["one.rs"]"#).unwrap();
        let (session, warnings) = load(dir.path());
        assert!(warnings.is_empty());
        assert!(session.word_wrap && session.show_line_numbers);
        assert_eq!(session.recent.len(), 1);
        assert_eq!(session.tabs[0].encoding_name, Encoding::Utf16Le);
        assert_eq!(session.tabs[0].line_ending, Ending::Lf);
        assert_eq!(session.tabs[0].caret_offset, 3);
        assert!(session.tabs[0].file_path.is_none());
        save(dir.path(), &session).unwrap();
        assert_eq!(fs::read_to_string(legacy).unwrap(), json);
        assert_eq!(load(dir.path()).0.tabs[0].content.as_deref(), Some("draft"));
    }

    #[test]
    fn recovers_backup_and_refreshes_clean_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("main.rs");
        fs::write(&path, "first").unwrap();
        let session = Session {
            theme: Theme::Light,
            tabs: vec![Tab {
                file_path: Some(path.clone()),
                ..Default::default()
            }],
            ..Default::default()
        };
        save(dir.path(), &session).unwrap();
        save(dir.path(), &session).unwrap();
        fs::write(dir.path().join(CURRENT), "{").unwrap();
        fs::write(path, "second").unwrap();
        let (recovered, warnings) = load(dir.path());
        assert_eq!(warnings.len(), 1);
        assert!(matches!(recovered.theme, Theme::Light));
        assert_eq!(recovered.tabs[0].content.as_deref(), Some("second"));
    }
}
