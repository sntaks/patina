use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::providers;

const SERVICE: &str = "dev.patina.app";
const USER: &str = "tmdb";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    #[default]
    Embedded,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub default_provider: String,
    pub provider_order: Vec<String>,
    pub auto_next_secs: u32,
    pub play_mode: PlayMode,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_provider: providers()[0].key.to_string(),
            provider_order: providers().iter().map(|p| p.key.to_string()).collect(),
            auto_next_secs: 10,
            play_mode: PlayMode::Embedded,
        }
    }
}

fn settings_path(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

pub fn load(dir: &Path) -> Settings {
    std::fs::read_to_string(settings_path(dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(dir: &Path, s: &Settings) -> Result<(), AppError> {
    let storage = |e: &dyn std::fmt::Display| AppError::Storage(e.to_string());
    std::fs::create_dir_all(dir).map_err(|e| storage(&e))?;
    let json = serde_json::to_string_pretty(s).map_err(|e| storage(&e))?;
    crate::atomic::write_atomic_sync(&settings_path(dir), json.as_bytes())
}

/// A TMDB token. `Debug` never reveals the value.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(***)")
    }
}

pub trait TokenStore: Send + Sync {
    fn get(&self) -> Option<Token>;
    fn set(&self, t: &str) -> Result<(), AppError>;
    fn clear(&self) -> Result<(), AppError>;
}

#[derive(Debug)]
pub struct KeyringStore;

/// Runs a keyring call on its own thread: the secret-service backend starts a
/// tokio runtime internally, which panics when called from inside another one.
fn on_thread<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, keyring::Error> + Send + 'static,
) -> Result<T, AppError> {
    std::thread::spawn(f)
        .join()
        .map_err(|_| AppError::Storage("keyring: backend panicked".to_string()))?
        .map_err(|e| AppError::Storage(format!("keyring: {e}")))
}

fn entry() -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICE, USER)
}

impl KeyringStore {
    fn available() -> bool {
        let probe = std::thread::spawn(|| {
            matches!(
                entry().and_then(|e| e.get_password()),
                Ok(_) | Err(keyring::Error::NoEntry)
            )
        });
        probe.join().unwrap_or(false)
    }
}

impl TokenStore for KeyringStore {
    fn get(&self) -> Option<Token> {
        on_thread(|| entry()?.get_password()).ok().map(Token::new)
    }

    fn set(&self, t: &str) -> Result<(), AppError> {
        let t = t.to_owned();
        on_thread(move || entry()?.set_password(&t))
    }

    fn clear(&self) -> Result<(), AppError> {
        on_thread(|| match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e),
        })
    }
}

#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("tmdb_token"),
        }
    }
}

impl TokenStore for FileStore {
    fn get(&self) -> Option<Token> {
        let raw = std::fs::read_to_string(&self.path).ok()?;
        let trimmed = raw.trim();
        (!trimmed.is_empty()).then(|| Token::new(trimmed.to_string()))
    }

    fn set(&self, t: &str) -> Result<(), AppError> {
        let storage = |e: std::io::Error| AppError::Storage(e.to_string());
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(storage)?;
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&self.path).map_err(storage)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))
                .map_err(storage)?;
        }
        file.write_all(t.as_bytes()).map_err(storage)
    }

    fn clear(&self) -> Result<(), AppError> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(AppError::Storage(e.to_string())),
        }
    }
}

pub fn token_store(dir: &Path) -> Box<dyn TokenStore> {
    if KeyringStore::available() {
        Box::new(KeyringStore)
    } else {
        Box::new(FileStore::new(dir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_settings_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "{not json").unwrap();
        assert_eq!(load(dir.path()), Settings::default());
    }

    #[test]
    fn old_settings_with_hero_trailer_still_load() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"default_provider":"x","hero_trailer":true,"auto_next_secs":5}"#,
        )
        .unwrap();
        let s = load(dir.path());
        assert_eq!(s.default_provider, "x");
        assert_eq!(s.auto_next_secs, 5);
    }

    #[test]
    #[cfg(unix)]
    fn file_store_sets_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());
        store.set("secret").unwrap();
        let mode = std::fs::metadata(dir.path().join("tmdb_token"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(store.get().unwrap().expose(), "secret");
        store.clear().unwrap();
        assert!(store.get().is_none());
    }

    #[test]
    fn debug_redacts_token() {
        let t = Token::new("supersecret".into());
        assert!(!format!("{t:?}").contains("supersecret"));
        assert!(format!("{t:?}").contains("***"));
    }
}

#[cfg(test)]
mod tokio_tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn token_store_does_not_panic_inside_tokio_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let store = token_store(dir.path());
        let _ = store.get();
    }
}
