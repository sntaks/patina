mod content_filter;
mod player;

use patina_core::error::AppError;
use patina_core::guard::allowlist_for;
use patina_core::model::PlayRequest;
use patina_core::providers::{embed_url, provider};
use player::Inset;
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
async fn player_open(app: AppHandle, req: PlayRequest, inset: Inset) -> Result<String, AppError> {
    let key = req
        .provider
        .clone()
        .unwrap_or_else(|| patina_core::providers::providers()[0].key.to_owned());
    let p = provider(&key)
        .ok_or_else(|| AppError::InvalidRequest(format!("unknown provider {key}")))?;
    let url = embed_url(p, &req)?;
    player::open(&app, url.clone(), allowlist_for(p), inset)?;
    Ok(url)
}

#[tauri::command]
async fn player_bounds(app: AppHandle, inset: Inset) -> Result<(), AppError> {
    player::fit(&app, Some(inset))
}

#[tauri::command]
async fn player_close(app: AppHandle) {
    player::close(&app);
}

#[tauri::command]
fn player_event(
    app: AppHandle,
    webview: tauri::Webview,
    throttle: tauri::State<'_, player::Throttle>,
    payload: serde_json::Value,
) {
    if webview.label() != player::PLAYER_LABEL {
        return;
    }
    let now = std::time::Instant::now();
    if let Some(kind) = payload.get("patina") {
        let Some(c) = kind.as_str().and_then(player::Control::parse) else {
            return;
        };
        if throttle.allow_control(c, now) && player::control(&app, c) {
            let _ = app.emit_to(
                player::MAIN_LABEL,
                "player:event",
                serde_json::json!({ "patina": kind }),
            );
        }
        return;
    }
    let text = payload.to_string();
    if !throttle.allow_provider(player::provider_bucket(&payload), text.len(), now) {
        return;
    }
    tracing::debug!(payload = %text.chars().take(300).collect::<String>(), "player event");
    let _ = app.emit_to(player::MAIN_LABEL, "player:event", payload);
}

/// Reuses yesterday's compiled filter at once, then refreshes the lists and
/// recompiles in the background.
fn start_adblock(app: &AppHandle) {
    if !content_filter::SUPPORTED {
        return;
    }
    let Ok(lists_dir) = app.path().app_cache_dir().map(|d| d.join("adblock")) else {
        tracing::warn!("adblock: no cache dir");
        return;
    };
    let loaded = content_filter::load_or_compile(app, None);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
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
        // Reaching here means conversion did not abort the process.
        patina_core::adblock::clear_marker(&lists_dir);
        match rules {
            Ok(Ok((json, count))) => {
                tracing::info!(
                    rules = count,
                    ms = started.elapsed().as_millis() as u64,
                    "adblock: lists converted"
                );
                content_filter::load_or_compile(&app, Some(json));
            }
            Ok(Err(e)) => tracing::warn!(error = %e, "adblock: conversion failed"),
            Err(e) => tracing::warn!(error = %e, "adblock: conversion task failed"),
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "patina=info,patina_lib=info".into()),
        )
        .init();

    tauri::Builder::default()
        .manage(player::Throttle::default())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            start_adblock(app.handle());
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
            player_event
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
