use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::error::AppError;
use crate::providers::{provider, providers};

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
const SERVICE: &str = "dev.patina.app";
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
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
    let mut s: Settings = std::fs::read_to_string(settings_path(dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    s.forget_removed_providers();
    s
}

impl Settings {
    /// Saved settings can name providers that were removed since; drop them
    /// and add new ones at the end, so the settings stay valid and savable.
    fn forget_removed_providers(&mut self) {
        let mut order: Vec<String> = Vec::new();
        for key in &self.provider_order {
            if provider(key).is_some() && !order.contains(key) {
                order.push(key.clone());
            }
        }
        for p in providers() {
            if !order.iter().any(|k| k == p.key) {
                order.push(p.key.to_string());
            }
        }
        self.provider_order = order;
        if provider(&self.default_provider).is_none() {
            self.default_provider = self.provider_order[0].clone();
        }
    }
}

pub fn save(dir: &Path, s: &Settings) -> Result<(), AppError> {
    let storage = |e: &dyn std::fmt::Display| AppError::Storage(e.to_string());
    std::fs::create_dir_all(dir).map_err(|e| storage(&e))?;
    let json = serde_json::to_string_pretty(s).map_err(|e| storage(&e))?;
    crate::atomic::write_atomic_sync(&settings_path(dir), json.as_bytes())
}

/// A TMDB token. `Debug` never reveals the value; the memory is wiped on drop.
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

impl Drop for Token {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(***)")
    }
}

pub trait TokenStore: std::fmt::Debug + Send + Sync {
    fn get(&self) -> Result<Option<Token>, AppError>;
    fn set(&self, t: &str) -> Result<(), AppError>;
    fn clear(&self) -> Result<(), AppError>;
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[derive(Debug)]
pub struct KeyringStore;

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn keyring_error(e: keyring::Error) -> AppError {
    match e {
        keyring::Error::NoStorageAccess(_) => AppError::KeyringLocked,
        e => AppError::Storage(format!("keyring: {e}")),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
/// Runs a keyring call on its own thread: the secret-service backend starts a
/// tokio runtime internally, which panics when called from inside another one.
fn on_thread<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, keyring::Error> + Send + 'static,
) -> Result<T, AppError> {
    std::thread::spawn(f)
        .join()
        .map_err(|_| AppError::Storage("keyring: backend panicked".to_string()))?
        .map_err(keyring_error)
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn entry() -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICE, USER)
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
impl KeyringStore {
    /// Only `PlatformFailure` (no D-Bus or secret service) means there is no keyring;
    /// a locked store (`NoStorageAccess`) is still the keyring.
    fn backend_missing() -> bool {
        let probe = std::thread::spawn(|| {
            matches!(
                entry().and_then(|e| e.get_password().map(Zeroizing::new)),
                Err(keyring::Error::PlatformFailure(_))
            )
        });
        probe.join().unwrap_or(true)
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
impl TokenStore for KeyringStore {
    fn get(&self) -> Result<Option<Token>, AppError> {
        on_thread(|| match entry()?.get_password() {
            Ok(p) => Ok(Some(Token::new(p))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e),
        })
    }

    fn set(&self, t: &str) -> Result<(), AppError> {
        let t = Zeroizing::new(t.to_owned());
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
    fn get(&self) -> Result<Option<Token>, AppError> {
        let raw = match std::fs::read_to_string(&self.path) {
            Ok(raw) => Zeroizing::new(raw),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(AppError::Storage(e.to_string())),
        };
        let trimmed = raw.trim();
        Ok((!trimmed.is_empty()).then(|| Token::new(trimmed.to_string())))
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

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
/// Moves a token between stores, deleting the source only after the target reads back identically.
fn migrate_token(from: &dyn TokenStore, to: &dyn TokenStore) -> Result<(), AppError> {
    let Some(token) = from.get()? else {
        return Ok(());
    };
    to.set(token.expose())?;
    if to.get()?.as_ref() != Some(&token) {
        return Err(AppError::Storage("token read-back mismatch".to_string()));
    }
    from.clear()
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub fn token_store(dir: &Path) -> Box<dyn TokenStore> {
    if KeyringStore::backend_missing() {
        return Box::new(FileStore::new(dir));
    }
    if let Err(e) = migrate_token(&FileStore::new(dir), &KeyringStore) {
        tracing::warn!(error = %e, "token migration to keyring failed; keeping the file");
    }
    Box::new(KeyringStore)
}

/// Android has no keyring; the app-private data dir is sandboxed per app.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn token_store(dir: &Path) -> Box<dyn TokenStore> {
    Box::new(FileStore::new(dir))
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
            r#"{"default_provider":"vidrock","hero_trailer":true,"auto_next_secs":5}"#,
        )
        .unwrap();
        let s = load(dir.path());
        assert_eq!(s.default_provider, "vidrock");
        assert_eq!(s.auto_next_secs, 5);
    }

    #[test]
    fn removed_provider_is_dropped_from_saved_settings() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"default_provider":"gone","provider_order":["vsembed","gone","vidcore","vsembed"]}"#,
        )
        .unwrap();
        let s = load(dir.path());
        let all: Vec<&str> = providers().iter().map(|p| p.key).collect();
        assert_eq!(s.provider_order[..2], ["vsembed", "vidcore"]);
        let mut got: Vec<&str> = s.provider_order.iter().map(String::as_str).collect();
        got.sort_unstable();
        let mut want = all.clone();
        want.sort_unstable();
        assert_eq!(got, want);
        assert_eq!(s.default_provider, "vsembed");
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
        assert_eq!(store.get().unwrap().unwrap().expose(), "secret");
        store.clear().unwrap();
        assert!(store.get().unwrap().is_none());
    }

    #[test]
    fn debug_redacts_token() {
        let t = Token::new("supersecret".into());
        assert!(!format!("{t:?}").contains("supersecret"));
        assert!(format!("{t:?}").contains("***"));
    }

    #[derive(Debug, Default)]
    struct MemStore {
        value: std::sync::Mutex<Option<String>>,
        fail_set: bool,
        garble: bool,
    }

    impl MemStore {
        fn with(value: &str) -> Self {
            Self {
                value: Some(value.to_string()).into(),
                ..Self::default()
            }
        }

        fn raw(&self) -> Option<String> {
            self.value.lock().unwrap().clone()
        }
    }

    impl TokenStore for MemStore {
        fn get(&self) -> Result<Option<Token>, AppError> {
            let v = self.raw().map(|v| if self.garble { v + "x" } else { v });
            Ok(v.map(Token::new))
        }

        fn set(&self, t: &str) -> Result<(), AppError> {
            if self.fail_set {
                return Err(AppError::KeyringLocked);
            }
            *self.value.lock().unwrap() = Some(t.to_string());
            Ok(())
        }

        fn clear(&self) -> Result<(), AppError> {
            *self.value.lock().unwrap() = None;
            Ok(())
        }
    }

    #[test]
    fn migration_moves_token_and_clears_source() {
        let (from, to) = (MemStore::with("secret"), MemStore::default());
        migrate_token(&from, &to).unwrap();
        assert_eq!(to.raw().as_deref(), Some("secret"));
        assert_eq!(from.raw(), None);
    }

    #[test]
    fn migration_keeps_source_when_target_set_fails() {
        let from = MemStore::with("secret");
        let to = MemStore {
            fail_set: true,
            ..MemStore::default()
        };
        assert!(migrate_token(&from, &to).is_err());
        assert_eq!(from.raw().as_deref(), Some("secret"));
    }

    #[test]
    fn migration_keeps_source_when_read_back_differs() {
        let from = MemStore::with("secret");
        let to = MemStore {
            garble: true,
            ..MemStore::default()
        };
        assert!(migrate_token(&from, &to).is_err());
        assert_eq!(from.raw().as_deref(), Some("secret"));
    }

    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    #[tokio::test(flavor = "multi_thread")]
    async fn token_store_does_not_panic_inside_tokio_runtime() {
        if KeyringStore::backend_missing() {
            eprintln!("skipping: no secret service available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let store = token_store(dir.path());
        assert_eq!(format!("{store:?}"), "KeyringStore");
        let _ = store.get();
    }
}
