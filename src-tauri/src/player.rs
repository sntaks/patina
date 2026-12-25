#![cfg_attr(mobile, allow(dead_code, unused_imports))]
//! The guarded player: a child webview over the main window that loads a
//! provider's embed URL. `on_navigation` gates navigations of its frames
//! (see `patina_core::guard`); `on_new_window` denies every popup.

use patina_core::error::AppError;
use patina_core::guard::{host_allowed, navigation_allowed};
use patina_core::model::MediaKind;
use patina_core::progress::{self, Progress, ProgressEvent};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Runtime, Webview, WebviewUrl, Window,
};

pub const PLAYER_LABEL: &str = "player";
pub const MAIN_LABEL: &str = "main";

/// Shown before the provider page paints, instead of WebKit's default white.
const PLAYER_BG: Color = Color(0, 0, 0, 255);
/// Reveal anyway if the provider page's load event is held up (slow ad requests).
const REVEAL_FALLBACK: Duration = Duration::from_secs(6);
/// Player generation: even while an opened player waits to be revealed, odd otherwise.
/// Bumped on every open, so a late reveal from a replaced or closed player is ignored.
static OPEN_GEN: AtomicU64 = AtomicU64::new(0);

/// Starts a new generation that is waiting to be revealed.
fn begin_reveal() -> u64 {
    let next = (OPEN_GEN.load(Ordering::SeqCst) | 1) + 1;
    OPEN_GEN.store(next, Ordering::SeqCst);
    next
}

/// True exactly once for the current waiting generation.
fn claim_reveal(generation: u64) -> bool {
    OPEN_GEN
        .compare_exchange(
            generation,
            generation + 1,
            Ordering::SeqCst,
            Ordering::SeqCst,
        )
        .is_ok()
}

fn cancel_reveal() {
    OPEN_GEN.fetch_or(1, Ordering::SeqCst);
}

#[cfg(desktop)]
/// Shows the hidden player once per open and tells the watch page it is ready.
fn reveal<R: Runtime>(webview: &Webview<R>, generation: u64, why: &str) {
    if !claim_reveal(generation) {
        return;
    }
    if let Err(e) = webview.show() {
        tracing::warn!(error = %e, "player show failed");
    }
    let _ = webview.app_handle().emit_to(MAIN_LABEL, "player:ready", ());
    tracing::info!(why, "player revealed");
}

/// WebKitGTK's ManagedMediaSource throws InvalidStateError on append after a
/// seek, so hls.js-based players (vixsrc's JW Player) go black. Hiding it
/// makes hls.js use classic MediaSource, which seeks correctly. Desktop only:
/// Android's WebView is Chromium.
#[cfg(desktop)]
const MMS_FIX_SCRIPT: &str = r#"
(() => {
  try { delete window.ManagedMediaSource; } catch (_) {}
  if (window.ManagedMediaSource) {
    try { Object.defineProperty(window, 'ManagedMediaSource', { value: undefined, configurable: true, writable: true }); } catch (_) {}
  }
})();
"#;

/// Runs in every frame. Sub-frames forward Esc and pointer activity to the top
/// frame; the top frame forwards those plus provider postMessage payloads to
/// Rust, through Tauri IPC on desktop or the `patinaBridge` message listener
/// the Android player injects into the provider's own origins.
pub const INIT_SCRIPT: &str = r#"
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
    let lastPopup = 0;
    Object.defineProperty(window, 'open', { value: () => {
      const now = Date.now();
      if (now - lastPopup > 1000) { lastPopup = now; toTop('popup'); }
      return fakeWindow();
    }, writable: false, configurable: false });
  } catch (_) {}
  let lastMove = 0;

  const active = () => {
    const now = Date.now();
    if (now - lastMove > 1000) { lastMove = now; toTop('active'); }
  };
  window.addEventListener('pointermove', active, true);
  window.addEventListener('pointerdown', active, true);
  window.addEventListener('keydown', (e) => { if (e.key === 'Escape') toTop('esc'); else active(); }, true);
  const fsChange = () => toTop((document.fullscreenElement || document.webkitFullscreenElement) ? 'fs-enter' : 'fs-exit');
  document.addEventListener('fullscreenchange', fsChange, true);
  document.addEventListener('webkitfullscreenchange', fsChange, true);
  if (!isTop) return;
  const send = (payload) => {
    const ipc = window.__TAURI_INTERNALS__;
    if (ipc) { ipc.invoke('player_event', { payload }).catch(() => {}); return; }
    const bridge = window.patinaBridge;
    if (bridge) { try { bridge.postMessage(JSON.stringify(payload)); } catch (_) {} }
  };
  const CONTROLS = ['esc', 'active', 'fs-enter', 'fs-exit', 'popup'];
  const lastByType = new Map();
  const MAX_TYPES = 64;
  window.addEventListener('message', (e) => {
    const d = e.data;
    if (d && typeof d === 'object' && typeof d.__patina === 'string') {
      if (CONTROLS.includes(d.__patina)) send({ patina: d.__patina });
      return;
    }
    let data = d;
    if (typeof d === 'string') { try { data = JSON.parse(d); } catch (_) { data = { raw: d.slice(0, 500) }; } }
    // Play/pause state changes always pass; everything else is 1/s per type.
    const type = (data && data.type) || 'other';
    const ev = data && data.data && data.data.event;
    if (!(type === 'PLAYER_EVENT' && ev && ev !== 'timeupdate')) {
      const key = String(type).slice(0, 40) + ':' + String(ev || '').slice(0, 40);
      const now = Date.now();
      if (now - (lastByType.get(key) || 0) < 1000) return;
      lastByType.delete(key);
      if (lastByType.size >= MAX_TYPES) lastByType.delete(lastByType.keys().next().value);
      lastByType.set(key, now);
    }
    try { send({ origin: e.origin, data: JSON.parse(JSON.stringify(data)) }); } catch (_) {}
  });
})();
"#;

/// Where the player sits, in the main page's CSS pixels. The page's CSS pixel
/// can differ from the window's logical pixel (desktop text scaling), so Rust
/// converts using `css_width` and sizes the player from the real window.
/// `bottom` reserves a strip below the player (the auto-next card) and
/// `right` a column beside it (the episodes panel).
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Inset {
    pub top: f64,
    pub css_width: f64,
    #[serde(default)]
    pub bottom: f64,
    #[serde(default)]
    pub right: f64,
}

/// Player insets in logical pixels, kept so window resizes can re-fit it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub bottom: f64,
    pub right: f64,
}

static INSETS_LOGICAL: Mutex<Insets> = Mutex::new(Insets {
    top: 0.0,
    bottom: 0.0,
    right: 0.0,
});

fn insets_lock() -> std::sync::MutexGuard<'static, Insets> {
    INSETS_LOGICAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn player_error(e: impl std::fmt::Display) -> AppError {
    AppError::Player(format!("The player could not start: {e}"))
}

#[cfg(desktop)]
/// Logical size of the main page area (excludes any client-side title bar).
fn page_size<R: Runtime>(app: &AppHandle<R>, window: &Window<R>) -> Result<(f64, f64), AppError> {
    let scale = window.scale_factor().map_err(player_error)?;
    let size = match app.get_webview(MAIN_LABEL) {
        Some(main) => main.size().map_err(player_error)?,
        None => window.inner_size().map_err(player_error)?,
    }
    .to_logical::<f64>(scale);
    Ok((size.width, size.height))
}

/// Logical (x, y, w, h) filling the page inside the insets. Fullscreen drops
/// the top bar but keeps the bottom strip and right column, so the auto-next
/// card and the episodes panel stay reachable.
pub fn frame_rect(
    page_w: f64,
    page_h: f64,
    insets: Insets,
    fullscreen: bool,
) -> (f64, f64, f64, f64) {
    let top = if fullscreen { 0.0 } else { insets.top.max(0.0) };
    let bottom = insets.bottom.max(0.0);
    let right = insets.right.max(0.0);
    (
        0.0,
        top,
        (page_w - right).max(0.0),
        (page_h - top - bottom).max(0.0),
    )
}

#[cfg(desktop)]
fn frame<R: Runtime>(
    app: &AppHandle<R>,
    window: &Window<R>,
    insets: Insets,
) -> Result<(f64, f64, f64, f64), AppError> {
    let (w, h) = page_size(app, window)?;
    let fullscreen = window.is_fullscreen().unwrap_or(false);
    Ok(frame_rect(w, h, insets, fullscreen))
}

#[cfg(desktop)]
fn insets_logical<R: Runtime>(
    app: &AppHandle<R>,
    window: &Window<R>,
    inset: Inset,
) -> Result<Insets, AppError> {
    let width = page_size(app, window)?.0;
    let ratio = if inset.css_width > 0.0 {
        width / inset.css_width
    } else {
        1.0
    };
    Ok(Insets {
        top: inset.top * ratio,
        bottom: inset.bottom * ratio,
        right: inset.right * ratio,
    })
}

#[cfg(desktop)]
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
        .ok_or_else(|| player_error("main window missing"))?;
    let insets = insets_logical(app, &window, inset)?;
    *insets_lock() = insets;
    let (x, y, w, h) = frame(app, &window, insets)?;

    let nav_allow = allow.clone();
    let generation = begin_reveal();
    // Start on about:blank so the content filter is attached before the first
    // real load.
    let blank = url::Url::parse("about:blank").expect("static url");
    let builder = WebviewBuilder::new(PLAYER_LABEL, WebviewUrl::External(blank))
        .background_color(PLAYER_BG)
        .initialization_script_for_all_frames(MMS_FIX_SCRIPT)
        .initialization_script_for_all_frames(INIT_SCRIPT)
        // Hidden until the provider page has loaded, so its first unstyled paints never show.
        .on_page_load(move |wv, p| {
            if p.event() == PageLoadEvent::Finished && matches!(p.url().scheme(), "http" | "https")
            {
                reveal(&wv, generation, "page loaded");
            }
        })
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
            tracing::debug!(host = u.host_str().unwrap_or("-"), "player popup blocked");
            NewWindowResponse::Deny
        });

    // Diagnostics (debug builds only): a probe script and a user-agent override.
    let mut builder = builder;
    if let Some(probe) = probe_script() {
        builder = builder.initialization_script_for_all_frames(probe);
    }
    if let Some(ua) = diag_env("PATINA_PLAYER_UA") {
        builder = builder.user_agent(&ua);
    }
    let webview = window
        .add_child(builder, LogicalPosition::new(x, y), LogicalSize::new(w, h))
        .map_err(player_error)?;
    if let Err(e) = webview.hide() {
        tracing::warn!(error = %e, "player hide failed");
    }
    if diag_env("PATINA_NO_ADBLOCK").is_none() {
        crate::content_filter::attach(&webview);
    } else {
        tracing::warn!("diagnostics: ad filter disabled for this player (PATINA_NO_ADBLOCK)");
    }
    apply_diagnostics(&webview);
    if let Err(e) = webview.navigate(parsed) {
        close(app);
        return Err(player_error(e));
    }
    let late = webview.clone();
    std::thread::spawn(move || {
        std::thread::sleep(REVEAL_FALLBACK);
        reveal(&late, generation, "fallback timeout");
    });
    tracing::info!(allow = ?allow, ?inset, y, w, h, "player opened");
    Ok(())
}

#[cfg(desktop)]
/// Re-fits the player to the window (call on window resize or inset change).
pub fn fit<R: Runtime>(app: &AppHandle<R>, inset: Option<Inset>) -> Result<(), AppError> {
    let (Some(wv), Some(window)) = (app.get_webview(PLAYER_LABEL), app.get_window(MAIN_LABEL))
    else {
        return Ok(());
    };
    let insets = match inset {
        Some(i) => {
            let t = insets_logical(app, &window, i)?;
            *insets_lock() = t;
            t
        }
        None => *insets_lock(),
    };
    let (x, y, w, h) = frame(app, &window, insets)?;
    wv.set_bounds(tauri::Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(w, h).into(),
    })
    .map_err(player_error)
}

#[cfg(desktop)]
/// Destroys the player webview so its memory is released, and leaves any
/// fullscreen the player put the window into.
pub fn close<R: Runtime>(app: &AppHandle<R>) {
    cancel_reveal();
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

#[cfg(desktop)]
const EXIT_FULLSCREEN_JS: &str = "try{if(document.fullscreenElement)document.exitFullscreen();if(document.webkitFullscreenElement)document.webkitExitFullscreen();}catch(_){}";

/// Control messages the init script may send. Anything else is dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Esc,
    Active,
    FsEnter,
    FsExit,
    Popup,
}

impl Control {
    pub fn parse(kind: &str) -> Option<Self> {
        Some(match kind {
            "esc" => Self::Esc,
            "active" => Self::Active,
            "fs-enter" => Self::FsEnter,
            "fs-exit" => Self::FsExit,
            "popup" => Self::Popup,
            _ => return None,
        })
    }

    fn min_interval(self) -> Duration {
        Duration::from_millis(match self {
            Self::Esc => 200,
            Self::FsEnter | Self::FsExit => 300,
            Self::Active | Self::Popup => 900,
        })
    }
}

/// Largest provider payload accepted, serialised (bytes).
pub const MAX_PROVIDER_PAYLOAD: usize = 4096;
/// Provider payloads share one token bucket. The page labels its own
/// messages, so no label may buy a faster lane: a burst of state changes
/// (play, seek, pause) passes, sustained traffic is held to the refill rate.
const PROVIDER_BURST: f64 = 10.0;
const PROVIDER_REFILL: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Bucket {
    tokens: f64,
    at: Option<Instant>,
}

impl Bucket {
    fn take(&mut self, now: Instant) -> bool {
        let tokens = match self.at {
            None => PROVIDER_BURST,
            Some(t) => (self.tokens
                + now.saturating_duration_since(t).as_secs_f64() / PROVIDER_REFILL.as_secs_f64())
            .min(PROVIDER_BURST),
        };
        self.at = Some(now);
        let allowed = tokens >= 1.0;
        self.tokens = if allowed { tokens - 1.0 } else { tokens };
        allowed
    }
}

/// Rust-side rate limit. The page's own throttle is not a trust boundary:
/// the provider document can call `player_event` directly.
#[derive(Default)]
pub struct Throttle {
    last: Mutex<HashMap<&'static str, Instant>>,
    provider: Mutex<Bucket>,
}

impl Throttle {
    fn allow_key(&self, key: &'static str, gap: Duration, now: Instant) -> bool {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        match last.get(key) {
            Some(t) if now.duration_since(*t) < gap => false,
            _ => {
                last.insert(key, now);
                true
            }
        }
    }

    pub fn allow_control(&self, c: Control, now: Instant) -> bool {
        let key = match c {
            Control::Esc => "esc",
            Control::Active => "active",
            Control::FsEnter => "fs-enter",
            Control::FsExit => "fs-exit",
            Control::Popup => "popup",
        };
        self.allow_key(key, c.min_interval(), now)
    }

    pub fn allow_provider(&self, payload_len: usize, now: Instant) -> bool {
        payload_len <= MAX_PROVIDER_PAYLOAD
            && self
                .provider
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take(now)
    }
}

#[cfg(desktop)]
/// Applies a control message. Returns true when it should also reach the UI
/// (Esc outside fullscreen, and activity pings).
pub fn control<R: Runtime>(app: &AppHandle<R>, c: Control) -> bool {
    let Some(window) = app.get_window(MAIN_LABEL) else {
        return false;
    };
    let fullscreen = window.is_fullscreen().unwrap_or(false);
    match c {
        Control::Esc if fullscreen => {
            set_fullscreen(app, &window, false);
            false
        }
        Control::Esc | Control::Active => true,
        Control::FsEnter => {
            if !fullscreen {
                set_fullscreen(app, &window, true);
            }
            false
        }
        Control::FsExit => {
            if fullscreen {
                set_fullscreen(app, &window, false);
            }
            false
        }
        Control::Popup => {
            tracing::debug!("player window.open neutralised");
            false
        }
    }
}

#[cfg(desktop)]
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

/// Android places the player itself (`crate::android`); window-driven refits
/// and window fullscreen don't apply there.
#[cfg(mobile)]
pub fn fit<R: Runtime>(_app: &AppHandle<R>, _inset: Option<Inset>) -> Result<(), AppError> {
    Ok(())
}

/// Android's player goes fullscreen natively (`onShowCustomView`), so only
/// Esc and activity pings matter, and both reach the UI.
#[cfg(mobile)]
pub fn control<R: Runtime>(_app: &AppHandle<R>, c: Control) -> bool {
    matches!(c, Control::Esc | Control::Active)
}

/// Progress is written to the library at most this often (plus on pause/end).
const PERSIST_INTERVAL: Duration = Duration::from_secs(15);

/// The title playing in the player, so progress events can be attributed and
/// "ended" is reported once per session.
#[derive(Default)]
pub struct Session {
    inner: Mutex<Option<Playing>>,
}

struct Playing {
    media: MediaKind,
    id: u64,
    /// The provider's hosts: only messages from these origins are trusted.
    allow: Vec<String>,
    ended_sent: bool,
    last_saved: Option<Instant>,
    /// Last percentage seen this session, for pauses that carry no times.
    last_pct: Option<f32>,
}

/// What to do with one progress event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub media: MediaKind,
    pub id: u64,
    /// Write `pct` to the library now.
    pub persist: bool,
    /// Emit `player:ended` (first end of this session only).
    pub ended: bool,
}

impl Session {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Playing>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn start(&self, media: MediaKind, id: u64, allow: Vec<String>) {
        *self.lock() = Some(Playing {
            media,
            id,
            allow,
            ended_sent: false,
            last_saved: None,
            last_pct: None,
        });
    }

    pub fn clear(&self) {
        *self.lock() = None;
    }

    /// Whether a message's origin is one of the playing provider's https hosts,
    /// so ad frames inside the embed cannot post fake progress.
    pub fn origin_allowed(&self, origin: &str) -> bool {
        let guard = self.lock();
        let Some(s) = guard.as_ref() else {
            return false;
        };
        url::Url::parse(origin).is_ok_and(|u| {
            u.scheme() == "https" && u.host_str().is_some_and(|h| host_allowed(h, &s.allow))
        })
    }

    /// `None` when no player session is open.
    pub fn on_progress(&self, p: &Progress, now: Instant) -> Option<Step> {
        let mut guard = self.lock();
        let s = guard.as_mut()?;
        let feature = progress::is_feature(p);
        if feature {
            s.last_pct = Some(progress::pct(p));
        }
        let ended = progress::is_ended(p) && !s.ended_sent;
        s.ended_sent |= ended;
        let due = s
            .last_saved
            .is_none_or(|t| now.duration_since(t) >= PERSIST_INTERVAL);
        let persist = feature && (due || ended || p.event == ProgressEvent::Pause);
        if persist {
            s.last_saved = Some(now);
        }
        Some(Step {
            media: s.media,
            id: s.id,
            persist,
            ended,
        })
    }

    /// A pause without times (vixsrc): the last known percentage to save, if any.
    pub fn on_bare_pause(&self, now: Instant) -> Option<(MediaKind, u64, f32)> {
        let mut guard = self.lock();
        let s = guard.as_mut()?;
        let pct = s.last_pct?;
        s.last_saved = Some(now);
        Some((s.media, s.id, pct))
    }
}

/// Diagnostics switches (environment variables), Linux only:
/// - `PATINA_NO_MSE=1`: disable Media Source Extensions so players fall back to native HLS.
/// - `PATINA_PLAYER_CONSOLE=1`: write the player's JS console to stdout (shows media/JS errors).
#[cfg(target_os = "linux")]
fn apply_diagnostics<R: Runtime>(webview: &tauri::Webview<R>) {
    use webkit2gtk::{SettingsExt, WebViewExt};
    let no_mse = diag_env("PATINA_NO_MSE").is_some();
    let console = diag_env("PATINA_PLAYER_CONSOLE").is_some();
    if !no_mse && !console {
        return;
    }
    let _ = webview.with_webview(move |pv| {
        if let Some(settings) = pv.inner().settings() {
            if no_mse {
                settings.set_enable_mediasource(false);
            }
            if console {
                settings.set_enable_write_console_messages_to_stdout(true);
            }
        }
    });
    tracing::warn!(
        no_mse,
        console,
        "diagnostics: player webview settings changed"
    );
}

#[cfg(not(target_os = "linux"))]
fn apply_diagnostics<R: Runtime>(_webview: &tauri::Webview<R>) {}

/// Diagnostics: `PATINA_PROBE_JS=<file>` injects that script into every player frame.
fn probe_script() -> Option<String> {
    diag_env("PATINA_PROBE_JS").and_then(|p| std::fs::read_to_string(p).ok())
}

/// Diagnostics environment switches work in debug builds only, so a release
/// build can't be made to inject scripts or drop the ad filter via the environment.
fn diag_env(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_happens_once_and_never_for_a_replaced_or_closed_player() {
        let first = begin_reveal();
        let second = begin_reveal();
        assert!(!claim_reveal(first), "a replaced player stays hidden");
        assert!(claim_reveal(second));
        assert!(
            !claim_reveal(second),
            "page load and fallback reveal only once"
        );

        let third = begin_reveal();
        cancel_reveal();
        assert!(!claim_reveal(third), "a closed player is never revealed");
        let fourth = begin_reveal();
        assert!(claim_reveal(fourth));
    }

    #[test]
    fn frame_rect_insets() {
        let ins = |top, bottom, right| Insets { top, bottom, right };
        assert_eq!(
            frame_rect(1920.0, 1080.0, ins(48.0, 0.0, 0.0), false),
            (0.0, 48.0, 1920.0, 1032.0)
        );
        assert_eq!(
            frame_rect(1920.0, 1080.0, ins(48.0, 96.0, 0.0), false),
            (0.0, 48.0, 1920.0, 936.0)
        );
        assert_eq!(
            frame_rect(1920.0, 1080.0, ins(48.0, 96.0, 0.0), true),
            (0.0, 0.0, 1920.0, 984.0)
        );
        assert_eq!(
            frame_rect(100.0, 50.0, ins(48.0, 96.0, 0.0), false),
            (0.0, 48.0, 100.0, 0.0)
        );
        assert_eq!(
            frame_rect(1920.0, 1080.0, ins(48.0, 0.0, 420.0), false),
            (0.0, 48.0, 1500.0, 1032.0)
        );
        assert_eq!(
            frame_rect(1920.0, 1080.0, ins(48.0, 96.0, 420.0), true),
            (0.0, 0.0, 1500.0, 984.0)
        );
        assert_eq!(
            frame_rect(300.0, 500.0, ins(48.0, 0.0, 420.0), false),
            (0.0, 48.0, 0.0, 452.0)
        );
    }

    fn tick(event: ProgressEvent, current: f64) -> Progress {
        Progress {
            event,
            current,
            duration: 3000.0,
        }
    }

    #[test]
    fn session_persists_every_15s_on_pause_and_ends_once() {
        let s = Session::default();
        let now = Instant::now();
        assert_eq!(
            s.on_progress(&tick(ProgressEvent::TimeUpdate, 1.0), now),
            None
        );
        s.start(MediaKind::Tv, 1399, vec![]);
        let at = |secs: u64| now + Duration::from_secs(secs);
        let step = s
            .on_progress(&tick(ProgressEvent::TimeUpdate, 1.0), at(0))
            .unwrap();
        assert!(step.persist && !step.ended);
        assert!(
            !s.on_progress(&tick(ProgressEvent::TimeUpdate, 5.0), at(5))
                .unwrap()
                .persist
        );
        assert!(
            s.on_progress(&tick(ProgressEvent::Pause, 6.0), at(6))
                .unwrap()
                .persist
        );
        assert!(
            !s.on_progress(&tick(ProgressEvent::TimeUpdate, 10.0), at(20))
                .unwrap()
                .persist
        );
        assert!(
            s.on_progress(&tick(ProgressEvent::TimeUpdate, 25.0), at(21))
                .unwrap()
                .persist
        );
        let end = s
            .on_progress(&tick(ProgressEvent::TimeUpdate, 2999.5), at(22))
            .unwrap();
        assert!(end.ended && end.persist);
        assert!(
            !s.on_progress(&tick(ProgressEvent::TimeUpdate, 3000.0), at(23))
                .unwrap()
                .ended
        );
        s.start(MediaKind::Tv, 1399, vec![]);
        assert!(
            s.on_progress(&tick(ProgressEvent::TimeUpdate, 2999.5), at(24))
                .unwrap()
                .ended
        );
        s.clear();
        assert_eq!(
            s.on_progress(&tick(ProgressEvent::TimeUpdate, 1.0), at(25)),
            None
        );
    }

    #[test]
    fn bare_pause_saves_last_known_progress_only() {
        let s = Session::default();
        let now = Instant::now();
        assert_eq!(s.on_bare_pause(now), None);
        s.start(MediaKind::Movie, 603, vec![]);
        assert_eq!(s.on_bare_pause(now), None);
        s.on_progress(&tick(ProgressEvent::TimeUpdate, 300.0), now);
        assert_eq!(s.on_bare_pause(now), Some((MediaKind::Movie, 603, 10.0)));
        s.start(MediaKind::Movie, 603, vec![]);
        assert_eq!(s.on_bare_pause(now), None);
    }

    #[test]
    fn control_kinds_whitelisted() {
        assert_eq!(Control::parse("esc"), Some(Control::Esc));
        assert_eq!(Control::parse("fs-enter"), Some(Control::FsEnter));
        assert_eq!(Control::parse("ESC"), None);
        assert_eq!(Control::parse(&"x".repeat(10_000)), None);
    }

    #[test]
    fn throttle_limits_per_kind() {
        let t = Throttle::default();
        let now = Instant::now();
        assert!(t.allow_control(Control::FsEnter, now));
        assert!(!t.allow_control(Control::FsEnter, now + Duration::from_millis(100)));
        assert!(t.allow_control(Control::Esc, now + Duration::from_millis(100)));
        assert!(t.allow_control(Control::FsEnter, now + Duration::from_millis(400)));
    }

    #[test]
    fn oversized_provider_payload_dropped() {
        let t = Throttle::default();
        let now = Instant::now();
        assert!(!t.allow_provider(MAX_PROVIDER_PAYLOAD + 1, now));
        assert!(t.allow_provider(100, now));
    }

    #[test]
    fn provider_burst_passes_then_refills_slowly() {
        let t = Throttle::default();
        let now = Instant::now();
        for _ in 0..PROVIDER_BURST as usize {
            assert!(t.allow_provider(100, now));
        }
        assert!(!t.allow_provider(100, now));
        assert!(!t.allow_provider(100, now + Duration::from_millis(50)));
        assert!(t.allow_provider(100, now + PROVIDER_REFILL));
        assert!(!t.allow_provider(100, now + PROVIDER_REFILL));
    }

    #[test]
    fn only_provider_origins_trusted() {
        let s = Session::default();
        assert!(!s.origin_allowed("https://vixsrc.to"));
        s.start(MediaKind::Movie, 603, vec!["vixsrc.to".into()]);
        assert!(s.origin_allowed("https://vixsrc.to"));
        assert!(s.origin_allowed("https://cdn.vixsrc.to"));
        assert!(!s.origin_allowed("http://vixsrc.to"));
        assert!(!s.origin_allowed("https://ads.example"));
        assert!(!s.origin_allowed("https://vixsrc.to.evil.example"));
        assert!(!s.origin_allowed("null"));
        assert!(!s.origin_allowed(""));
    }

    #[test]
    fn pre_roll_progress_is_not_saved() {
        let s = Session::default();
        let now = Instant::now();
        s.start(MediaKind::Movie, 603, vec![]);
        let ad = Progress {
            event: ProgressEvent::Pause,
            current: 10.0,
            duration: 30.0,
        };
        assert!(!s.on_progress(&ad, now).unwrap().persist);
        assert_eq!(s.on_bare_pause(now), None);
        assert!(
            s.on_progress(&tick(ProgressEvent::TimeUpdate, 1.0), now)
                .unwrap()
                .persist
        );
    }

    #[test]
    fn player_capability_covers_every_allowlisted_host() {
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/player.json")).unwrap();
        let urls: Vec<&str> = cap["remote"]["urls"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|u| u.as_str())
            .collect();
        for p in patina_core::providers::providers() {
            for host in patina_core::guard::allowlist_for(p) {
                for want in [format!("https://{host}/*"), format!("https://*.{host}/*")] {
                    assert!(urls.contains(&want.as_str()), "player.json missing {want}");
                }
            }
        }
    }
}
