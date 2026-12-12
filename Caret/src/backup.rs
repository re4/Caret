//! Keep the WPF collection and detached authentication tag format compatible.
use anyhow::{Context, Result, anyhow, ensure};
use mongodb::{
    Client,
    bson::{Binary, DateTime, Document, doc, oid::ObjectId, spec::BinarySubtype},
    options::ClientOptions,
};
use ring::{
    aead, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{num::NonZeroU32, time::Duration};
use zeroize::Zeroizing;

fn key(password: &str, salt: &[u8]) -> Result<aead::LessSafeKey> {
    ensure!(salt.len() == 32, "Invalid backup salt.");
    ensure!(
        password.encode_utf16().count() >= 8,
        "Use at least 8 characters for the password."
    );
    let mut bytes = Zeroizing::new([0u8; 32]);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA512,
        NonZeroU32::new(600_000).unwrap(),
        salt,
        password.as_bytes(),
        bytes.as_mut(),
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, bytes.as_ref())
        .map_err(|_| anyhow!("Could not initialize encryption."))?;
    Ok(aead::LessSafeKey::new(key))
}

fn binary(bytes: impl Into<Vec<u8>>) -> Binary {
    Binary {
        subtype: BinarySubtype::Generic,
        bytes: bytes.into(),
    }
}

fn encrypt(password: &str, mut bytes: Vec<u8>) -> Result<Document> {
    let rng = SystemRandom::new();
    let mut salt = [0u8; 32];
    let mut nonce = [0u8; 12];
    rng.fill(&mut salt)
        .and_then(|_| rng.fill(&mut nonce))
        .map_err(|_| anyhow!("Random number generation failed."))?;
    let tag = key(password, &salt)?
        .seal_in_place_separate_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::empty(),
            &mut bytes,
        )
        .map_err(|_| anyhow!("Encryption failed."))?;
    Ok(doc! { "Salt": binary(salt), "Nonce": binary(nonce),
    "CipherText": binary(bytes), "AuthTag": binary(tag.as_ref()) })
}

fn decrypt(password: &str, data: &Document) -> Result<String> {
    let key = key(password, data.get_binary_generic("Salt")?)?;
    let nonce = aead::Nonce::try_assume_unique_for_key(data.get_binary_generic("Nonce")?)
        .map_err(|_| anyhow!("Invalid backup nonce."))?;
    let tag = data.get_binary_generic("AuthTag")?;
    ensure!(tag.len() == 16, "Invalid backup tag.");
    let mut bytes = data.get_binary_generic("CipherText")?.clone();
    bytes.extend_from_slice(tag);
    let text = key
        .open_in_place(nonce, aead::Aad::empty(), &mut bytes)
        .map_err(|_| anyhow!("Wrong password or damaged backup."))?;
    Ok(std::str::from_utf8(text)?.to_owned())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Request {
    List,
    Create {
        password: String,
        name: String,
        path: Option<String>,
        text: String,
        language: String,
        encoding: String,
    },
    Restore {
        password: String,
        id: String,
    },
    Delete {
        id: String,
    },
}

#[derive(Serialize)]
pub struct Entry {
    id: String,
    name: String,
    date: i64,
    size: i64,
    language: String,
    encoding: String,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Response {
    Entries(Vec<Entry>),
    Text(String),
    Done,
}

async fn run(uri: &str, request: Request) -> Result<Response> {
    let mut options = ClientOptions::parse(uri)
        .await
        .map_err(|_| anyhow!("Invalid MongoDB connection string."))?;
    options.server_selection_timeout = Some(Duration::from_secs(5));
    let collection = Client::with_options(options)?
        .database("CaretBackups")
        .collection::<Document>("backups");
    match request {
        Request::List => {
            let mut entries = vec![];
            let mut cursor = collection.find(doc!{}).sort(doc!{"BackupDate": -1})
                .projection(doc!{"FileName": 1, "BackupDate": 1, "OriginalSize": 1, "Language": 1, "EncodingName": 1}).await?;
            while cursor.advance().await? {
                let item = cursor.deserialize_current()?;
                entries.push(Entry {
                    id: item.get_object_id("_id")?.to_hex(),
                    name: item.get_str("FileName")?.to_owned(),
                    date: item.get_datetime("BackupDate")?.timestamp_millis(),
                    size: item.get_i64("OriginalSize")?,
                    language: item.get_str("Language")?.to_owned(),
                    encoding: item.get_str("EncodingName")?.to_owned(),
                });
            }
            Ok(Response::Entries(entries))
        }
        Request::Create {
            password,
            name,
            path,
            text,
            language,
            encoding,
        } => {
            let size = text.len() as i64;
            let mut data = tauri::async_runtime::spawn_blocking(move || {
                encrypt(&Zeroizing::new(password), text.into_bytes())
            })
            .await??;
            data.extend(doc! {
                "FileName": name, "OriginalFilePath": path, "BackupDate": DateTime::now(),
                "Language": language, "EncodingName": encoding, "OriginalSize": size,
            });
            collection.insert_one(data).await?;
            Ok(Response::Done)
        }
        Request::Restore { id, password } => {
            let data = collection
                .find_one(doc! {"_id": ObjectId::parse_str(id)?})
                .await?
                .context("Backup not found.")?;
            let text = tauri::async_runtime::spawn_blocking(move || {
                decrypt(&Zeroizing::new(password), &data)
            })
            .await??;
            Ok(Response::Text(text))
        }
        Request::Delete { id } => {
            collection
                .delete_one(doc! {"_id": ObjectId::parse_str(id)?})
                .await?;
            Ok(Response::Done)
        }
    }
}

#[tauri::command]
pub async fn backup(uri: String, request: Request) -> Result<Response, String> {
    run(&uri, request).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypts_dotnet_aes_gcm_fixture() {
        // Rfc2898DeriveBytes.Pbkdf2 + AesGcm.Encrypt in .NET, with fixed test inputs.
        let data = doc! {
            "Salt": binary((0..32).collect::<Vec<u8>>()),
            "Nonce": binary((0..12).collect::<Vec<u8>>()),
            "CipherText": binary([24, 78, 189, 251, 191, 52, 123, 206, 103, 200]),
            "AuthTag": binary([228, 243, 44, 217, 2, 104, 23, 92, 252, 210, 108, 104, 53, 156, 180, 183])
        };
        assert_eq!(decrypt("fixture-password", &data).unwrap(), "Caret 🌱");
    }

    #[test]
    fn authenticates_new_backups() {
        let mut data = encrypt("password", b"sample".to_vec()).unwrap();
        assert_eq!(decrypt("password", &data).unwrap(), "sample");
        data.get_binary_generic_mut("CipherText").unwrap()[0] ^= 1;
        assert!(decrypt("password", &data).is_err());
    }

    #[test]
    #[ignore = "requires the mongod executable, runs an isolated local database"]
    fn mongo_roundtrip() -> Result<()> {
        use std::{
            net::TcpListener,
            process::{Child, Command},
        };

        struct Server(Child);
        impl Drop for Server {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        let dir = tempfile::tempdir()?;
        let addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
        let uri = format!("mongodb://{addr}/?directConnection=true");
        let _server = Server(
            Command::new(std::env::var_os("CARET_MONGOD").unwrap_or_else(|| "mongod".into()))
                .args([
                    "--bind_ip",
                    "127.0.0.1",
                    "--port",
                    &addr.port().to_string(),
                    "--dbpath",
                ])
                .arg(dir.path())
                .arg("--logpath")
                .arg(dir.path().join("test.log"))
                .spawn()?,
        );

        tauri::async_runtime::block_on(async {
            let password = "test-password".to_owned();
            let text = "draft 🌱\r\n";
            run(
                &uri,
                Request::Create {
                    password: password.clone(),
                    name: "test.rs".into(),
                    path: None,
                    text: text.into(),
                    language: "rust".into(),
                    encoding: "UTF-8".into(),
                },
            )
            .await?;
            let Response::Entries(entries) = run(&uri, Request::List).await? else {
                unreachable!()
            };
            assert_eq!(entries.len(), 1);
            let entry = &entries[0];
            assert_eq!(entry.name, "test.rs");
            assert_eq!(entry.size, text.len() as i64);
            let id = entry.id.clone();
            let Response::Text(restored) = run(
                &uri,
                Request::Restore {
                    password,
                    id: id.clone(),
                },
            )
            .await?
            else {
                unreachable!()
            };
            assert_eq!(restored, text);
            run(&uri, Request::Delete { id }).await?;
            assert!(
                matches!(run(&uri, Request::List).await?, Response::Entries(list) if list.is_empty())
            );
            Ok(())
        })
    }
}
