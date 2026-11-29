//! The guarded player: a child webview over the main window that loads a
//! provider's embed URL as its top-level document.

use patina_core::error::AppError;
use patina_core::guard::navigation_allowed;
use serde::Deserialize;
use std::sync::Mutex;
use tauri::webview::{NewWindowResponse, WebviewBuilder};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, WebviewUrl, Window};

pub const PLAYER_LABEL: &str = "player";
const MAIN_LABEL: &str = "main";

/// Runs in every frame. Sub-frames forward Esc and pointer activity to the top
/// frame; the top frame forwards those plus provider postMessage payloads to Rust.
const INIT_SCRIPT: &str = r#"
(() => {
  const isTop = window.top === window;
  const toTop = (kind) => { try { window.top.postMessage({ __patina: kind }, '*'); } catch (_) {} };
  // Popup blocker: ad overlays keep swallowing clicks until window.open
  // "succeeds", so hand them an inert window instead of null.
  const fakeWindow = () => {
    const w = { closed: false, opener: null, location: { href: 'about:blank', replace() {}, assign() {} },
      document: { write() {}, close() {} }, focus() {}, blur() {}, postMessage() {} };
    w.close = () => { w.closed = true; };
    return w;
  };
  try {
    Object.defineProperty(window, 'open', { value: () => { toTop('popup'); return fakeWindow(); }, writable: false, configurable: false });
  } catch (_) {}
  let lastMove = 0;
  window.addEventListener('keydown', (e) => { if (e.key === 'Escape') toTop('esc'); }, true);
  window.addEventListener('pointermove', () => {
    const now = Date.now();
    if (now - lastMove > 1000) { lastMove = now; toTop('active'); }
  }, true);
  const fsChange = () => toTop((document.fullscreenElement || document.webkitFullscreenElement) ? 'fs-enter' : 'fs-exit');
  document.addEventListener('fullscreenchange', fsChange, true);
  document.addEventListener('webkitfullscreenchange', fsChange, true);
  if (!isTop) return;
  const send = (payload) => {
    const ipc = window.__TAURI_INTERNALS__;
    if (ipc) ipc.invoke('player_event', { payload }).catch(() => {});
  };
  let lastProvider = 0;
  window.addEventListener('message', (e) => {
    const d = e.data;
    if (d && typeof d === 'object' && d.__patina) { send({ patina: d.__patina }); return; }
    const now = Date.now();
    if (now - lastProvider < 1000) return;
    lastProvider = now;
    let data = d;
    if (typeof d === 'string') { try { data = JSON.parse(d); } catch (_) { data = { raw: d.slice(0, 500) }; } }
    try { send({ origin: e.origin, data: JSON.parse(JSON.stringify(data)) }); } catch (_) {}
  });
})();
"#;

/// Where the player sits, in the main page's CSS pixels. The page's CSS pixel
/// can differ from the window's logical pixel (desktop text scaling), so Rust
/// converts using `css_width` and sizes the player from the real window.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Inset {
    pub top: f64,
    pub css_width: f64,
}

/// Player top offset in logical pixels, kept so window resizes can re-fit it.
static TOP_LOGICAL: Mutex<f64> = Mutex::new(0.0);

fn storage(e: impl std::fmt::Display) -> AppError {
    AppError::Storage(format!("player: {e}"))
}

/// Logical size of the main page area (excludes any client-side title bar).
fn page_size<R: Runtime>(app: &AppHandle<R>, window: &Window<R>) -> Result<(f64, f64), AppError> {
    let scale = window.scale_factor().map_err(storage)?;
    let size = match app.get_webview(MAIN_LABEL) {
        Some(main) => main.size().map_err(storage)?,
        None => window.inner_size().map_err(storage)?,
    }
    .to_logical::<f64>(scale);
    Ok((size.width, size.height))
}

/// Logical (x, y, w, h) filling the page below `top` logical pixels, or the
/// whole page while the player is fullscreen.
fn frame<R: Runtime>(
    app: &AppHandle<R>,
    window: &Window<R>,
    top: f64,
) -> Result<(f64, f64, f64, f64), AppError> {
    let (w, h) = page_size(app, window)?;
    let top = if window.is_fullscreen().unwrap_or(false) {
        0.0
    } else {
        top
    };
    Ok((0.0, top, w, (h - top).max(0.0)))
}

fn top_logical<R: Runtime>(
    app: &AppHandle<R>,
    window: &Window<R>,
    inset: Inset,
) -> Result<f64, AppError> {
    let width = page_size(app, window)?.0;
    let ratio = if inset.css_width > 0.0 {
        width / inset.css_width
    } else {
        1.0
    };
    Ok(inset.top * ratio)
}

/// Opens (replacing any existing) player webview. Must not be called from the
/// main thread: `add_child` blocks waiting on it.
pub fn open<R: Runtime>(
    app: &AppHandle<R>,
    url: String,
    allow: Vec<String>,
    inset: Inset,
) -> Result<(), AppError> {
    close(app);
    let parsed = url::Url::parse(&url).map_err(|e| AppError::InvalidRequest(e.to_string()))?;
    let window = app
        .get_window(MAIN_LABEL)
        .ok_or_else(|| storage("main window missing"))?;
    let top = top_logical(app, &window, inset)?;
    *TOP_LOGICAL.lock().unwrap_or_else(|e| e.into_inner()) = top;
    let (x, y, w, h) = frame(app, &window, top)?;

    let nav_allow = allow.clone();
    let builder = WebviewBuilder::new(PLAYER_LABEL, WebviewUrl::External(parsed))
        .initialization_script_for_all_frames(INIT_SCRIPT)
        .on_navigation(move |u| {
            let ok = navigation_allowed(u, &nav_allow);
            tracing::info!(
                scheme = u.scheme(),
                host = u.host_str().unwrap_or("-"),
                allowed = ok,
                "player navigation"
            );
            ok
        })
        .on_new_window(|u, _| {
            tracing::info!(host = u.host_str().unwrap_or("-"), "player popup blocked");
            NewWindowResponse::Deny
        });

    window
        .add_child(builder, LogicalPosition::new(x, y), LogicalSize::new(w, h))
        .map_err(storage)?;
    tracing::info!(allow = ?allow, ?inset, top, w, h, "player opened");
    Ok(())
}

/// Re-fits the player to the window (call on window resize or inset change).
pub fn fit<R: Runtime>(app: &AppHandle<R>, inset: Option<Inset>) -> Result<(), AppError> {
    let (Some(wv), Some(window)) = (app.get_webview(PLAYER_LABEL), app.get_window(MAIN_LABEL))
    else {
        return Ok(());
    };
    let top = match inset {
        Some(i) => {
            let t = top_logical(app, &window, i)?;
            *TOP_LOGICAL.lock().unwrap_or_else(|e| e.into_inner()) = t;
            t
        }
        None => *TOP_LOGICAL.lock().unwrap_or_else(|e| e.into_inner()),
    };
    let (x, y, w, h) = frame(app, &window, top)?;
    wv.set_bounds(tauri::Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(w, h).into(),
    })
    .map_err(storage)
}

/// Destroys the player webview so its memory is released, and leaves any
/// fullscreen the player put the window into.
pub fn close<R: Runtime>(app: &AppHandle<R>) {
    if let Some(wv) = app.get_webview(PLAYER_LABEL)
        && let Err(e) = wv.close()
    {
        tracing::warn!(error = %e, "player close failed");
    }
    if let Some(window) = app.get_window(MAIN_LABEL)
        && window.is_fullscreen().unwrap_or(false)
    {
        let _ = window.set_fullscreen(false);
    }
}

const EXIT_FULLSCREEN_JS: &str = "try{if(document.fullscreenElement)document.exitFullscreen();if(document.webkitFullscreenElement)document.webkitExitFullscreen();}catch(_){}";

/// Handles a control message from the player's init script. Returns true when
/// the message should also reach the UI (only Esc outside fullscreen).
pub fn control<R: Runtime>(app: &AppHandle<R>, kind: &str) -> bool {
    let Some(window) = app.get_window(MAIN_LABEL) else {
        return false;
    };
    let fullscreen = window.is_fullscreen().unwrap_or(false);
    match kind {
        "esc" if fullscreen => {
            set_fullscreen(app, &window, false);
            false
        }
        "esc" => true,
        "fs-enter" => {
            set_fullscreen(app, &window, true);
            false
        }
        "fs-exit" => {
            if fullscreen {
                set_fullscreen(app, &window, false);
            }
            false
        }
        "popup" => {
            tracing::info!("player window.open neutralised");
            false
        }
        _ => false,
    }
}

fn set_fullscreen<R: Runtime>(app: &AppHandle<R>, window: &Window<R>, on: bool) {
    if !on && let Some(wv) = app.get_webview(PLAYER_LABEL) {
        let _ = wv.eval(EXIT_FULLSCREEN_JS);
    }
    if let Err(e) = window.set_fullscreen(on) {
        tracing::warn!(error = %e, "set_fullscreen failed");
    }
    tracing::info!(on, "player fullscreen");
    if let Err(e) = fit(app, None) {
        tracing::warn!(error = %e, "player fit failed");
    }
}
