//! The Android guarded player: a native WebView that `PlayerPlugin.kt` places
//! over the watch page. Kotlin asks Rust over JNI for every decision, so the
//! navigation guard, ad blocking and progress handling are the ones desktop uses.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean};
use patina_core::adblock::NetworkBlocker;
use patina_core::error::AppError;
use patina_core::guard::{navigation_allowed, subframe_document_denied};
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::player::{self, INIT_SCRIPT, Inset};

static APP: OnceLock<AppHandle> = OnceLock::new();
/// The open player's provider hosts. Set before the WebView exists, so its
/// first load is already judged.
static ALLOW: RwLock<Vec<String>> = RwLock::new(Vec::new());
/// Held from the first open until `player_close`, so next episodes reuse it.
static BLOCKER: RwLock<Option<Arc<NetworkBlocker>>> = RwLock::new(None);
/// Bumped on close, so a blocker still building for a closed player is dropped.
static SESSION: AtomicU64 = AtomicU64::new(0);
/// Requests the ad blocker dropped since the player opened, logged on close.
static BLOCKED: AtomicU64 = AtomicU64::new(0);
/// How long an open waits for the first blocker build (about 3 s on a
/// mid-range phone) before the player starts unfiltered.
const BLOCKER_WAIT: std::time::Duration = std::time::Duration::from_secs(4);
/// Upper bound on a bridge message before parsing; the throttle applies the real limit.
const MAX_BRIDGE_MESSAGE: usize = 4 * player::MAX_PROVIDER_PAYLOAD;

struct Player<R: Runtime>(PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("player")
        .setup(|app, api| {
            let handle = api.register_android_plugin("dev.patina.app", "PlayerPlugin")?;
            app.manage(Player(handle));
            Ok(())
        })
        .build()
}

pub fn set_app(app: AppHandle) {
    let _ = APP.set(app);
}

fn player_error(e: impl std::fmt::Display) -> AppError {
    AppError::Player(e.to_string())
}

fn handle<R: Runtime>(app: &AppHandle<R>) -> Result<PluginHandle<R>, AppError> {
    app.try_state::<Player<R>>()
        .map(|p| p.0.clone())
        .ok_or_else(|| player_error("The player is missing from this build."))
}

#[derive(Serialize)]
struct OpenArgs<'a> {
    url: &'a str,
    allow: &'a [String],
    inset: Inset,
    script: &'static str,
}

#[derive(Deserialize)]
struct Capabilities {
    embedded: bool,
}

/// Whether this device's WebView can run the guarded player.
pub async fn supported<R: Runtime>(app: &AppHandle<R>) -> Result<bool, AppError> {
    handle(app)?
        .run_mobile_plugin_async::<Capabilities>("capabilities", ())
        .await
        .map(|c| c.embedded)
        .map_err(player_error)
}

#[derive(Serialize)]
struct BoundsArgs {
    inset: Inset,
}

pub async fn open<R: Runtime>(
    app: &AppHandle<R>,
    url: String,
    allow: Vec<String>,
    inset: Inset,
) -> Result<(), AppError> {
    url::Url::parse(&url).map_err(|e| AppError::InvalidRequest(e.to_string()))?;
    *ALLOW.write().unwrap_or_else(|e| e.into_inner()) = allow.clone();
    BLOCKED.store(0, Ordering::SeqCst);
    if let Some(build) = start_blocker(app)
        && tokio::time::timeout(BLOCKER_WAIT, build).await.is_err()
    {
        tracing::warn!("adblock: blocker not ready; player opens unfiltered");
    }
    let args = OpenArgs {
        url: &url,
        allow: &allow,
        inset,
        script: INIT_SCRIPT,
    };
    handle(app)?
        .run_mobile_plugin_async::<serde_json::Value>("open", args)
        .await
        .map_err(player_error)?;
    tracing::info!(allow = ?allow, ?inset, "player opened");
    Ok(())
}

pub async fn bounds<R: Runtime>(app: &AppHandle<R>, inset: Inset) -> Result<(), AppError> {
    handle(app)?
        .run_mobile_plugin_async::<serde_json::Value>("bounds", BoundsArgs { inset })
        .await
        .map(|_| ())
        .map_err(player_error)
}

pub async fn close<R: Runtime>(app: &AppHandle<R>) {
    SESSION.fetch_add(1, Ordering::SeqCst);
    if BLOCKER
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .is_some()
    {
        tracing::info!(
            blocked = BLOCKED.swap(0, Ordering::SeqCst),
            "adblock: blocker freed"
        );
    }
    ALLOW.write().unwrap_or_else(|e| e.into_inner()).clear();
    match handle(app) {
        Ok(h) => {
            if let Err(e) = h
                .run_mobile_plugin_async::<serde_json::Value>("close", ())
                .await
            {
                tracing::warn!(error = %e, "player close failed");
            }
        }
        Err(e) => tracing::warn!(error = %e, "player close failed"),
    }
}

/// Builds the network blocker from the downloaded lists in the background;
/// `None` when one is already held. Until it is ready, requests pass (as
/// desktop does while its filter loads).
fn start_blocker<R: Runtime>(app: &AppHandle<R>) -> Option<tauri::async_runtime::JoinHandle<()>> {
    if BLOCKER.read().unwrap_or_else(|e| e.into_inner()).is_some() {
        return None;
    }
    let Ok(dir) = app.path().app_cache_dir().map(|d| d.join("adblock")) else {
        tracing::warn!("adblock: no cache dir");
        return None;
    };
    let session = SESSION.load(Ordering::SeqCst);
    Some(tauri::async_runtime::spawn(async move {
        let texts = patina_core::adblock::read_lists(&dir).await;
        if texts.is_empty() {
            tracing::warn!("adblock: no lists yet");
            return;
        }
        let started = std::time::Instant::now();
        let built =
            tauri::async_runtime::spawn_blocking(move || NetworkBlocker::from_lists(&texts)).await;
        let Ok(blocker) = built else {
            tracing::warn!("adblock: building the blocker failed");
            return;
        };
        let mut slot = BLOCKER.write().unwrap_or_else(|e| e.into_inner());
        if SESSION.load(Ordering::SeqCst) == session && slot.is_none() {
            *slot = Some(Arc::new(blocker));
            tracing::info!(
                ms = started.elapsed().as_millis() as u64,
                "adblock: network blocker ready"
            );
        }
    }))
}

fn allow_list() -> Vec<String> {
    ALLOW.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    env.get_string(s).ok().map(Into::into)
}

fn jbool(b: bool) -> jboolean {
    if b { JNI_TRUE } else { JNI_FALSE }
}

/// Main-frame navigations (`shouldOverrideUrlLoading`). Fails closed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_patina_app_PlayerNative_navigationAllowed(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
) -> jboolean {
    let ok = catch_unwind(AssertUnwindSafe(|| {
        let Some(url) = string(&mut env, &url) else {
            return false;
        };
        let ok = url::Url::parse(&url).is_ok_and(|u| navigation_allowed(&u, &allow_list()));
        let host = url::Url::parse(&url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned));
        tracing::info!(
            host = host.as_deref().unwrap_or("-"),
            allowed = ok,
            "player navigation"
        );
        ok
    }))
    .unwrap_or(false);
    jbool(ok)
}

/// Every request (`shouldInterceptRequest`): true drops it. Sub-frame documents
/// go through the guard, everything else through the ad blocker. Fails closed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_patina_app_PlayerNative_shouldBlock(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
    main_frame: jboolean,
    accept: JString,
    source: JString,
) -> jboolean {
    let block = catch_unwind(AssertUnwindSafe(|| {
        let (Some(url), Some(accept), Some(source)) = (
            string(&mut env, &url),
            string(&mut env, &accept),
            string(&mut env, &source),
        ) else {
            return true;
        };
        let main_frame = main_frame == JNI_TRUE;
        // Main-frame loads that skip shouldOverrideUrlLoading (form posts) are guarded here.
        if main_frame {
            let ok = url::Url::parse(&url).is_ok_and(|u| navigation_allowed(&u, &allow_list()));
            if !ok {
                tracing::info!("player main-frame request blocked");
            }
            return !ok;
        }
        if subframe_document_denied(&url, main_frame, &accept, &allow_list()) {
            let host = url::Url::parse(&url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned));
            tracing::info!(
                host = host.as_deref().unwrap_or("-"),
                "player frame blocked"
            );
            return true;
        }
        let blocker = BLOCKER.read().unwrap_or_else(|e| e.into_inner()).clone();
        let blocked = blocker.is_some_and(|b| b.blocks(&url, &source, &accept));
        if blocked {
            BLOCKED.fetch_add(1, Ordering::Relaxed);
        }
        blocked
    }))
    .unwrap_or(true);
    jbool(block)
}

/// A message from the provider page's top frame (the `patinaBridge` listener
/// only accepts the provider's own origins).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_patina_app_PlayerNative_onEvent(
    mut env: JNIEnv,
    _class: JClass,
    json: JString,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let (Some(app), Some(json)) = (APP.get(), string(&mut env, &json)) else {
            return;
        };
        if json.len() > MAX_BRIDGE_MESSAGE {
            return;
        }
        let Ok(payload) = serde_json::from_str::<serde_json::Value>(&json) else {
            return;
        };
        crate::handle_player_event(
            app,
            &app.state::<player::Throttle>(),
            &app.state::<player::Session>(),
            &app.state::<crate::commands::AppState>(),
            payload,
        );
    }));
}

/// The provider page has loaded and the player is showing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_patina_app_PlayerNative_onReady(_env: JNIEnv, _class: JClass) {
    let _ = catch_unwind(|| {
        if let Some(app) = APP.get() {
            let _ = app.emit_to(player::MAIN_LABEL, "player:ready", ());
            tracing::info!("player revealed");
        }
    });
}
