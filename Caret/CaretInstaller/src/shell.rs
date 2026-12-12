use anyhow::{Context, Result};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
    ptr,
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::*,
        UI::Shell::*,
    },
    core::{GUID, HSTRING, Interface, PWSTR, w},
};

pub fn with_com<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let result = work();
    unsafe { CoUninitialize() };
    result
}

// Both SHGetKnownFolderPath and IShellItem::GetDisplayName allocate with COM.
fn take_path(path: PWSTR) -> PathBuf {
    unsafe {
        let result = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        result.into()
    }
}

pub fn known(id: &GUID) -> Result<PathBuf> {
    Ok(take_path(unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?
    }))
}

pub fn default_folder() -> Result<PathBuf> {
    Ok(known(&FOLDERID_ProgramFiles)?.join("Caret"))
}

pub fn browse(owner: HWND, current: &Path) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(w!("Choose where to install Caret"))?;
        if let Some(parent) = current.parent().filter(|p| p.is_dir()) {
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(parent.as_os_str()), None)?;
            dialog.SetFolder(&item)?;
        }
        if let Err(err) = dialog.Show(Some(owner)) {
            if err.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None); // The user cancelled the picker.
            }
            return Err(err.into());
        }
        let path = take_path(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?);
        Ok(Some(
            if path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("Caret"))
            {
                path
            } else {
                path.join("Caret")
            },
        ))
    }
}

pub fn shortcut(path: &Path, dir: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(dir.join("Caret.exe").as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        link.SetDescription(w!("Caret"))?;
        link.SetIconLocation(&HSTRING::from(dir.join("App.ico").as_os_str()), 0)?;
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(path.as_os_str()), false)?;
    }
    Ok(())
}

pub fn target(path: &Path) -> Result<PathBuf> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
        let mut buffer = [0u16; 1024];
        link.GetPath(&mut buffer, ptr::null_mut(), 0)?;
        let len = buffer
            .iter()
            .position(|&c| c == 0)
            .context("Invalid shortcut target")?;
        Ok(OsString::from_wide(&buffer[..len]).into())
    }
}

pub fn refresh() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

pub fn launch(dir: &Path) -> Result<()> {
    // Ask the interactive Explorer shell to open the editor. Launching it as
    // a direct child of setup would inherit the administrator token.
    Command::new(known(&FOLDERID_Windows)?.join("explorer.exe"))
        .arg(dir.join("Caret.exe"))
        .spawn()?;
    Ok(())
}
