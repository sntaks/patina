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
fn player_event(app: AppHandle, webview: tauri::Webview, payload: serde_json::Value) {
    if webview.label() != player::PLAYER_LABEL {
        return;
    }
    if let Some(kind) = payload.get("patina").and_then(|k| k.as_str()) {
        if kind != "active" {
            tracing::info!(kind, "player control");
        }
        if !player::control(&app, kind) && kind != "active" {
            return;
        }
    } else {
        tracing::info!(%payload, "player event");
    }
    let _ = app.emit("player:event", payload);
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
        .plugin(tauri_plugin_opener::init())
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
