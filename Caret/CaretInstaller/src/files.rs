use crate::wide;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
    ptr,
};
use tempfile::{Builder, NamedTempFile, TempPath};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW,
};

pub fn validate_folder(dir: &Path) -> Result<()> {
    let mut parts = dir.components();
    ensure!(
        matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
            && matches!(parts.next(), Some(Component::RootDir))
            && dir.file_name().is_some(),
        "Choose an absolute folder on a local drive, such as C:\\Program Files\\Caret."
    );
    for part in parts {
        let Component::Normal(name) = part else {
            bail!("Choose a folder without '..'.");
        };
        let name = name.to_string_lossy();
        ensure!(
            !name.ends_with([' ', '.']) && !name.contains([':', '*', '?', '"', '<', '>', '|']),
            "The install folder contains an invalid name."
        );
    }
    for parent in dir.ancestors() {
        if let Some(meta) = metadata(parent)? {
            ensure!(meta.is_dir(), "{} is not a directory.", parent.display());
        }
    }
    Ok(())
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) => {
            ensure!(
                meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                "Choose a folder without symbolic links or junctions. Check {}.",
                path.display()
            );
            Ok(Some(meta))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

pub fn check_editor(path: &Path) -> Result<()> {
    if metadata(path)?.is_some() {
        OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(path)
            .context("Close Caret before continuing and make sure the editor is writable.")?;
    }
    Ok(())
}

// Keep the original on the same volume until the registry transaction commits.
// Only individual files are moved, never a directory or its contents.
struct Change {
    path: PathBuf,
    original: Option<TempPath>,
    written: bool,
}

#[derive(Default)]
pub struct Changes {
    entries: Vec<Change>,
    created_folder: Option<PathBuf>,
}

impl Changes {
    pub fn create_folder(&mut self, dir: &Path) -> Result<()> {
        if !dir.try_exists()? {
            fs::create_dir_all(dir)?;
            self.created_folder = Some(dir.to_owned());
        }
        Ok(())
    }

    fn stage(&mut self, path: &Path, replace: bool) -> Result<&mut Change> {
        let original = if let Some(meta) = metadata(path)? {
            ensure!(
                replace && meta.is_file() && !meta.permissions().readonly(),
                "Cannot replace {}. Choose a different install folder.",
                path.display()
            );
            let backup = NamedTempFile::new_in(path.parent().context("Missing parent folder")?)?
                .into_temp_path();
            fs::rename(path, &backup).with_context(|| format!("Cannot move {}", path.display()))?;
            Some(backup)
        } else {
            None
        };
        self.entries.push(Change {
            path: path.to_owned(),
            original,
            written: false,
        });
        Ok(self.entries.last_mut().unwrap())
    }

    pub fn write(&mut self, path: &Path, data: &[u8], replace: bool) -> Result<()> {
        let mut file = NamedTempFile::new_in(path.parent().context("Missing install folder")?)?;
        file.write_all(data)?;
        file.as_file().sync_all()?;
        let change = self.stage(path, replace)?;
        file.persist_noclobber(path)?;
        change.written = true;
        Ok(())
    }

    pub fn shortcut(&mut self, path: &Path, dir: &Path, enable: bool) -> Result<()> {
        let exists = metadata(path)?.is_some();
        if exists && !crate::shell::target(path).is_ok_and(|p| same(&p, &dir.join("Caret.exe"))) {
            ensure!(!enable, "Another shortcut already uses {}.", path.display());
            return Ok(());
        }
        if enable {
            let temp = Builder::new()
                .suffix(".lnk")
                .tempfile_in(path.parent().context("Missing shortcut folder")?)?
                .into_temp_path();
            crate::shell::shortcut(&temp, dir)?;
            let change = self.stage(path, exists)?;
            temp.persist_noclobber(path)?;
            change.written = true;
        } else if exists {
            self.remove(path)?;
        }
        Ok(())
    }

    pub fn remove(&mut self, path: &Path) -> Result<()> {
        self.stage(path, true)?;
        Ok(())
    }

    pub fn remove_uninstaller(&mut self, path: &Path) -> Result<()> {
        if !same(path, &std::env::current_exe()?) {
            return self.remove(path);
        }
        // Windows locks the running image. Give it a unique name outside
        // Caret's directory so reboot cleanup can never remove a reinstall.
        let parent = path
            .parent()
            .and_then(Path::parent)
            .context("Invalid install folder")?;
        let old = Builder::new()
            .prefix("Caret-uninstall-")
            .tempfile_in(parent)?
            .into_temp_path();
        fs::rename(path, &old)?;
        self.entries.push(Change {
            path: path.to_owned(),
            original: Some(old),
            written: false,
        });
        let old = self.entries.last().unwrap().original.as_ref().unwrap();
        if unsafe { MoveFileExW(wide(old).as_ptr(), ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) } == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }

    pub fn commit(mut self) {
        self.entries.clear();
        self.created_folder = None;
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        for change in self.entries.drain(..).rev() {
            if change.written {
                let _ = fs::remove_file(&change.path);
            }
            if let Some(original) = change.original
                && fs::rename(&original, &change.path).is_err()
            {
                // Preserve the original for recovery even if rollback failed.
                let _ = original.keep();
            }
        }
        if let Some(dir) = &self.created_folder {
            let _ = fs::remove_dir(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_destinations() {
        for path in [
            r"C:\",
            r"C:relative",
            r"\\server\share\Caret",
            r"\\.\nul",
            r"C:\target\..\other",
            r"C:\a:b",
            r"C:\folder.",
        ] {
            assert!(validate_folder(Path::new(path)).is_err(), "{path}");
        }
    }

    #[test]
    fn rollback_restores_only_staged_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let app = dir.path().join("Caret.exe");
        let unrelated = dir.path().join("notes.txt");
        let icon = dir.path().join("App.ico");
        fs::write(&app, "old")?;
        fs::write(&unrelated, "mine")?;
        {
            let mut changes = Changes::default();
            assert!(changes.write(&app, b"unexpected", false).is_err());
            changes.write(&app, b"new", true)?;
            changes.write(&icon, b"icon", false)?;
            assert_eq!(fs::read(&app)?, b"new");
        }
        assert_eq!(fs::read(app)?, b"old");
        assert_eq!(fs::read(unrelated)?, b"mine");
        assert!(!icon.exists());
        Ok(())
    }
}
