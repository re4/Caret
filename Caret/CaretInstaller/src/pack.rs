use anyhow::{Context, Result, ensure};
use caret_installer::{
    VERSION,
    payload::{EDITOR, Payload, RCDATA, UNINSTALLER},
    wide,
};
use flate2::{Compression, write::GzEncoder};
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
};
use windows_sys::Win32::System::LibraryLoader::{
    BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
};

fn gzip(exe: &[u8]) -> Result<Vec<u8>> {
    ensure!(exe.starts_with(b"MZ"), "Expected a Windows executable");
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(exe)?;
    Ok(encoder.finish()?)
}

fn main() -> Result<()> {
    let output = PathBuf::from(
        env::args_os()
            .nth(1)
            .context("Specify an output directory")?,
    );
    fs::create_dir_all(&output)?;
    let output = dunce::canonicalize(output)?;
    let target = env::current_exe()?;
    let editor = fs::read(target.with_file_name("Caret.exe")).context("Build Caret first")?;
    let template =
        fs::read(target.with_file_name("CaretSetup.exe")).context("Build CaretSetup first")?;
    let resources = [(EDITOR, gzip(&editor)?), (UNINSTALLER, gzip(&template)?)];
    let staging = tempfile::Builder::new()
        .suffix(".exe")
        .tempfile_in(&output)?
        .into_temp_path();
    fs::write(&staging, &template)?;

    // Update a fresh copy. A failed build leaves the last published EXE intact.
    unsafe {
        let handle = BeginUpdateResourceW(wide(&staging).as_ptr(), 0);
        if handle.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        for (id, data) in &resources {
            if UpdateResourceW(
                handle,
                RCDATA,
                *id as _,
                0,
                data.as_ptr().cast(),
                data.len() as u32,
            ) == 0
            {
                let error = io::Error::last_os_error();
                EndUpdateResourceW(handle, 1);
                return Err(error.into());
            }
        }
        if EndUpdateResourceW(handle, 0) == 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    let payload = Payload::from_file(&staging)?;
    ensure!(
        payload.editor == editor && payload.uninstaller == template,
        "Payload verification failed"
    );
    let destination = output.join(format!("Caret_Setup_{VERSION}.exe"));
    staging.persist(&destination)?;
    println!(
        "Verified editor and uninstaller in {}",
        destination.display()
    );
    Ok(())
}
