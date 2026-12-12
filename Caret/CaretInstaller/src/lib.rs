mod files;
pub mod payload;
mod registry;
pub mod shell;
pub mod wizard;

use anyhow::{Context, Result, ensure};
use files::Changes;
use payload::Payload;
use std::{
    ffi::OsStr,
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_PublicDesktop};
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE, transaction::Transaction};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const ICON: &[u8] = include_bytes!("../../App.ico");

pub fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain([0]).collect()
}

#[derive(Clone, Debug)]
pub struct Options {
    pub dir: PathBuf,
    pub desktop: bool,
    pub menu: bool,
}

pub struct Installation {
    registry: RegKey,
    start: PathBuf,
    desktop: PathBuf,
}

impl Installation {
    pub fn machine() -> Result<Self> {
        Ok(Self {
            registry: RegKey::predef(HKEY_LOCAL_MACHINE),
            start: shell::known(&FOLDERID_CommonPrograms)?.join("Caret.lnk"),
            desktop: shell::known(&FOLDERID_PublicDesktop)?.join("Caret.lnk"),
        })
    }

    pub fn existing(&self) -> Result<Option<Options>> {
        Ok(registry::installed(&self.registry)?.map(|dir| Options {
            dir,
            desktop: self.desktop.is_file(),
            menu: registry::menu_enabled(&self.registry),
        }))
    }

    pub fn install(
        &self,
        options: &Options,
        data: &Payload,
        progress: impl Fn(u32, &'static str),
    ) -> Result<()> {
        let dir = &options.dir;
        files::validate_folder(dir)?;
        let current = registry::installed(&self.registry)?;
        if let Some(path) = &current {
            ensure!(
                files::same(path, dir),
                "Caret is already installed in {}. Uninstall it before changing folders.",
                path.display()
            );
        }
        files::check_editor(&dir.join("Caret.exe"))?;
        let tx = Transaction::new()?;
        let mut files = Changes::default();
        progress(20, "Installing the editor");
        files.create_folder(dir)?;
        files.write(&dir.join("Caret.exe"), &data.editor, current.is_some())?;
        files.write(&dir.join("App.ico"), ICON, current.is_some())?;
        files.write(
            &dir.join("uninstall.exe"),
            &data.uninstaller,
            current.is_some(),
        )?;
        progress(55, "Creating shortcuts");
        files.shortcut(&self.start, dir, true)?;
        files.shortcut(&self.desktop, dir, options.desktop)?;
        progress(75, "Updating File Explorer");
        registry::menus(&self.registry, &tx, dir, options.menu)?;
        progress(90, "Registering Caret in Installed Apps");
        let size = data.editor.len() + ICON.len() + data.uninstaller.len();
        registry::register(&self.registry, &tx, dir, size)?;
        tx.commit()?;
        files.commit();
        progress(100, "Installation complete");
        Ok(())
    }

    pub fn uninstall(&self, dir: &Path, progress: impl Fn(u32, &'static str)) -> Result<()> {
        let installed = registry::installed(&self.registry)?.context("Caret is not installed.")?;
        ensure!(
            files::same(&installed, dir),
            "The installation folder has changed. Reopen setup."
        );
        files::check_editor(&dir.join("Caret.exe"))?;
        let tx = Transaction::new()?;
        let mut files = Changes::default();
        progress(20, "Removing File Explorer actions");
        registry::menus(&self.registry, &tx, dir, false)?;
        progress(40, "Removing shortcuts");
        files.shortcut(&self.start, dir, false)?;
        files.shortcut(&self.desktop, dir, false)?;
        progress(70, "Removing Caret files");
        files.remove(&dir.join("Caret.exe"))?;
        files.remove(&dir.join("App.ico"))?;
        registry::unregister(&self.registry, &tx)?;
        files.remove_uninstaller(&dir.join("uninstall.exe"))?;
        tx.commit()?;
        files.commit();
        // Never walk or delete a folder tree. Other files stay in place.
        let _ = fs::remove_dir(dir);
        progress(100, "Uninstall complete");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::enums::HKEY_CURRENT_USER;

    #[test]
    #[ignore = "uses a temporary HKCU subkey and shortcuts in a temporary folder"]
    fn isolated_install_upgrade_and_uninstall() -> Result<()> {
        let temp = tempfile::Builder::new().prefix("Caret-test-").tempdir()?;
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let name = Path::new("Software").join(temp.path().file_name().unwrap());
        let (registry, disposition) = root.create_subkey(&name)?;
        assert_eq!(disposition, winreg::enums::REG_CREATED_NEW_KEY);
        let dest = temp.path().join("Test folder & Éditeur");
        let app = Installation {
            registry,
            start: temp.path().join("start.lnk"),
            desktop: temp.path().join("desktop.lnk"),
        };
        let result = shell::with_com(|| {
            let mut options = Options {
                dir: dest.clone(),
                desktop: true,
                menu: true,
            };
            let mut data = Payload {
                editor: b"MZeditor".to_vec(),
                uninstaller: b"MZuninstall".to_vec(),
            };
            let exe = dest.join("Caret.exe");
            let noop = |_, _: &'static str| {};
            assert!(app.uninstall(&dest, noop).is_err());
            app.install(&options, &data, noop)?;
            assert_eq!(fs::read(&exe)?, data.editor);
            assert!(files::same(&shell::target(&app.start)?, &exe));
            assert!(files::same(&shell::target(&app.desktop)?, &exe));
            assert!(app.existing()?.unwrap().menu);
            let key = app
                .registry
                .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Caret")?;
            assert_eq!(key.get_value::<String, _>("DisplayVersion")?, VERSION);
            assert_eq!(
                key.get_value::<String, _>("QuietUninstallString")?,
                format!(r#""{}\uninstall.exe" /uninstall /quiet"#, dest.display())
            );
            drop(key);
            let file_command = r"SOFTWARE\Classes\*\shell\Caret\command";
            let menu = app.registry.open_subkey(file_command)?;
            assert_eq!(
                menu.get_value::<String, _>("")?,
                format!(r#""{}" "%1""#, exe.display())
            );
            drop(menu);

            // The released 1.2.0 installer opened Caret without passing the folder.
            let background = r"SOFTWARE\Classes\Directory\Background\shell\Caret";
            let folder_command = format!(r"{background}\command");
            let set_folder_command = |value: &str| -> Result<()> {
                let (key, _) = app.registry.create_subkey(&folder_command)?;
                key.set_value("", &value)?;
                Ok(())
            };
            let folder_value = || -> Result<String> {
                Ok(app.registry.open_subkey(&folder_command)?.get_value("")?)
            };
            let legacy = format!(r#""{}""#, exe.display());
            set_folder_command(&legacy)?;
            app.install(&options, &data, noop)?;
            assert_eq!(folder_value()?, format!(r#"{legacy} "%V""#));

            // Neither a different executable nor a custom command is ours.
            for other in [
                r#""C:\Elsewhere\Caret.exe""#.to_owned(),
                format!("{legacy} --custom"),
            ] {
                set_folder_command(&other)?;
                assert!(app.install(&options, &data, noop).is_err());
                assert_eq!(folder_value()?, other);
            }
            // The file action always required "%1", even in 1.2.0.
            set_folder_command(&legacy)?;
            let (file, _) = app.registry.create_subkey(file_command)?;
            file.set_value("", &legacy)?;
            assert!(app.install(&options, &data, noop).is_err());
            assert_eq!(file.get_value::<String, _>("")?, legacy);
            file.set_value("", &format!(r#"{legacy} "%1""#))?;
            drop(file);
            fs::write(dest.join("my file.txt"), b"keep")?;
            options.desktop = false;
            options.menu = false;
            // A late failure must restore the original editor and both links.
            let conflict = r"SOFTWARE\Classes\Directory\Background\shell\Caret\foreign";
            app.registry.create_subkey(conflict)?;
            let before = data.editor.clone();
            data.editor = b"MZupdated".to_vec();
            assert!(app.install(&options, &data, noop).is_err());
            assert_eq!(fs::read(&exe)?, before);
            assert!(app.desktop.exists() && app.start.exists());
            assert!(app.existing()?.unwrap().menu);
            assert_eq!(folder_value()?, legacy);
            app.registry.delete_subkey(conflict)?;
            app.install(&options, &data, noop)?;
            assert_eq!(fs::read(&exe)?, data.editor);
            assert!(!app.desktop.exists());
            assert!(!app.existing()?.unwrap().menu);
            assert_eq!(
                app.registry.open_subkey(background).unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            );
            assert!(app.uninstall(temp.path(), noop).is_err());
            app.uninstall(&dest, noop)?;
            assert!(app.existing()?.is_none());
            assert!(!app.start.exists());
            assert_eq!(fs::read(dest.join("my file.txt"))?, b"keep");
            assert_eq!(fs::read_dir(&dest)?.count(), 1);
            Ok(())
        });
        drop(app);
        root.delete_subkey_all(&name)?;
        result
    }
}
