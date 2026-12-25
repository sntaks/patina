use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use patina_core::cache::Cache;
use patina_core::error::AppError;
use patina_core::images::{ImageCache, content_type, evict_images};
use patina_core::library::Library;
use patina_core::model::{
    Card, ContinueEntry, Details, HeroItem, MediaKind, Page, PlayRequest, Rail, RailKey, RailPage,
    Season,
};
use patina_core::providers::{embed_url, provider, providers};
use patina_core::settings::{self, Settings, Token, TokenStore};
use patina_core::tmdb::{TmdbClient, page_layout};
use serde::Serialize;
use tauri::http::{Request, Response, StatusCode};
use tauri::{AppHandle, Manager, State, UriSchemeContext, UriSchemeResponder};
use tauri_plugin_opener::OpenerExt;

pub const IMAGE_SCHEME: &str = "patina-img";

pub struct AppState {
    pub tmdb: TmdbClient,
    pub cache: Cache,
    pub images: Arc<ImageCache>,
    pub library: Library,
    pub settings: Mutex<Settings>,
    pub tokens: Arc<dyn TokenStore>,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Storage(format!("background task failed: {e}")))?
}

/// `^tt\d{1,10}$`, ASCII digits only.
pub(crate) fn valid_imdb_id(s: &str) -> bool {
    s.strip_prefix("tt")
        .is_some_and(|d| (1..=10).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn validate_play_request(req: &PlayRequest) -> Result<(), AppError> {
    match &req.imdb_id {
        Some(id) if !valid_imdb_id(id) => Err(AppError::InvalidRequest("invalid imdb id".into())),
        _ => Ok(()),
    }
}

pub(crate) fn validate_settings(s: &Settings) -> Result<(), AppError> {
    let invalid = |m: String| Err(AppError::InvalidRequest(m));
    if provider(&s.default_provider).is_none() {
        return invalid(format!("unknown provider {}", s.default_provider));
    }
    if let Some(k) = s.provider_order.iter().find(|k| provider(k).is_none()) {
        return invalid(format!("unknown provider {k}"));
    }
    if s.auto_next_secs > 60 {
        return invalid("auto_next_secs must be 0 to 60".into());
    }
    let mut seen: Vec<&str> = s.provider_order.iter().map(String::as_str).collect();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() != s.provider_order.len() || seen.len() != providers().len() {
        return invalid("provider order must list every provider exactly once".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn get_layout(page: Page) -> Result<Vec<RailKey>, AppError> {
    Ok(page_layout(page))
}

#[tauri::command]
pub async fn get_rail(state: State<'_, AppState>, key: RailKey) -> Result<Rail, AppError> {
    if key == RailKey::ContinueWatching {
        return Err(AppError::InvalidRequest(
            "continue watching is served by continue_list".into(),
        ));
    }
    state.tmdb.rail(&key).await
}

#[tauri::command]
pub async fn get_rail_page(
    state: State<'_, AppState>,
    key: RailKey,
    page: u32,
) -> Result<RailPage, AppError> {
    state.tmdb.rail_page(&key, page).await
}

#[tauri::command]
pub async fn get_hero(
    state: State<'_, AppState>,
    media: MediaKind,
) -> Result<Vec<HeroItem>, AppError> {
    state.tmdb.hero(media).await
}

#[tauri::command]
pub async fn get_details(
    state: State<'_, AppState>,
    media: MediaKind,
    id: u64,
) -> Result<Details, AppError> {
    state.tmdb.details(media, id).await
}

#[tauri::command]
pub async fn get_season(
    state: State<'_, AppState>,
    id: u64,
    season: u32,
) -> Result<Season, AppError> {
    state.tmdb.season(id, season).await
}

#[tauri::command]
pub async fn get_genres(
    state: State<'_, AppState>,
    media: MediaKind,
) -> Result<Vec<(u32, String)>, AppError> {
    state.tmdb.genres(media).await
}

#[tauri::command]
pub async fn search(state: State<'_, AppState>, query: String) -> Result<Vec<Card>, AppError> {
    state.tmdb.search(&query).await
}

#[tauri::command]
pub async fn watchlist_add(state: State<'_, AppState>, card: Card) -> Result<(), AppError> {
    let lib = state.library.clone();
    blocking(move || lib.watchlist_add(&card)).await
}

#[tauri::command]
pub async fn watchlist_remove(
    state: State<'_, AppState>,
    media: MediaKind,
    id: u64,
) -> Result<(), AppError> {
    let lib = state.library.clone();
    blocking(move || lib.watchlist_remove(media, id)).await
}

#[tauri::command]
pub async fn watchlist_list(state: State<'_, AppState>) -> Result<Vec<Card>, AppError> {
    let lib = state.library.clone();
    blocking(move || lib.watchlist()).await
}

#[tauri::command]
pub async fn watchlist_contains(
    state: State<'_, AppState>,
    media: MediaKind,
    id: u64,
) -> Result<bool, AppError> {
    let lib = state.library.clone();
    blocking(move || lib.in_watchlist(media, id)).await
}

#[tauri::command]
pub async fn continue_upsert(
    state: State<'_, AppState>,
    entry: ContinueEntry,
) -> Result<(), AppError> {
    let lib = state.library.clone();
    blocking(move || lib.continue_upsert(entry)).await
}

#[tauri::command]
pub async fn continue_progress(
    state: State<'_, AppState>,
    media: MediaKind,
    id: u64,
    pct: f32,
) -> Result<(), AppError> {
    let lib = state.library.clone();
    blocking(move || lib.continue_progress(media, id, pct)).await
}

#[tauri::command]
pub async fn continue_remove(
    state: State<'_, AppState>,
    media: MediaKind,
    id: u64,
) -> Result<(), AppError> {
    let lib = state.library.clone();
    blocking(move || lib.continue_remove(media, id)).await
}

#[tauri::command]
pub async fn continue_list(state: State<'_, AppState>) -> Result<Vec<ContinueEntry>, AppError> {
    let lib = state.library.clone();
    blocking(move || lib.continue_list()).await
}

#[tauri::command]
pub async fn next_episode(
    state: State<'_, AppState>,
    id: u64,
    season: u32,
    episode: u32,
) -> Result<Option<(u32, u32)>, AppError> {
    let details = state.tmdb.details(MediaKind::Tv, id).await?;
    Ok(patina_core::episodes::next_episode(
        &details.seasons,
        season,
        episode,
    ))
}

#[derive(Serialize)]
pub struct PlatformInfo {
    /// The guarded in-app player: a child webview on desktop, a native
    /// WebView on Android, if the installed one is recent enough.
    embedded_playback: bool,
}

#[tauri::command]
pub async fn platform_info(app: AppHandle) -> Result<PlatformInfo, AppError> {
    #[cfg(target_os = "android")]
    let embedded_playback = crate::android::supported(&app).await?;
    #[cfg(not(target_os = "android"))]
    let embedded_playback = {
        let _ = app;
        cfg!(desktop)
    };
    Ok(PlatformInfo { embedded_playback })
}

#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> Result<Settings, AppError> {
    Ok(lock_settings(&state).clone())
}

#[tauri::command]
pub async fn settings_set(state: State<'_, AppState>, settings: Settings) -> Result<(), AppError> {
    validate_settings(&settings)?;
    let dir = state.config_dir.clone();
    let to_save = settings.clone();
    blocking(move || settings::save(&dir, &to_save)).await?;
    *lock_settings(&state) = settings;
    Ok(())
}

fn lock_settings<'a>(state: &'a State<'_, AppState>) -> std::sync::MutexGuard<'a, Settings> {
    state.settings.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub async fn token_set(state: State<'_, AppState>, token: String) -> Result<(), AppError> {
    let token = token.trim().to_owned();
    if token.is_empty() {
        return Err(AppError::InvalidRequest("token is empty".into()));
    }
    state.tmdb.validate_token(&token).await?;
    let tokens = state.tokens.clone();
    let to_store = token.clone();
    blocking(move || tokens.set(&to_store)).await?;
    state.tmdb.set_token(Some(Token::new(token)));
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenStatus {
    Connected,
    Missing,
    Locked,
}

#[tauri::command]
pub async fn token_status(state: State<'_, AppState>) -> Result<TokenStatus, AppError> {
    let tokens = state.tokens.clone();
    let tmdb = state.tmdb.clone();
    blocking(move || match tokens.get() {
        Ok(Some(token)) => {
            tmdb.set_token(Some(token));
            Ok(TokenStatus::Connected)
        }
        Ok(None) => Ok(TokenStatus::Missing),
        Err(AppError::KeyringLocked) => Ok(TokenStatus::Locked),
        Err(e) => Err(e),
    })
    .await
}

#[tauri::command]
pub async fn token_clear(state: State<'_, AppState>) -> Result<(), AppError> {
    let tokens = state.tokens.clone();
    blocking(move || tokens.clear()).await?;
    state.tmdb.set_token(None);
    Ok(())
}

#[tauri::command]
pub async fn cache_clear(state: State<'_, AppState>) -> Result<u64, AppError> {
    let cache = state.cache.clone();
    let img_root = state.cache_dir.join("img");
    blocking(move || {
        let responses = cache.clear();
        let images = match evict_images(&img_root, 0) {
            Ok(n) => n,
            Err(e) => {
                tracing::warn!(error = %e, "image cache clear failed");
                0
            }
        };
        Ok(responses + images)
    })
    .await
}

#[tauri::command]
pub async fn open_external(
    app: AppHandle,
    state: State<'_, AppState>,
    req: PlayRequest,
) -> Result<(), AppError> {
    validate_play_request(&req)?;
    let key = req
        .provider
        .clone()
        .unwrap_or_else(|| lock_settings(&state).default_provider.clone());
    let p = provider(&key)
        .ok_or_else(|| AppError::InvalidRequest(format!("unknown provider {key}")))?;
    let url = embed_url(p, &req)?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| AppError::Storage(format!("cannot open browser: {e}")))
}

fn reply(status: StatusCode, body: Vec<u8>, content_type: &str) -> Response<Vec<u8>> {
    let mut builder = Response::builder()
        .status(status)
        .header("Content-Type", content_type);
    if status == StatusCode::OK {
        builder = builder.header("Cache-Control", "max-age=31536000, immutable");
    }
    builder.body(body).unwrap_or_default()
}

fn status_for(e: &AppError) -> StatusCode {
    match e {
        AppError::InvalidRequest(_) => StatusCode::BAD_REQUEST,
        AppError::Tmdb { status: 404 } => StatusCode::NOT_FOUND,
        _ => StatusCode::BAD_GATEWAY,
    }
}

/// `/{size}/{file}`; rejects anything with more or fewer segments.
fn parse_image_path(path: &str) -> Option<(&str, &str)> {
    let (size, file) = path.strip_prefix('/')?.split_once('/')?;
    (!size.is_empty() && !file.is_empty() && !file.contains('/')).then_some((size, file))
}

pub fn image_protocol(
    ctx: UriSchemeContext<'_, tauri::Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let images = ctx
        .app_handle()
        .try_state::<AppState>()
        .map(|s| s.images.clone());
    let path = request.uri().path().to_owned();
    tauri::async_runtime::spawn(async move {
        let response = match (images, parse_image_path(&path)) {
            (Some(images), Some((size, file))) => {
                match images.get(size, &format!("/{file}")).await {
                    Ok(bytes) => reply(StatusCode::OK, bytes, content_type(file)),
                    Err(e) => {
                        tracing::debug!(error = %e, "image request failed");
                        reply(status_for(&e), Vec::new(), "text/plain")
                    }
                }
            }
            (None, _) => reply(StatusCode::SERVICE_UNAVAILABLE, Vec::new(), "text/plain"),
            _ => reply(StatusCode::BAD_REQUEST, Vec::new(), "text/plain"),
        };
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use patina_core::providers::providers;

    #[test]
    fn imdb_id_validation() {
        assert!(valid_imdb_id("tt0111161"));
        assert!(valid_imdb_id("tt1"));
        assert!(valid_imdb_id("tt1234567890"));
        assert!(!valid_imdb_id(""));
        assert!(!valid_imdb_id("tt"));
        assert!(!valid_imdb_id("tt12345678901"));
        assert!(!valid_imdb_id("TT0111161"));
        assert!(!valid_imdb_id("0111161"));
        assert!(!valid_imdb_id("tt01a1"));
        assert!(!valid_imdb_id("tt0111161/../x"));
        assert!(!valid_imdb_id("tt0111161\n"));
        assert!(!valid_imdb_id("tt\u{0661}"));
    }

    #[test]
    fn settings_validation_rejects_unknown_provider() {
        assert!(validate_settings(&Settings::default()).is_ok());
        let s = Settings {
            default_provider: "nope".into(),
            ..Settings::default()
        };
        assert!(matches!(
            validate_settings(&s),
            Err(AppError::InvalidRequest(_))
        ));
        let s = Settings {
            auto_next_secs: 61,
            ..Settings::default()
        };
        assert!(matches!(
            validate_settings(&s),
            Err(AppError::InvalidRequest(_))
        ));
        let mut s = Settings::default();
        s.provider_order[0] = "nope".into();
        assert!(matches!(
            validate_settings(&s),
            Err(AppError::InvalidRequest(_))
        ));
    }

    #[test]
    fn settings_validation_requires_permutation() {
        let all: Vec<String> = providers().iter().map(|p| p.key.to_string()).collect();
        let mut reversed = all.clone();
        reversed.reverse();
        let ok = Settings {
            provider_order: reversed,
            ..Settings::default()
        };
        assert!(validate_settings(&ok).is_ok());
        let missing = Settings {
            provider_order: all[1..].to_vec(),
            ..Settings::default()
        };
        assert!(validate_settings(&missing).is_err());
        let mut dup = all.clone();
        dup[1] = dup[0].clone();
        let dup = Settings {
            provider_order: dup,
            ..Settings::default()
        };
        assert!(validate_settings(&dup).is_err());
        let mut extra = all;
        extra.push(extra[0].clone());
        let extra = Settings {
            provider_order: extra,
            ..Settings::default()
        };
        assert!(validate_settings(&extra).is_err());
    }
}
