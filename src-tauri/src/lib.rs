#[cfg(target_os = "android")]
mod android;
mod commands;
mod content_filter;
mod player;

use patina_core::cache::Cache;
use patina_core::error::AppError;
use patina_core::guard::allowlist_for;
use patina_core::images::{ImageCache, evict_images};
use patina_core::library::Library;
use patina_core::model::{MediaKind, PlayRequest};
use patina_core::progress;
use patina_core::providers::{embed_url, provider};
use patina_core::settings::{self, TokenStore};
use patina_core::tmdb::TmdbClient;
use player::Inset;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
async fn player_open(
    app: AppHandle,
    state: tauri::State<'_, commands::AppState>,
    session: tauri::State<'_, player::Session>,
    req: PlayRequest,
    inset: Inset,
) -> Result<String, AppError> {
    commands::validate_play_request(&req)?;
    let key = req.provider.clone().unwrap_or_else(|| {
        state
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .default_provider
            .clone()
    });
    let p = provider(&key)
        .ok_or_else(|| AppError::InvalidRequest(format!("unknown provider {key}")))?;
    let url = embed_url(p, &req)?;
    session.clear();
    content_filter::acquire(&app).await;
    let allow = allowlist_for(p);
    #[cfg(desktop)]
    player::open(&app, url.clone(), allow.clone(), inset)?;
    #[cfg(target_os = "android")]
    android::open(&app, url.clone(), allow.clone(), inset).await?;
    session.start(req.media, req.tmdb_id, allow);
    Ok(url)
}

#[tauri::command]
async fn player_bounds(app: AppHandle, inset: Inset) -> Result<(), AppError> {
    #[cfg(target_os = "android")]
    return android::bounds(&app, inset).await;
    #[cfg(not(target_os = "android"))]
    player::fit(&app, Some(inset))
}

#[tauri::command]
async fn player_close(
    app: AppHandle,
    session: tauri::State<'_, player::Session>,
) -> Result<(), AppError> {
    session.clear();
    #[cfg(desktop)]
    player::close(&app);
    #[cfg(target_os = "android")]
    android::close(&app).await;
    content_filter::release(&app);
    Ok(())
}

#[tauri::command]
fn player_event(
    app: AppHandle,
    webview: tauri::Webview,
    throttle: tauri::State<'_, player::Throttle>,
    session: tauri::State<'_, player::Session>,
    state: tauri::State<'_, commands::AppState>,
    payload: serde_json::Value,
) {
    if webview.label() != player::PLAYER_LABEL {
        return;
    }
    handle_player_event(&app, &throttle, &session, &state, payload);
}

/// One message from the player page: a control (Esc, activity, fullscreen,
/// popup) or a provider payload that may carry progress. Shared by the desktop
/// command and the Android player bridge.
pub(crate) fn handle_player_event(
    app: &AppHandle,
    throttle: &player::Throttle,
    session: &player::Session,
    state: &commands::AppState,
    payload: serde_json::Value,
) {
    let now = std::time::Instant::now();
    if let Some(kind) = payload.get("patina") {
        let Some(c) = kind.as_str().and_then(player::Control::parse) else {
            return;
        };
        if throttle.allow_control(c, now) && player::control(app, c) {
            let _ = app.emit_to(
                player::MAIN_LABEL,
                "player:event",
                serde_json::json!({ "patina": kind }),
            );
        }
        return;
    }
    let origin = payload["origin"].as_str().unwrap_or_default();
    if !session.origin_allowed(origin) {
        tracing::debug!(
            origin = %origin.chars().take(100).collect::<String>(),
            "player event from a foreign origin dropped"
        );
        return;
    }
    let text = payload.to_string();
    if !throttle.allow_provider(text.len(), now) {
        return;
    }
    tracing::debug!(payload = %text.chars().take(300).collect::<String>(), "player event");
    let data = &payload["data"];
    let Some(p) = progress::parse_player_event(data) else {
        if progress::player_event_kind(data) == Some(progress::ProgressEvent::Pause)
            && let Some((media, id, pct)) = session.on_bare_pause(now)
        {
            save_progress(state, media, id, pct);
        }
        return;
    };
    let Some(step) = session.on_progress(&p, now) else {
        return;
    };
    let pct = progress::pct(&p);
    let _ = app.emit_to(
        player::MAIN_LABEL,
        "player:progress",
        serde_json::json!({
            "pct": pct,
            "current": p.current,
            "duration": p.duration,
            "event": p.event,
        }),
    );
    if step.ended {
        tracing::info!(media = ?step.media, id = step.id, "player ended");
        let _ = app.emit_to(player::MAIN_LABEL, "player:ended", ());
    }
    if step.persist {
        save_progress(state, step.media, step.id, pct);
    }
}

fn save_progress(state: &commands::AppState, media: MediaKind, id: u64, pct: f32) {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = lib.continue_progress(media, id, pct) {
            tracing::warn!(error = %e, "saving progress failed");
        }
    });
}

/// Refreshes the lists in the background and recompiles the stored filter when
/// they change or none loads.
fn start_adblock(app: &AppHandle) {
    let Ok(lists_dir) = app.path().app_cache_dir().map(|d| d.join("adblock")) else {
        tracing::warn!("adblock: no cache dir");
        return;
    };
    if !content_filter::SUPPORTED {
        // Android's player builds its network blocker from the lists alone.
        #[cfg(target_os = "android")]
        tauri::async_runtime::spawn(async move {
            match patina_core::adblock::refresh_lists(&lists_dir).await {
                Ok(changed) => tracing::info!(changed, "adblock: lists refreshed"),
                Err(e) => tracing::warn!(error = %e, "adblock: list refresh failed"),
            }
        });
        return;
    }
    let loaded = content_filter::load_or_compile(app, None);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        refresh_filter(&app, lists_dir, loaded).await;
        // Freed until a player opens; reloading it takes a few ms.
        content_filter::release_unused(&app);
    });
}

async fn refresh_filter(
    app: &AppHandle,
    lists_dir: std::path::PathBuf,
    loaded: tokio::sync::oneshot::Receiver<bool>,
) {
    let started = std::time::Instant::now();
    let changed = match patina_core::adblock::refresh_lists(&lists_dir).await {
        Ok(changed) => changed,
        Err(e) => {
            tracing::warn!(error = %e, "adblock: list refresh failed");
            return;
        }
    };
    tracing::info!(
        changed,
        ms = started.elapsed().as_millis() as u64,
        "adblock: lists refreshed"
    );
    let loaded = loaded.await.unwrap_or(false);
    if !changed && loaded {
        return;
    }
    let texts = patina_core::adblock::read_lists(&lists_dir).await;
    let hash = patina_core::adblock::hash_lists(&texts);
    let marker = patina_core::adblock::read_marker(&lists_dir);
    if !patina_core::adblock::should_convert(marker, hash, changed, loaded) {
        tracing::warn!("adblock: skipping lists that crashed conversion");
        return;
    }
    if let Err(e) = patina_core::adblock::write_marker(&lists_dir, hash) {
        tracing::warn!(error = %e, "adblock: cannot write crash marker; skipping conversion");
        return;
    }
    let started = std::time::Instant::now();
    let rules = tauri::async_runtime::spawn_blocking(move || {
        patina_core::adblock::to_content_rules(&texts).map(|json| {
            let count = json.matches("\"trigger\"").count();
            (json, count)
        })
    })
    .await;
    match rules {
        Ok(Ok((json, count))) => {
            tracing::info!(
                rules = count,
                ms = started.elapsed().as_millis() as u64,
                "adblock: lists converted"
            );
            let _ = content_filter::load_or_compile(app, Some(json)).await;
        }
        Ok(Err(e)) => tracing::warn!(error = %e, "adblock: conversion failed"),
        Err(e) => tracing::warn!(error = %e, "adblock: conversion task failed"),
    }
    // Reaching here means neither the conversion nor WebKit's native compile
    // aborted the process.
    patina_core::adblock::clear_marker(&lists_dir);
}

const RESPONSE_CACHE_MAX: u64 = 50 * 1024 * 1024;
const IMAGE_CACHE_MAX: u64 = 500 * 1024 * 1024;

fn build_state(app: &AppHandle) -> Result<commands::AppState, Box<dyn std::error::Error>> {
    let path = app.path();
    let config_dir = path.app_config_dir()?;
    let cache_dir = path.app_cache_dir()?;
    let data_dir = path.app_data_dir()?;
    let img_dir = cache_dir.join("img");
    for dir in [&config_dir, &cache_dir, &data_dir, &img_dir] {
        std::fs::create_dir_all(dir)?;
    }

    let cache = Cache::open(&cache_dir.join("responses.sqlite"))?;
    let evict = cache.clone();
    tauri::async_runtime::spawn_blocking(move || evict.evict_to(RESPONSE_CACHE_MAX));

    let images = Arc::new(ImageCache::new(img_dir.clone())?);
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = evict_images(&img_dir, IMAGE_CACHE_MAX) {
            tracing::warn!(error = %e, "image cache eviction failed");
        }
    });

    let library = Library::open(&data_dir.join("library.sqlite"))?;
    let settings = settings::load(&config_dir);

    let tokens: Arc<dyn TokenStore> = Arc::from(settings::token_store(&config_dir));
    let handle = app.clone();
    let tmdb = TmdbClient::new(
        cache.clone(),
        Arc::new(move |key: &str| {
            let _ = handle.emit_to(
                player::MAIN_LABEL,
                "cache:updated",
                serde_json::json!({ "key": key }),
            );
        }),
    )?;
    let (store, client) = (tokens.clone(), tmdb.clone());
    tauri::async_runtime::spawn_blocking(move || match store.get() {
        Ok(token) => client.set_token(token),
        Err(e) => tracing::warn!(error = %e, "could not load the saved token"),
    });

    Ok(commands::AppState {
        tmdb,
        cache,
        images,
        library,
        settings: Mutex::new(settings),
        tokens,
        config_dir,
        cache_dir,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "patina=info,patina_lib=info".into()),
        )
        .init();

    // The whole app shares two async workers; `runtime` stays alive until `run` returns.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("failed to build async runtime");
    tauri::async_runtime::set(runtime.handle().clone());

    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init());
    builder
        .manage(player::Throttle::default())
        .manage(player::Session::default())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol(commands::IMAGE_SCHEME, commands::image_protocol)
        .setup(|app| {
            let state = build_state(app.handle())?;
            app.manage(state);
            #[cfg(target_os = "android")]
            android::set_app(app.handle().clone());
            start_adblock(app.handle());
            #[cfg(target_os = "linux")]
            set_cache_model(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Resized(_) = event
                && let Err(e) = player::fit(window.app_handle(), None)
            {
                tracing::warn!(error = %e, "player fit failed");
            }
        })
        .invoke_handler(tauri::generate_handler![
            player_open,
            player_bounds,
            player_close,
            player_event,
            commands::get_layout,
            commands::get_rail,
            commands::get_rail_page,
            commands::get_hero,
            commands::get_details,
            commands::get_season,
            commands::get_genres,
            commands::search,
            commands::watchlist_add,
            commands::watchlist_remove,
            commands::watchlist_list,
            commands::watchlist_contains,
            commands::continue_upsert,
            commands::continue_progress,
            commands::continue_remove,
            commands::continue_list,
            commands::next_episode,
            commands::platform_info,
            commands::settings_get,
            commands::settings_set,
            commands::token_set,
            commands::token_status,
            commands::token_clear,
            commands::cache_clear,
            commands::open_external,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event
                && let Ok(dir) = app.path().app_cache_dir()
            {
                patina_core::adblock::clear_marker(&dir.join("adblock"));
            }
        });
}

/// Browsing needs no back/forward page cache; the document-viewer model trims WebKit's memory.
/// The player child webview shares this default context.
#[cfg(target_os = "linux")]
fn set_cache_model(app: &tauri::AppHandle) {
    use tauri::Manager;
    use webkit2gtk::{WebContextExt, WebViewExt};

    let Some(main) = app.get_webview_window("main") else {
        tracing::warn!("webkit cache model: main webview missing");
        return;
    };
    let result = main.with_webview(|pv| {
        if let Some(ctx) = pv.inner().context() {
            ctx.set_cache_model(webkit2gtk::CacheModel::DocumentViewer);
            tracing::info!("webkit cache model: document viewer");
        }
    });
    if let Err(e) = result {
        tracing::warn!(error = %e, "webkit cache model failed");
    }
}
