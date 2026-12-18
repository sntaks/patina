//! WebKitGTK content-blocker glue. The safe `webkit2gtk` crate does not bind
//! `UserContentFilterStore`, so this talks to `webkit2gtk-sys` directly. All
//! WebKit calls happen on the GTK main thread. Other platforms get no-ops.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Runtime};
#[cfg(desktop)]
use tauri::Webview;

/// A loaded filter costs ~100 MB across the app and WebKit processes, so it is
/// held only while a player wants it.
static IN_USE: AtomicBool = AtomicBool::new(false);

/// Whether this platform can apply content filters at all.
pub const SUPPORTED: bool = cfg!(target_os = "linux");

/// Loads the previously compiled filter (`rules == None`) or compiles and
/// saves `rules` as the new one. Asynchronous: the result lands in a global
/// that `attach` reads. Failures are logged. The receiver yields whether a
/// filter is now loaded (a dropped sender also means "no").
#[cfg(target_os = "linux")]
pub fn load_or_compile<R: Runtime>(
    app: &AppHandle<R>,
    rules: Option<String>,
) -> tokio::sync::oneshot::Receiver<bool> {
    use tauri::Manager;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let dir = match app.path().app_data_dir() {
        Ok(d) => d.join(imp::STORE_DIR),
        Err(e) => {
            tracing::warn!(error = %e, "content filter: no app data dir");
            return rx;
        }
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!(error = %e, "content filter: cannot create store dir");
        return rx;
    }
    if let Err(e) = app.run_on_main_thread(move || imp::start(&dir, rules, tx)) {
        tracing::warn!(error = %e, "content filter: main thread unavailable");
    }
    rx
}

#[cfg(not(target_os = "linux"))]
pub fn load_or_compile<R: Runtime>(
    _app: &AppHandle<R>,
    _rules: Option<String>,
) -> tokio::sync::oneshot::Receiver<bool> {
    tokio::sync::oneshot::channel().1
}

/// Adds the compiled filter (if any) to `webview`. Call before the first real
/// navigation so it applies from the first load.
#[cfg(target_os = "linux")]
pub fn attach<R: Runtime>(webview: &Webview<R>) {
    if let Err(e) = webview.with_webview(|pv| imp::add_to(&pv.inner())) {
        tracing::warn!(error = %e, "content filter: attach failed");
    }
}

#[cfg(all(desktop, not(target_os = "linux")))]
pub fn attach<R: Runtime>(_webview: &Webview<R>) {}

/// Loads the stored filter for a player about to open. True when it is ready.
#[cfg(target_os = "linux")]
pub async fn acquire<R: Runtime>(app: &AppHandle<R>) -> bool {
    IN_USE.store(true, Ordering::SeqCst);
    if imp::is_loaded() {
        return true;
    }
    let rx = load_or_compile(app, None);
    let ready = matches!(
        tokio::time::timeout(std::time::Duration::from_secs(2), rx).await,
        Ok(Ok(true))
    );
    if !ready {
        tracing::warn!("content filter not ready; player opens unfiltered");
    }
    ready
}

#[cfg(not(target_os = "linux"))]
pub async fn acquire<R: Runtime>(_app: &AppHandle<R>) -> bool {
    IN_USE.store(true, Ordering::SeqCst);
    false
}

/// The player is gone: free the filter.
pub fn release<R: Runtime>(app: &AppHandle<R>) {
    IN_USE.store(false, Ordering::SeqCst);
    release_unused(app);
}

/// Frees the filter unless a player holds it (call after a background load or compile).
#[cfg(target_os = "linux")]
pub fn release_unused<R: Runtime>(app: &AppHandle<R>) {
    let free = || {
        if !IN_USE.load(Ordering::SeqCst) {
            imp::release();
        }
    };
    if let Err(e) = app.run_on_main_thread(free) {
        tracing::warn!(error = %e, "content filter: main thread unavailable");
    }
}

#[cfg(not(target_os = "linux"))]
pub fn release_unused<R: Runtime>(_app: &AppHandle<R>) {}

#[cfg(target_os = "linux")]
mod imp {
    use std::ffi::{CString, c_void};
    use std::path::Path;
    use std::sync::Mutex;
    use std::time::Instant;
    use webkit2gtk::WebViewExt;
    use webkit2gtk::ffi;
    use webkit2gtk::gio;
    use webkit2gtk::glib::translate::{ToGlibPtr, from_glib_full};
    use webkit2gtk::glib::{self, ffi as glib_ffi};

    pub const STORE_DIR: &str = "adblock-store";
    /// Versioned name (see `STORE_IDENTIFIER`): a converter fix forces a recompile.
    const IDENTIFIER: &str = patina_core::adblock::STORE_IDENTIFIER;

    struct FilterPtr(*mut ffi::WebKitUserContentFilter);
    // SAFETY: only dereferenced on the GTK main thread; the Mutex guards the slot.
    unsafe impl Send for FilterPtr {}

    static FILTER: Mutex<Option<FilterPtr>> = Mutex::new(None);

    /// Kept alive until the async callback runs.
    struct Pending {
        saving: bool,
        started: Instant,
        _bytes: Option<glib::Bytes>,
        tx: Option<tokio::sync::oneshot::Sender<bool>>,
        dir: std::path::PathBuf,
    }

    pub fn start(dir: &Path, rules: Option<String>, tx: tokio::sync::oneshot::Sender<bool>) {
        let Ok(path) = CString::new(dir.to_string_lossy().as_bytes()) else {
            tracing::warn!("content filter: store path contains a NUL byte");
            return;
        };
        let ident = CString::new(IDENTIFIER).expect("no nul");
        let saving = rules.is_some();
        let bytes = rules.map(|r| glib::Bytes::from_owned(r.into_bytes()));
        let pending = Box::into_raw(Box::new(Pending {
            saving,
            started: Instant::now(),
            _bytes: bytes,
            tx: Some(tx),
            dir: dir.to_path_buf(),
        }));
        // SAFETY: main thread; `pending` is reclaimed exactly once in `done`.
        unsafe {
            let store = ffi::webkit_user_content_filter_store_new(path.as_ptr());
            match &(*pending)._bytes {
                Some(b) => ffi::webkit_user_content_filter_store_save(
                    store,
                    ident.as_ptr(),
                    b.to_glib_none().0,
                    std::ptr::null_mut(),
                    Some(done),
                    pending.cast(),
                ),
                None => ffi::webkit_user_content_filter_store_load(
                    store,
                    ident.as_ptr(),
                    std::ptr::null_mut(),
                    Some(done),
                    pending.cast(),
                ),
            }
            // The in-flight task holds its own reference to the store.
            glib::gobject_ffi::g_object_unref(store.cast());
        }
    }

    unsafe extern "C" fn done(
        source: *mut glib::gobject_ffi::GObject,
        result: *mut gio::ffi::GAsyncResult,
        data: *mut c_void,
    ) {
        // SAFETY: `data` is the Box leaked in `start`; runs on the main thread.
        let mut pending = unsafe { Box::from_raw(data.cast::<Pending>()) };
        let store = source.cast::<ffi::WebKitUserContentFilterStore>();
        let mut err: *mut glib_ffi::GError = std::ptr::null_mut();
        // SAFETY: `store` and `result` are what GIO handed this callback.
        let filter = unsafe {
            if pending.saving {
                ffi::webkit_user_content_filter_store_save_finish(store, result, &mut err)
            } else {
                ffi::webkit_user_content_filter_store_load_finish(store, result, &mut err)
            }
        };
        let (action, past) = if pending.saving {
            ("compile", "compiled")
        } else {
            ("load", "loaded")
        };
        if filter.is_null() {
            let msg = if err.is_null() {
                "unknown error".to_string()
            } else {
                // SAFETY: full-ownership GError from the finish call.
                let e: glib::Error = unsafe { from_glib_full(err) };
                e.message().chars().take(300).collect()
            };
            if pending.saving {
                tracing::warn!(error = %msg, "content filter {action} failed");
            } else {
                tracing::info!(error = %msg, "no stored content filter loaded");
            }
            if let Some(tx) = pending.tx.take() {
                let _ = tx.send(false);
            }
            return;
        }
        let old = FILTER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replace(FilterPtr(filter));
        if let Some(FilterPtr(old)) = old {
            // SAFETY: we owned that reference; attached managers hold their own.
            unsafe { ffi::webkit_user_content_filter_unref(old) };
        }
        tracing::info!(
            ms = pending.started.elapsed().as_millis() as u64,
            "content filter {past}"
        );
        // The current filter is in place (compiled or loaded), so older ones can go.
        remove_stale(&pending.dir);
        if let Some(tx) = pending.tx.take() {
            let _ = tx.send(true);
        }
    }

    /// Deletes filters compiled by older converter versions.
    fn remove_stale(dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        for name in
            patina_core::adblock::stale_store_files(names.iter().map(String::as_str), IDENTIFIER)
        {
            match std::fs::remove_file(dir.join(name)) {
                Ok(()) => tracing::info!(file = name, "removed stale content filter"),
                Err(e) => {
                    tracing::warn!(file = name, error = %e, "could not remove stale content filter")
                }
            }
        }
    }

    pub fn is_loaded() -> bool {
        FILTER.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Drops our reference to the loaded filter. Attached managers keep theirs.
    pub fn release() {
        if let Some(FilterPtr(f)) = FILTER.lock().unwrap_or_else(|e| e.into_inner()).take() {
            // SAFETY: main thread; we owned this reference.
            unsafe { ffi::webkit_user_content_filter_unref(f) };
            tracing::info!("content filter released");
        }
    }

    pub fn add_to(view: &webkit2gtk::WebView) {
        let guard = FILTER.lock().unwrap_or_else(|e| e.into_inner());
        let Some(FilterPtr(filter)) = guard.as_ref() else {
            tracing::info!("content filter not ready; player starts unfiltered");
            return;
        };
        let Some(ucm) = view.user_content_manager() else {
            return;
        };
        // SAFETY: main thread; the manager takes its own reference to the filter.
        unsafe { ffi::webkit_user_content_manager_add_filter(ucm.to_glib_none().0, *filter) };
        tracing::info!("content filter attached to player");
    }
}
