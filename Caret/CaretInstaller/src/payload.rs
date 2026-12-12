//! The packer adds two fixed RCDATA entries to the native setup program.
//! The uninstaller is the small original program, without either payload.
use crate::wide;
use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use std::{
    io::{self, Read},
    path::Path,
    ptr, slice,
};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::*,
};

pub const EDITOR: u16 = 201;
pub const UNINSTALLER: u16 = 202;
pub const RCDATA: *const u16 = 10 as _;
const MAX_BYTES: u64 = 256 * 1024 * 1024;

pub struct Payload {
    pub editor: Vec<u8>,
    pub uninstaller: Vec<u8>,
}

impl Payload {
    pub fn current() -> Result<Self> {
        // A null module denotes the current executable.
        Self::read(ptr::null_mut())
    }

    pub fn from_file(file: &Path) -> Result<Self> {
        // Mapping as data lets the packer verify the finished EXE without
        // executing any code or triggering setup's administrator manifest.
        let module = unsafe {
            LoadLibraryExW(
                wide(file).as_ptr(),
                ptr::null_mut(),
                LOAD_LIBRARY_AS_DATAFILE,
            )
        };
        if module.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let data = Self::read(module);
        unsafe { FreeLibrary(module) };
        data
    }

    fn read(module: HMODULE) -> Result<Self> {
        Ok(Self {
            editor: resource(module, EDITOR).context("Could not read the Caret editor payload")?,
            uninstaller: resource(module, UNINSTALLER).context("Could not read the uninstaller")?,
        })
    }
}

fn resource(module: HMODULE, id: u16) -> Result<Vec<u8>> {
    // Windows owns the resource bytes until the module is unmapped. Decode
    // them here so no borrowed slice can escape that lifetime.
    let bytes = unsafe {
        let info = FindResourceW(module, id as _, RCDATA);
        ensure!(
            !info.is_null(),
            "Missing setup resource. Use the versioned installer in Output."
        );
        let len = SizeofResource(module, info);
        let data = LoadResource(module, info);
        ensure!(!data.is_null() && len != 0, "Empty setup resource");
        let ptr = LockResource(data);
        ensure!(!ptr.is_null(), "Cannot access setup resource");
        slice::from_raw_parts(ptr.cast::<u8>(), len as usize)
    };
    decode(bytes)
}

fn decode(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut exe = Vec::new();
    GzDecoder::new(bytes)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut exe)?;
    ensure!(
        exe.starts_with(b"MZ") && exe.len() as u64 <= MAX_BYTES,
        "Invalid executable payload"
    );
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;

    #[test]
    fn checks_the_gzip_trailer_before_installing() {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(b"MZtest").unwrap();
        let mut bytes = encoder.finish().unwrap();
        assert_eq!(decode(&bytes).unwrap(), b"MZtest");
        let crc = bytes.len() - 8;
        bytes[crc] ^= 1;
        assert!(decode(&bytes).is_err());
        assert!(decode(&bytes[..bytes.len() - 2]).is_err());
    }
}
