use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::error::AppError;

const SIZES: [&str; 5] = ["w300", "w342", "w500", "w780", "w1280"];
const EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "png", "svg", "webp"];
const IMAGE_BASE: &str = "https://image.tmdb.org/t/p";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn valid_name(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && EXTENSIONS.contains(&ext)
}

fn split(size: &str, path: &str) -> Result<(String, String), AppError> {
    if !SIZES.contains(&size) {
        return Err(AppError::InvalidRequest(format!(
            "unsupported image size: {size}"
        )));
    }
    let name = path.strip_prefix('/').unwrap_or(path);
    if !valid_name(name) {
        return Err(AppError::InvalidRequest("invalid image path".into()));
    }
    Ok((size.to_string(), name.to_string()))
}

pub fn resolve(root: &Path, size: &str, path: &str) -> Result<PathBuf, AppError> {
    let (size, name) = split(size, path)?;
    Ok(root.join(size).join(name))
}

pub fn content_type(path: &str) -> &'static str {
    match path
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    }
}

/// Writes `bytes` to `file` via a unique temp file and a rename, so readers
/// never see a partial file.
pub(crate) async fn write_atomic(file: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let storage = |e: std::io::Error| AppError::Storage(e.to_string());
    let dir = file.parent().expect("resolved path has a parent");
    let name = file
        .file_name()
        .expect("resolved path has a file name")
        .to_string_lossy();
    tokio::fs::create_dir_all(dir).await.map_err(storage)?;
    let tmp = dir.join(format!(
        "{name}.tmp-{}-{}",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if let Err(e) = tokio::fs::write(&tmp, bytes).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(storage(e));
    }
    if let Err(e) = tokio::fs::rename(&tmp, file).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(storage(e));
    }
    Ok(())
}

pub struct ImageCache {
    root: PathBuf,
    http: reqwest::Client,
}

impl ImageCache {
    pub fn new(root: PathBuf) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| AppError::Network(e.without_url().to_string()))?;
        Ok(Self { root, http })
    }

    pub async fn get(&self, size: &str, path: &str) -> Result<Vec<u8>, AppError> {
        let file = resolve(&self.root, size, path)?;
        match tokio::fs::read(&file).await {
            Ok(bytes) => return Ok(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(AppError::Storage(e.to_string())),
        }
        let (_, name) = split(size, path)?;
        let net = |e: reqwest::Error| AppError::Network(e.without_url().to_string());
        let resp = self
            .http
            .get(format!("{IMAGE_BASE}/{size}/{name}"))
            .send()
            .await
            .map_err(net)?;
        let status = resp.status();
        if !status.is_success() {
            return Err(AppError::Tmdb {
                status: status.as_u16(),
            });
        }
        let bytes = resp.bytes().await.map_err(net)?.to_vec();
        write_atomic(&file, &bytes).await?;
        Ok(bytes)
    }
}

pub fn evict_images(root: &Path, max_bytes: u64) -> Result<u64, AppError> {
    let storage = |e: std::io::Error| AppError::Storage(e.to_string());
    let mut files = Vec::new();
    for size_dir in std::fs::read_dir(root).map_err(storage)?.flatten() {
        let Ok(entries) = std::fs::read_dir(size_dir.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_file() {
                let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                files.push((mtime, meta.len(), entry.path()));
            }
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    let mut freed = 0;
    for (_, len, path) in files {
        if total <= max_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
            freed += len;
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn rejects_unknown_size() {
        let root = Path::new("/r");
        assert!(resolve(root, "original", "/a.jpg").is_err());
        assert!(resolve(root, "w92", "/a.jpg").is_err());
        assert_eq!(
            resolve(root, "w342", "/a.jpg").unwrap(),
            root.join("w342/a.jpg")
        );
    }

    #[test]
    fn rejects_path_traversal() {
        let root = Path::new("/r");
        for bad in [
            "../x.jpg",
            "/a/b.jpg",
            "/..jpg",
            "/x.exe",
            "",
            "/",
            "/a\\b.jpg",
        ] {
            assert!(
                matches!(resolve(root, "w500", bad), Err(AppError::InvalidRequest(_))),
                "{bad}"
            );
        }
        assert!(resolve(root, "w500", "/abc_DEF-1.jpg").is_ok());
    }

    #[test]
    fn evict_images_oldest_first() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("w342");
        std::fs::create_dir_all(&sub).unwrap();
        let base = SystemTime::now() - Duration::from_secs(1000);
        for (i, name) in ["a.jpg", "b.jpg", "c.jpg"].iter().enumerate() {
            let f = std::fs::File::create(sub.join(name)).unwrap();
            f.set_len(100).unwrap();
            f.set_modified(base + Duration::from_secs(i as u64 * 10))
                .unwrap();
        }
        let freed = evict_images(dir.path(), 200).unwrap();
        assert_eq!(freed, 100);
        assert!(!sub.join("a.jpg").exists());
        assert!(sub.join("b.jpg").exists() && sub.join("c.jpg").exists());
    }

    #[tokio::test]
    async fn get_serves_from_disk_without_network() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("w342")).unwrap();
        std::fs::write(dir.path().join("w342/p.jpg"), b"bytes").unwrap();
        let cache = ImageCache::new(dir.path().to_path_buf()).unwrap();
        assert_eq!(cache.get("w342", "/p.jpg").await.unwrap(), b"bytes");
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type("/a.png"), "image/png");
        assert_eq!(content_type("/a.svg"), "image/svg+xml");
        assert_eq!(content_type("/a.webp"), "image/webp");
        assert_eq!(content_type("/a.jpeg"), "image/jpeg");
    }
}
