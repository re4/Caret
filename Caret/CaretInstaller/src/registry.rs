use crate::{VERSION, files};
use anyhow::{Context, Result, ensure};
use std::{
    io,
    path::{Path, PathBuf},
};
use winreg::{RegKey, transaction::Transaction};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Caret";
const BACKGROUND: &str = r"SOFTWARE\Classes\Directory\Background\shell\Caret";
const MENUS: [(&str, &str, &str); 2] = [
    (r"SOFTWARE\Classes\*\shell\Caret", "Edit with Caret", "%1"),
    (BACKGROUND, "Open Caret", "%V"),
];

pub fn installed(root: &RegKey) -> Result<Option<PathBuf>> {
    let key = match root.open_subkey(UNINSTALL) {
        Ok(key) => key,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    let dir = PathBuf::from(
        key.get_value::<String, _>("InstallLocation")
            .context("The existing Caret registration has no install folder.")?,
    );
    files::validate_folder(&dir)?;
    let command: String = key.get_value("UninstallString")?;
    ensure!(
        command.eq_ignore_ascii_case(&uninstall_command(&dir)),
        "The uninstall entry doesn't match the registered Caret folder."
    );
    Ok(Some(dir))
}

fn uninstall_command(dir: &Path) -> String {
    format!(r#""{}" /uninstall"#, dir.join("uninstall.exe").display())
}

pub fn menu_enabled(root: &RegKey) -> bool {
    root.open_subkey(MENUS[0].0).is_ok()
}

fn delete(root: &RegKey, path: &str, tx: &Transaction) -> Result<()> {
    match root.delete_subkey_transacted(path, tx) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => Ok(result?),
    }
}

pub fn menus(root: &RegKey, tx: &Transaction, dir: &Path, enable: bool) -> Result<()> {
    let icon = format!(r#""{}""#, dir.join("App.ico").display());
    let executable = format!(r#""{}""#, dir.join("Caret.exe").display());
    for (key, label, arg) in MENUS {
        let command = format!(r#"{executable} "{arg}""#);
        let subkey = format!(r"{key}\command");
        if let Ok(existing) = root.open_subkey(&subkey) {
            let previous: String = existing.get_value("")?;
            // Caret 1.2.0 registered this exact path without "%V" on folder backgrounds.
            let legacy = key == BACKGROUND && previous.eq_ignore_ascii_case(&executable);
            if !legacy && !previous.eq_ignore_ascii_case(&command) {
                ensure!(
                    !enable,
                    "Another application owns the Explorer command at {key}."
                );
                continue;
            }
        } else if !enable {
            continue;
        }
        if enable {
            let (entry, _) = root.create_subkey_transacted(key, tx)?;
            entry.set_value("", &label)?;
            entry.set_value("Icon", &icon)?;
            root.create_subkey_transacted(&subkey, tx)?
                .0
                .set_value("", &command)?;
        } else {
            delete(root, &subkey, tx)?;
            delete(root, key, tx)?;
        }
    }
    Ok(())
}

pub fn register(root: &RegKey, tx: &Transaction, dir: &Path, size: usize) -> Result<()> {
    let (key, _) = root.create_subkey_transacted(UNINSTALL, tx)?;
    let command = uninstall_command(dir);
    key.set_value("DisplayName", &"Caret")?;
    key.set_value("DisplayVersion", &VERSION)?;
    key.set_value("Publisher", &"Caret")?;
    key.set_value("InstallLocation", &dir.as_os_str())?;
    key.set_value("DisplayIcon", &dir.join("App.ico").as_os_str())?;
    key.set_value("UninstallString", &command)?;
    key.set_value("QuietUninstallString", &format!("{command} /quiet"))?;
    key.set_value("EstimatedSize", &(size.div_ceil(1024) as u32))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    Ok(())
}

pub fn unregister(root: &RegKey, tx: &Transaction) -> Result<()> {
    delete(root, UNINSTALL, tx)
}
