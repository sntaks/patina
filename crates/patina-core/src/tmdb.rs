mod map;

use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::Semaphore;
use url::Url;

use crate::cache::Cache;
use crate::error::AppError;
use crate::model::{Card, Details, HeroItem, MediaKind, Page, Rail, RailKey, RailPage, Season};
use crate::settings::Token;

const BASE_URL: &str = "https://api.themoviedb.org/3";
const LANGUAGE: &str = "en-US";
const REGION: &str = "KE";
const MAX_CONCURRENT: usize = 8;
const HERO_COUNT: usize = 6;

const HOUR: u64 = 3600;
const TTL_TRENDING: Duration = Duration::from_secs(3 * HOUR);
const TTL_POPULAR: Duration = Duration::from_secs(6 * HOUR);
const TTL_NOW_PLAYING: Duration = Duration::from_secs(12 * HOUR);
const TTL_DAY: Duration = Duration::from_secs(24 * HOUR);
const TTL_GENRE_LIST: Duration = Duration::from_secs(7 * 24 * HOUR);
const TTL_SEARCH: Duration = Duration::from_secs(HOUR);

type Query = Vec<(String, String)>;
type RailRequest = (String, Vec<(&'static str, String)>);

fn kind_path(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Movie => "movie",
        MediaKind::Tv => "tv",
    }
}

impl RailKey {
    pub fn cache_key(&self) -> String {
        match self {
            RailKey::ContinueWatching => "rail:continue_watching".into(),
            RailKey::TrendingDay(k) => format!("rail:trending_day:{}", kind_path(*k)),
            RailKey::TrendingWeek(k) => format!("rail:trending_week:{}", kind_path(*k)),
            RailKey::Popular(k) => format!("rail:popular:{}", kind_path(*k)),
            RailKey::TopRated(k) => format!("rail:top_rated:{}", kind_path(*k)),
            RailKey::NowPlaying => "rail:now_playing".into(),
            RailKey::OnTheAir => "rail:on_the_air".into(),
            RailKey::Genre(k, g) => format!("rail:genre:{}:{g}", kind_path(*k)),
            RailKey::Recommendations(k, id) => format!("rail:recs:{}:{id}", kind_path(*k)),
        }
    }

    pub fn ttl(&self) -> Duration {
        match self {
            RailKey::ContinueWatching => Duration::ZERO,
            RailKey::TrendingDay(_) | RailKey::TrendingWeek(_) => TTL_TRENDING,
            RailKey::Popular(_) | RailKey::OnTheAir => TTL_POPULAR,
            RailKey::NowPlaying => TTL_NOW_PLAYING,
            RailKey::TopRated(_) | RailKey::Genre(..) | RailKey::Recommendations(..) => TTL_DAY,
        }
    }

    fn media_kind(&self) -> Option<MediaKind> {
        match self {
            RailKey::ContinueWatching => None,
            RailKey::TrendingDay(k)
            | RailKey::TrendingWeek(k)
            | RailKey::Popular(k)
            | RailKey::TopRated(k)
            | RailKey::Genre(k, _)
            | RailKey::Recommendations(k, _) => Some(*k),
            RailKey::NowPlaying => Some(MediaKind::Movie),
            RailKey::OnTheAir => Some(MediaKind::Tv),
        }
    }

    /// TMDB path and extra (non-language) query for this rail.
    fn request(&self) -> Result<RailRequest, AppError> {
        Ok(match self {
            RailKey::ContinueWatching => {
                return Err(AppError::InvalidRequest(
                    "continue watching is served by the library".into(),
                ));
            }
            RailKey::TrendingDay(k) => (format!("/trending/{}/day", kind_path(*k)), vec![]),
            RailKey::TrendingWeek(k) => (format!("/trending/{}/week", kind_path(*k)), vec![]),
            RailKey::Popular(k) => (format!("/{}/popular", kind_path(*k)), vec![]),
            RailKey::TopRated(k) => (format!("/{}/top_rated", kind_path(*k)), vec![]),
            RailKey::NowPlaying => ("/movie/now_playing".into(), vec![("region", REGION.into())]),
            RailKey::OnTheAir => ("/tv/on_the_air".into(), vec![]),
            RailKey::Genre(k, g) => (
                format!("/discover/{}", kind_path(*k)),
                vec![
                    ("with_genres", g.to_string()),
                    ("sort_by", "popularity.desc".into()),
                ],
            ),
            RailKey::Recommendations(k, id) => {
                (format!("/{}/{id}/recommendations", kind_path(*k)), vec![])
            }
        })
    }
}

pub fn page_layout(page: Page) -> Vec<RailKey> {
    use MediaKind::{Movie, Tv};
    let genre_rails = |kind, ids: [u32; 4]| ids.map(|g| RailKey::Genre(kind, g));
    match page {
        Page::Home => vec![
            RailKey::ContinueWatching,
            RailKey::TrendingDay(Movie),
            RailKey::TrendingWeek(Movie),
            RailKey::Popular(Movie),
            RailKey::TopRated(Movie),
            RailKey::NowPlaying,
            RailKey::TrendingDay(Tv),
            RailKey::TopRated(Tv),
            RailKey::OnTheAir,
            RailKey::Genre(Movie, 28),
            RailKey::Genre(Movie, 35),
            RailKey::Genre(Movie, 27),
        ],
        Page::Movies => [
            RailKey::TrendingDay(Movie),
            RailKey::Popular(Movie),
            RailKey::TopRated(Movie),
        ]
        .into_iter()
        .chain(genre_rails(Movie, [28, 35, 18, 878]))
        .collect(),
        Page::Tv => [
            RailKey::TrendingDay(Tv),
            RailKey::Popular(Tv),
            RailKey::TopRated(Tv),
        ]
        .into_iter()
        .chain(genre_rails(Tv, [18, 35, 80, 10765]))
        .collect(),
    }
}

fn media_label(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Movie => "Movies",
        MediaKind::Tv => "TV",
    }
}

pub fn rail_title(key: &RailKey, genres: &[(u32, String)]) -> String {
    match key {
        RailKey::ContinueWatching => "Continue Watching".into(),
        RailKey::TrendingDay(k) => format!("Trending {} Today", media_label(*k)),
        RailKey::TrendingWeek(k) => format!("Trending {} This Week", media_label(*k)),
        RailKey::Popular(k) => format!("Popular {}", media_label(*k)),
        RailKey::TopRated(k) => format!("Top Rated {}", media_label(*k)),
        RailKey::NowPlaying => "Now Playing".into(),
        RailKey::OnTheAir => "New Episodes".into(),
        RailKey::Genre(_, id) => genres
            .iter()
            .find(|(g, _)| g == id)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| "Genre".into()),
        RailKey::Recommendations(..) => "More Like This".into(),
    }
}

/// Cache key: path plus sorted non-secret query params. Never contains the token.
fn cache_key(path: &str, query: &Query) -> String {
    let mut q: Vec<_> = query.iter().collect();
    q.sort();
    let q: Vec<String> = q.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("tmdb:{path}?{}", q.join("&"))
}

fn with_language(extra: Vec<(&str, String)>) -> Query {
    std::iter::once(("language".to_owned(), LANGUAGE.to_owned()))
        .chain(extra.into_iter().map(|(k, v)| (k.to_owned(), v)))
        .collect()
}

struct Inner {
    http: reqwest::Client,
    token: RwLock<Option<Token>>,
    permits: Semaphore,
}

#[derive(Clone)]
pub struct TmdbClient {
    inner: Arc<Inner>,
    cache: Cache,
    on_refresh: Arc<dyn Fn(&str) + Send + Sync>,
}

impl TmdbClient {
    pub fn new(
        cache: Cache,
        on_refresh: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> Result<Self, AppError> {
        let http = crate::http::client_builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| AppError::Network(e.without_url().to_string()))?;
        Ok(Self {
            inner: Arc::new(Inner {
                http,
                token: RwLock::new(None),
                permits: Semaphore::new(MAX_CONCURRENT),
            }),
            cache,
            on_refresh,
        })
    }

    pub fn set_token(&self, token: Option<Token>) {
        *self.inner.token.write().unwrap_or_else(|e| e.into_inner()) = token;
    }

    fn current_token(inner: &Inner) -> Result<Token, AppError> {
        inner
            .token
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or(AppError::NoToken)
    }

    async fn get_json(&self, path: &str, query: Query, ttl: Duration) -> Result<Value, AppError> {
        let key = cache_key(path, &query);
        let inner = self.inner.clone();
        let path = path.to_owned();
        let on_refresh = self.on_refresh.clone();
        self.cache
            .get_or_fetch(
                &key,
                ttl,
                move || async move {
                    let token = Self::current_token(&inner)?;
                    send(&inner, &token, &path, &query).await
                },
                move |k| on_refresh(k),
            )
            .await
    }

    pub async fn validate_token(&self, token: &str) -> Result<(), AppError> {
        send(
            &self.inner,
            &Token::new(token.to_owned()),
            "/authentication",
            &Vec::new(),
        )
        .await
        .map(|_| ())
    }

    pub async fn genres(&self, kind: MediaKind) -> Result<Vec<(u32, String)>, AppError> {
        let path = format!("/genre/{}/list", kind_path(kind));
        let v = self
            .get_json(&path, with_language(vec![]), TTL_GENRE_LIST)
            .await?;
        Ok(map::genres_from(&v))
    }

    /// Raw TMDB response for one page of a rail. Page 1 sends no `page` param, so its
    /// cache key is the same one the rails have always used.
    async fn rail_json(&self, key: &RailKey, page: u32) -> Result<Value, AppError> {
        if !(1..=map::MAX_PAGES).contains(&page) {
            return Err(AppError::InvalidRequest(format!(
                "page must be 1..={}",
                map::MAX_PAGES
            )));
        }
        let (path, mut extra) = key.request()?;
        if page > 1 {
            extra.push(("page", page.to_string()));
        }
        self.get_json(&path, with_language(extra), key.ttl()).await
    }

    pub async fn rail_page(&self, key: &RailKey, page: u32) -> Result<RailPage, AppError> {
        let v = self.rail_json(key, page).await?;
        Ok(RailPage {
            items: map::cards_from_results(&v, key.media_kind(), map::RAIL_CAP),
            page,
            total_pages: map::total_pages(&v),
        })
    }

    pub async fn rail(&self, key: &RailKey) -> Result<Rail, AppError> {
        let v = self.rail_json(key, 1).await?;
        let mut items = map::cards_from_results(&v, key.media_kind(), map::RAIL_CAP);
        if matches!(key, RailKey::TrendingDay(_) | RailKey::TrendingWeek(_)) {
            // Unranked posters after the numbered ones would render at a different size.
            items.truncate(map::RANKED);
            map::set_ranks(&mut items);
        }
        let genres = match key {
            RailKey::Genre(k, _) => self.genres(*k).await.unwrap_or_default(),
            _ => Vec::new(),
        };
        Ok(Rail {
            key: key.clone(),
            title: rail_title(key, &genres),
            items,
        })
    }

    pub async fn hero(&self, kind: MediaKind) -> Result<Vec<HeroItem>, AppError> {
        let path = format!("/trending/{}/day", kind_path(kind));
        let v = self
            .get_json(&path, with_language(vec![]), TTL_TRENDING)
            .await?;
        let genres = self.genres(kind).await.unwrap_or_default();
        let mut items = map::hero_items(&v, kind, &genres, HERO_COUNT);
        let mut tasks = tokio::task::JoinSet::new();
        for (i, item) in items.iter().enumerate() {
            let client = self.clone();
            let id = item.card.id;
            tasks.spawn(async move { (i, client.logo(kind, id).await) });
        }
        while let Some(joined) = tasks.join_next().await {
            if let Ok((i, logo)) = joined {
                items[i].logo = logo;
            }
        }
        Ok(items)
    }

    /// A failed lookup is `None`, never an error.
    async fn logo(&self, kind: MediaKind, id: u64) -> Option<String> {
        let path = format!("/{}/{id}/images", kind_path(kind));
        let query = vec![("include_image_language".to_owned(), "en,null".to_owned())];
        let v = self.get_json(&path, query, TTL_DAY).await.ok()?;
        map::logo_from(&v)
    }

    pub async fn details(&self, kind: MediaKind, id: u64) -> Result<Details, AppError> {
        let path = format!("/{}/{id}", kind_path(kind));
        let query = with_language(vec![(
            "append_to_response",
            "external_ids,credits,videos,recommendations".into(),
        )]);
        let v = self.get_json(&path, query, TTL_DAY).await?;
        map::details_from(&v, kind)
            .ok_or_else(|| AppError::Upstream("unexpected TMDB details response".into()))
    }

    pub async fn season(&self, tv_id: u64, season: u32) -> Result<Season, AppError> {
        let path = format!("/tv/{tv_id}/season/{season}");
        let v = self.get_json(&path, with_language(vec![]), TTL_DAY).await?;
        Ok(map::season_from(&v))
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Card>, AppError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let q = with_language(vec![
            ("query", query.to_owned()),
            ("include_adult", "false".into()),
        ]);
        let v = self.get_json("/search/multi", q, TTL_SEARCH).await?;
        Ok(map::cards_from_results(&v, None, map::RAIL_CAP))
    }
}

async fn send(inner: &Inner, token: &Token, path: &str, query: &Query) -> Result<Value, AppError> {
    let secret = token.expose();
    let bearer = secret.starts_with("eyJ");
    let mut url = Url::parse(&format!("{BASE_URL}{path}"))
        .map_err(|e| AppError::InvalidRequest(e.to_string()))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.extend_pairs(query.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        if !bearer {
            pairs.append_pair("api_key", secret);
        }
    }
    let _permit = inner
        .permits
        .acquire()
        .await
        .map_err(|_| AppError::Network("request limiter closed".into()))?;
    let mut req = inner.http.get(url);
    if bearer {
        req = req.bearer_auth(secret);
    }
    let net = |e: reqwest::Error| AppError::Network(e.without_url().to_string());
    let resp = req.send().await.map_err(net)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::Tmdb {
            status: status.as_u16(),
        });
    }
    resp.json::<Value>().await.map_err(|e| {
        if e.is_decode() {
            AppError::Upstream(e.without_url().to_string())
        } else {
            net(e)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use MediaKind::{Movie, Tv};

    fn client() -> TmdbClient {
        TmdbClient::new(Cache::open_in_memory().unwrap(), Arc::new(|_| {})).unwrap()
    }

    #[tokio::test]
    async fn search_blank_is_empty_without_token_nonblank_needs_one() {
        let c = client();
        assert!(c.search("   ").await.unwrap().is_empty());
        assert!(matches!(c.search("matrix").await, Err(AppError::NoToken)));
    }

    #[tokio::test]
    async fn warm_cache_served_without_token() {
        let c = client();
        let key = RailKey::Popular(Movie);
        let (path, extra) = key.request().unwrap();
        let ck = cache_key(&path, &with_language(extra));
        let body = r#"{"results":[{"id":1,"title":"A","release_date":"2020-01-01"}]}"#;
        c.cache
            .get_or_fetch(
                &ck,
                key.ttl(),
                || async { Ok(serde_json::from_str(body).unwrap()) },
                |_| {},
            )
            .await
            .unwrap();
        let rail = c.rail(&key).await.unwrap();
        assert_eq!(rail.items.len(), 1);
        assert!(matches!(
            c.rail(&RailKey::TopRated(Movie)).await,
            Err(AppError::NoToken)
        ));
    }

    #[tokio::test]
    async fn continue_watching_is_invalid_request_even_with_token() {
        let c = client();
        c.set_token(Some(Token::new("k".into())));
        let r = c.rail(&RailKey::ContinueWatching).await;
        assert!(matches!(r, Err(AppError::InvalidRequest(_))));
    }

    #[tokio::test]
    async fn rail_page_one_shares_the_rail_cache_and_later_pages_add_page_param() {
        let c = client();
        let key = RailKey::Genre(Movie, 28);
        let (path, extra) = key.request().unwrap();
        let page1 = cache_key(&path, &with_language(extra.clone()));
        assert!(!page1.contains("page="));
        let mut extra2 = extra;
        extra2.push(("page", "2".into()));
        let page2 = cache_key(&path, &with_language(extra2));
        assert!(page2.contains("page=2&") && page2.ends_with("with_genres=28"));

        let body = r#"{"page":2,"total_pages":900,"results":[{"id":7,"title":"B"}]}"#;
        c.cache
            .get_or_fetch(
                &page2,
                key.ttl(),
                || async { Ok(serde_json::from_str(body).unwrap()) },
                |_| {},
            )
            .await
            .unwrap();
        let p = c.rail_page(&key, 2).await.unwrap();
        assert_eq!((p.page, p.total_pages, p.items.len()), (2, 500, 1));
        assert!(matches!(c.rail_page(&key, 1).await, Err(AppError::NoToken)));
    }

    #[tokio::test]
    async fn trending_rail_is_the_ranked_top_ten_but_its_pages_are_full() {
        let c = client();
        let key = RailKey::TrendingWeek(Tv);
        let (path, extra) = key.request().unwrap();
        let results: Vec<String> = (1..=20)
            .map(|i| format!(r#"{{"id":{i},"name":"S{i}","media_type":"tv"}}"#))
            .collect();
        let body = format!(r#"{{"total_pages":3,"results":[{}]}}"#, results.join(","));
        c.cache
            .get_or_fetch(
                &cache_key(&path, &with_language(extra)),
                key.ttl(),
                || async move { Ok(serde_json::from_str(&body).unwrap()) },
                |_| {},
            )
            .await
            .unwrap();
        let rail = c.rail(&key).await.unwrap();
        assert_eq!(rail.items.len(), 10);
        assert!(rail.items.iter().all(|i| i.rank.is_some()));
        assert_eq!(c.rail_page(&key, 1).await.unwrap().items.len(), 20);
    }

    #[tokio::test]
    async fn rail_page_rejects_out_of_range_pages() {
        let c = client();
        c.set_token(Some(Token::new("k".into())));
        let key = RailKey::Popular(Movie);
        for page in [0, 501] {
            assert!(matches!(
                c.rail_page(&key, page).await,
                Err(AppError::InvalidRequest(_))
            ));
        }
        assert!(matches!(
            c.rail_page(&RailKey::ContinueWatching, 1).await,
            Err(AppError::InvalidRequest(_))
        ));
    }

    #[test]
    fn cache_key_sorts_params_and_has_no_secret() {
        let q = with_language(vec![("region", "KE".into())]);
        let k = cache_key("/movie/now_playing", &q);
        assert_eq!(k, "tmdb:/movie/now_playing?language=en-US&region=KE");
    }

    #[test]
    fn rail_key_serializes_tagged_and_titles() {
        let v = serde_json::to_value(RailKey::Genre(Movie, 28)).unwrap();
        assert_eq!(v["kind"], "genre");
        let genres = vec![(28, "Action".to_string())];
        assert_eq!(rail_title(&RailKey::Genre(Movie, 28), &genres), "Action");
        assert_eq!(
            rail_title(&RailKey::TrendingDay(Tv), &[]),
            "Trending TV Today"
        );
    }
}
