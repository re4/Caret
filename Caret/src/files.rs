use anyhow::{Context, Result, bail, ensure};
use encoding_rs::WINDOWS_1252;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub enum Encoding {
    #[default]
    #[serde(rename = "UTF-8")]
    Utf8,
    #[serde(rename = "UTF-8 BOM", alias = "UTF-8-BOM")]
    Utf8Bom,
    #[serde(rename = "UTF-16 LE", alias = "UCS-2 LE BOM")]
    Utf16Le,
    #[serde(rename = "UTF-16 BE", alias = "UCS-2 BE BOM")]
    Utf16Be,
    #[serde(rename = "ANSI")]
    Ansi,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub enum Ending {
    #[default]
    #[serde(rename = "CRLF", alias = "Windows (CR LF)")]
    CrLf,
    #[serde(rename = "LF", alias = "Unix (LF)")]
    Lf,
    #[serde(rename = "CR", alias = "Mac (CR)", alias = "Macintosh (CR)")]
    Cr,
}

impl Ending {
    pub fn detect(text: &str) -> Self {
        match text.find(['\r', '\n']).map(|i| &text[i..]) {
            Some(t) if t.starts_with('\n') => Self::Lf,
            Some(t) if !t.starts_with("\r\n") => Self::Cr,
            _ => Self::CrLf,
        }
    }

    pub fn convert(self, text: &str) -> String {
        let lf = text.replace("\r\n", "\n").replace('\r', "\n");
        match self {
            Self::CrLf => lf.replace('\n', "\r\n"),
            Self::Cr => lf.replace('\n', "\r"),
            Self::Lf => lf,
        }
    }
}

pub fn decode(data: &[u8]) -> Result<(String, Encoding)> {
    use Encoding::*;
    let (text, encoding) = match data {
        [0xef, 0xbb, 0xbf, rest @ ..] => (std::str::from_utf8(rest)?.to_owned(), Utf8Bom),
        [0xff, 0xfe, rest @ ..] | [0xfe, 0xff, rest @ ..] => {
            ensure!(rest.len() % 2 == 0, "Incomplete UTF-16 code unit.");
            let le = data[0] == 0xff;
            let units = rest.chunks_exact(2).map(|x| {
                if le {
                    u16::from_le_bytes([x[0], x[1]])
                } else {
                    u16::from_be_bytes([x[0], x[1]])
                }
            });
            let text = char::decode_utf16(units).collect::<Result<String, _>>()?;
            (text, if le { Utf16Le } else { Utf16Be })
        }
        _ => match std::str::from_utf8(data) {
            Ok(text) => (text.to_owned(), Utf8),
            Err(_) => (
                WINDOWS_1252
                    .decode_without_bom_handling(data)
                    .0
                    .into_owned(),
                Ansi,
            ),
        },
    };
    ensure!(!text.contains('\0'), "This appears to be a binary file.");
    Ok((text, encoding))
}

fn encode(text: &str, encoding: Encoding) -> Result<Vec<u8>> {
    use Encoding::*;
    Ok(match encoding {
        Utf8 => text.as_bytes().to_vec(),
        Utf8Bom => [b"\xef\xbb\xbf", text.as_bytes()].concat(),
        Utf16Le | Utf16Be => std::iter::once(0xfeff)
            .chain(text.encode_utf16())
            .flat_map(|n| {
                if encoding == Utf16Le {
                    n.to_le_bytes()
                } else {
                    n.to_be_bytes()
                }
            })
            .collect(),
        Ansi => {
            let (bytes, _, errors) = WINDOWS_1252.encode(text);
            ensure!(
                !errors,
                "Some characters cannot be saved in ANSI. Choose UTF-8 or UTF-16."
            );
            bytes.into_owned()
        }
    })
}

fn validate(path: &Path) -> Result<()> {
    for part in path.components() {
        if let Component::Normal(name) = part {
            let name = name.to_string_lossy().to_ascii_uppercase();
            let stem = name.split('.').next().unwrap_or_default().trim_end();
            if name.contains(':')
                || matches!(stem, "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$")
                || (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.len() == 4
                    && stem.as_bytes()[3].is_ascii_digit()
            {
                bail!("Invalid document path.");
            }
        }
    }
    ensure!(
        !path.to_string_lossy().starts_with(r"\\.\"),
        "Cannot open a device."
    );
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Document {
    pub file_path: PathBuf,
    pub file_name: String,
    pub content: String,
    pub encoding_name: Encoding,
    pub line_ending: Ending,
    pub file_size: u64,
}

pub fn read(path: &Path) -> Result<Document> {
    validate(path)?;
    ensure!(
        path.is_file(),
        "File does not exist or is not a regular file."
    );
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    ensure!(
        !matches!(
            ext.as_str(),
            "exe"
                | "dll"
                | "msi"
                | "zip"
                | "7z"
                | "gz"
                | "rar"
                | "tar"
                | "pdf"
                | "docx"
                | "xlsx"
                | "pptx"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "ico"
                | "mp3"
                | "mp4"
                | "wav"
                | "ttf"
                | "woff"
                | "woff2"
                | "wasm"
                | "pdb"
                | "sqlite"
        ),
        "This appears to be a binary file."
    );
    let data = fs::read(path)?;
    let (content, encoding_name) = decode(&data)?;
    Ok(Document {
        file_path: dunce::canonicalize(path)?,
        file_name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        line_ending: Ending::detect(&content),
        content,
        encoding_name,
        file_size: data.len() as u64,
    })
}

/// Finish encoding and syncing before replacing the destination. A failed write
/// must leave the previous document (or session) readable.
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("Missing parent directory")?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    if let Ok(info) = path.metadata() {
        ensure!(!info.permissions().readonly(), "The file is read-only.");
        tmp.as_file().set_permissions(info.permissions())?;
    }
    tmp.persist(path)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SaveRequest {
    pub file_path: Option<PathBuf>,
    pub file_name: String,
    pub content: String,
    pub encoding_name: Encoding,
    pub line_ending: Ending,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Saved {
    pub file_path: PathBuf,
    pub file_name: String,
    pub file_size: usize,
}

pub fn save(path: &Path, request: &SaveRequest) -> Result<Saved> {
    validate(path)?;
    let data = encode(
        &request.line_ending.convert(&request.content),
        request.encoding_name,
    )?;
    let file_path = if path.exists() {
        dunce::canonicalize(path)?
    } else {
        path.to_owned()
    };
    atomic_write(&file_path, &data)?;
    Ok(Saved {
        file_name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        file_path,
        file_size: data.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_encodings_and_endings() {
        for enc in [
            Encoding::Utf8,
            Encoding::Utf8Bom,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
            Encoding::Ansi,
        ] {
            for eol in [Ending::Lf, Ending::Cr, Ending::CrLf] {
                let sample = if enc == Encoding::Ansi {
                    "€ café\r\ntwo\nthree\r"
                } else {
                    "💚 漢\r\ntwo\nthree\r"
                };
                let text = eol.convert(sample);
                assert_eq!(Ending::detect(&text), eol);
                assert_eq!(decode(&encode(&text, enc).unwrap()).unwrap(), (text, enc));
            }
        }
    }

    #[test]
    fn rejects_binary_and_incomplete_text() {
        assert!(decode(b"a\0b").is_err());
        assert!(decode(&[0xff, 0xfe, 0]).is_err());
        assert!(decode(&[0xef, 0xbb, 0xbf, 0xff]).is_err());
        assert!(validate(Path::new("con.txt")).is_err());
        assert!(validate(Path::new("file.txt:stream")).is_err());
    }

    #[test]
    fn failed_ansi_save_preserves_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("doc");
        fs::write(&path, "original").unwrap();
        let mut request = SaveRequest {
            file_name: "doc".into(),
            file_path: None,
            content: "漢字\n".into(),
            encoding_name: Encoding::Ansi,
            line_ending: Ending::CrLf,
        };
        assert!(save(&path, &request).is_err());
        assert_eq!(read(&path).unwrap().content, "original");
        request.encoding_name = Encoding::Utf16Be;
        save(&path, &request).unwrap();
        assert_eq!(read(&path).unwrap().content, "漢字\r\n");
    }
}
