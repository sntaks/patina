use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::AppError;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes `bytes` to `file` via a unique temp file in the same directory and a
/// rename, so readers never see a partial file.
pub(crate) fn write_atomic_sync(file: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let storage = |e: std::io::Error| AppError::Storage(e.to_string());
    let dir = file.parent().expect("target path has a parent");
    let name = file
        .file_name()
        .expect("target path has a file name")
        .to_string_lossy();
    std::fs::create_dir_all(dir).map_err(storage)?;
    let tmp = dir.join(format!(
        "{name}.tmp-{}-{}",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&tmp, bytes)
        .and_then(|()| std::fs::rename(&tmp, file))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            storage(e)
        })
}
