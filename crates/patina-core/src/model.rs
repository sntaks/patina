use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Movie,
    Tv,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayRequest {
    pub media: MediaKind,
    pub tmdb_id: u64,
    pub imdb_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub provider: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: u64,
    pub media: MediaKind,
    pub title: String,
    pub year: Option<u16>,
    /// Full `YYYY-MM-DD` release (movie) or first-air (TV) date. Absent in
    /// watchlist rows saved before it existed.
    #[serde(default)]
    pub release_date: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub rating: f32,
    pub genre_ids: Vec<u32>,
    pub rank: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeroItem {
    pub card: Card,
    pub overview: String,
    pub genres: Vec<String>,
    pub logo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "args", rename_all = "snake_case")]
pub enum RailKey {
    ContinueWatching,
    TrendingDay(MediaKind),
    TrendingWeek(MediaKind),
    Popular(MediaKind),
    TopRated(MediaKind),
    NowPlaying,
    OnTheAir,
    Genre(MediaKind, u32),
    Recommendations(MediaKind, u64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rail {
    pub key: RailKey,
    pub title: String,
    pub items: Vec<Card>,
}

/// One page of a rail's full list, for the paged "See all" and genre grids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RailPage {
    pub items: Vec<Card>,
    pub page: u32,
    pub total_pages: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Home,
    Movies,
    Tv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonSummary {
    pub number: u32,
    pub episode_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastMember {
    pub name: String,
    pub character: String,
    pub profile: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Details {
    pub card: Card,
    pub overview: String,
    pub runtime: Option<u32>,
    pub seasons: Vec<SeasonSummary>,
    pub genres: Vec<String>,
    pub cast: Vec<CastMember>,
    pub trailer_key: Option<String>,
    pub imdb_id: Option<String>,
    pub recommendations: Vec<Card>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Episode {
    pub number: u32,
    pub name: String,
    pub overview: String,
    pub still: Option<String>,
    pub runtime: Option<u32>,
    pub air_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Season {
    pub number: u32,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinueEntry {
    pub tmdb_id: u64,
    pub media: MediaKind,
    pub title: String,
    pub backdrop: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub provider: Option<String>,
    pub progress: Option<f32>,
    pub started_at: i64,
    pub updated_at: i64,
}
