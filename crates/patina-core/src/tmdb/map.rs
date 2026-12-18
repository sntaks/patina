use serde_json::Value;

use crate::model::{
    Card, CastMember, Details, Episode, HeroItem, MediaKind, Season, SeasonSummary,
};

pub(crate) const RAIL_CAP: usize = 20;
/// TMDB rejects any page past 500, though `total_pages` can report more.
pub(crate) const MAX_PAGES: u32 = 500;
const CAST_CAP: usize = 10;

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn non_empty(v: &Value, key: &str) -> Option<String> {
    str_of(v, key).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn year_of(date: &str) -> Option<u16> {
    date.get(..4)?.parse().ok().filter(|&y| y > 0)
}

pub(crate) fn card_from(v: &Value, default_kind: Option<MediaKind>) -> Option<Card> {
    let media = match str_of(v, "media_type") {
        Some("movie") => MediaKind::Movie,
        Some("tv") => MediaKind::Tv,
        Some(_) => return None,
        None => default_kind?,
    };
    let (title_key, date_key) = match media {
        MediaKind::Movie => ("title", "release_date"),
        MediaKind::Tv => ("name", "first_air_date"),
    };
    Some(Card {
        id: v.get("id")?.as_u64()?,
        media,
        title: str_of(v, title_key)?.to_owned(),
        year: str_of(v, date_key).and_then(year_of),
        release_date: str_of(v, date_key)
            .filter(|d| d.len() == 10 && year_of(d).is_some())
            .map(str::to_owned),
        poster: non_empty(v, "poster_path"),
        backdrop: non_empty(v, "backdrop_path"),
        rating: v.get("vote_average").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        genre_ids: v
            .get("genre_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|g| g.as_u64().map(|g| g as u32))
                    .collect()
            })
            .unwrap_or_default(),
        rank: None,
    })
}

pub(crate) fn cards_from_results(v: &Value, kind: Option<MediaKind>, cap: usize) -> Vec<Card> {
    v.get("results")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|i| card_from(i, kind))
                .take(cap)
                .collect()
        })
        .unwrap_or_default()
}

/// `total_pages` clamped to 1..=MAX_PAGES; a response without it is a single page.
pub(crate) fn total_pages(v: &Value) -> u32 {
    v.get("total_pages")
        .and_then(Value::as_u64)
        .map_or(1, |n| n.clamp(1, u64::from(MAX_PAGES)) as u32)
}

/// Ranked rails show the numbered top this many; the rest is behind See all.
pub(crate) const RANKED: usize = 10;

pub(crate) fn set_ranks(cards: &mut [Card]) {
    for (i, c) in cards.iter_mut().take(RANKED).enumerate() {
        c.rank = Some(i as u8 + 1);
    }
}

pub(crate) fn pick_trailer(videos: &Value) -> Option<String> {
    let list = videos.get("results")?.as_array()?;
    let find = |ty: &str| {
        list.iter()
            .find(|v| str_of(v, "site") == Some("YouTube") && str_of(v, "type") == Some(ty))
            .and_then(|v| non_empty(v, "key"))
    };
    find("Trailer").or_else(|| find("Teaser"))
}

pub(crate) fn genres_from(v: &Value) -> Vec<(u32, String)> {
    v.get("genres")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|g| {
                    Some((g.get("id")?.as_u64()? as u32, str_of(g, "name")?.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn logo_from(images: &Value) -> Option<String> {
    images
        .get("logos")?
        .as_array()?
        .iter()
        .find_map(|l| non_empty(l, "file_path"))
}

pub(crate) fn hero_items(
    v: &Value,
    kind: MediaKind,
    genres: &[(u32, String)],
    count: usize,
) -> Vec<HeroItem> {
    let Some(results) = v.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|i| {
            let card = card_from(i, Some(kind))?;
            card.backdrop.as_ref()?;
            let names = card
                .genre_ids
                .iter()
                .filter_map(|id| genres.iter().find(|(g, _)| g == id).map(|(_, n)| n.clone()))
                .collect();
            Some(HeroItem {
                overview: str_of(i, "overview").unwrap_or_default().to_owned(),
                genres: names,
                logo: None,
                card,
            })
        })
        .take(count)
        .collect()
}

pub(crate) fn details_from(v: &Value, kind: MediaKind) -> Option<Details> {
    let mut card = card_from(v, Some(kind))?;
    let genres = genres_from(v);
    card.genre_ids = genres.iter().map(|(id, _)| *id).collect();
    let runtime = match kind {
        MediaKind::Movie => v.get("runtime").and_then(Value::as_u64),
        MediaKind::Tv => v
            .get("episode_run_time")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_u64),
    }
    .filter(|r| *r > 0)
    .map(|r| r as u32);
    let seasons = v
        .get("seasons")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let number = s.get("season_number")?.as_u64()? as u32;
                    (number > 0).then(|| SeasonSummary {
                        number,
                        episode_count: s.get("episode_count").and_then(Value::as_u64).unwrap_or(0)
                            as u32,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let cast = v
        .get("credits")
        .and_then(|c| c.get("cast"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    Some(CastMember {
                        name: str_of(m, "name")?.to_owned(),
                        character: str_of(m, "character").unwrap_or_default().to_owned(),
                        profile: non_empty(m, "profile_path"),
                    })
                })
                .take(CAST_CAP)
                .collect()
        })
        .unwrap_or_default();
    let imdb_id = v
        .get("external_ids")
        .and_then(|e| non_empty(e, "imdb_id"))
        .or_else(|| non_empty(v, "imdb_id"));
    Some(Details {
        overview: str_of(v, "overview").unwrap_or_default().to_owned(),
        runtime,
        seasons,
        genres: genres.into_iter().map(|(_, n)| n).collect(),
        cast,
        trailer_key: v.get("videos").and_then(pick_trailer),
        imdb_id,
        recommendations: v
            .get("recommendations")
            .map(|r| cards_from_results(r, Some(kind), RAIL_CAP))
            .unwrap_or_default(),
        card,
    })
}

pub(crate) fn season_from(v: &Value) -> Season {
    let episodes = v
        .get("episodes")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    Some(Episode {
                        number: e.get("episode_number")?.as_u64()? as u32,
                        name: str_of(e, "name").unwrap_or_default().to_owned(),
                        overview: str_of(e, "overview").unwrap_or_default().to_owned(),
                        still: non_empty(e, "still_path"),
                        runtime: e.get("runtime").and_then(Value::as_u64).map(|r| r as u32),
                        air_date: non_empty(e, "air_date"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Season {
        number: v.get("season_number").and_then(Value::as_u64).unwrap_or(0) as u32,
        episodes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MediaKind;
    use serde_json::Value;

    fn fx(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    const MOVIE_LIST: &str = include_str!("../../tests/fixtures/movie_list.json");
    const TV_LIST: &str = include_str!("../../tests/fixtures/tv_list.json");
    const SEARCH: &str = include_str!("../../tests/fixtures/search_multi.json");
    const TRENDING: &str = include_str!("../../tests/fixtures/trending_12.json");
    const VIDEOS: &str = include_str!("../../tests/fixtures/videos.json");
    const VIDEOS_TEASER: &str = include_str!("../../tests/fixtures/videos_teaser_only.json");
    const MOVIE_DETAILS: &str = include_str!("../../tests/fixtures/movie_details.json");
    const TV_DETAILS: &str = include_str!("../../tests/fixtures/tv_details.json");
    const SEASON: &str = include_str!("../../tests/fixtures/season.json");
    const IMAGES: &str = include_str!("../../tests/fixtures/images.json");
    const GENRES: &str = include_str!("../../tests/fixtures/genres.json");

    #[test]
    fn card_from_tmdb_with_null_paths() {
        let cards = cards_from_results(&fx(MOVIE_LIST), Some(MediaKind::Movie), 20);
        assert_eq!(cards.len(), 2, "item without id/title is skipped");
        let c = &cards[1];
        assert_eq!(c.id, 999);
        assert_eq!(c.year, None);
        assert_eq!(year_of("0000-00-00"), None);
        assert_eq!(c.poster, None);
        assert_eq!(c.backdrop, None);
        assert_eq!(c.rating, 0.0);
        let m = &cards[0];
        assert_eq!(m.year, Some(1999));
        assert_eq!(m.release_date.as_deref(), Some("1999-03-30"));
        assert!(cards.iter().all(|c| c.release_date.as_deref() != Some("")));
        assert_eq!(m.poster.as_deref(), Some("/m.jpg"));
        assert_eq!(m.genre_ids, vec![28, 878]);
    }

    #[test]
    fn tv_card_uses_name_and_first_air_date() {
        let cards = cards_from_results(&fx(TV_LIST), Some(MediaKind::Tv), 20);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].title, "Game of Thrones");
        assert_eq!(cards[0].year, Some(2011));
        assert_eq!(cards[0].media, MediaKind::Tv);
    }

    #[test]
    fn trailer_selection_prefers_trailer_over_teaser() {
        assert_eq!(pick_trailer(&fx(VIDEOS)).as_deref(), Some("trailer1"));
        assert_eq!(pick_trailer(&fx(VIDEOS_TEASER)).as_deref(), Some("teaser1"));
        assert_eq!(pick_trailer(&fx(r#"{"results":[]}"#)), None);
    }

    #[test]
    fn search_filters_people_and_unparseable() {
        let cards = cards_from_results(&fx(SEARCH), None, 20);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].media, MediaKind::Movie);
        assert_eq!(cards[1].media, MediaKind::Tv);
        assert_eq!(cards[1].title, "Game of Thrones");
    }

    #[test]
    fn trending_sets_rank_top10() {
        let mut cards = cards_from_results(&fx(TRENDING), Some(MediaKind::Movie), 20);
        assert_eq!(cards.len(), 12);
        set_ranks(&mut cards);
        assert_eq!(cards[0].rank, Some(1));
        assert_eq!(cards[9].rank, Some(10));
        assert_eq!(cards[10].rank, None);
    }

    #[test]
    fn rails_are_capped() {
        assert_eq!(
            cards_from_results(&fx(TRENDING), Some(MediaKind::Movie), 5).len(),
            5
        );
    }

    #[test]
    fn details_movie_maps_cast_trailer_imdb_recs() {
        let d = details_from(&fx(MOVIE_DETAILS), MediaKind::Movie).unwrap();
        assert_eq!(d.card.title, "The Matrix");
        assert_eq!(d.runtime, Some(136));
        assert_eq!(d.cast.len(), 10);
        assert_eq!(d.cast[1].profile, None);
        assert_eq!(d.trailer_key.as_deref(), Some("trailer1"));
        assert_eq!(d.imdb_id.as_deref(), Some("tt0133093"));
        assert_eq!(d.genres, vec!["Action", "Science Fiction"]);
        assert_eq!(d.recommendations.len(), 1);
        assert_eq!(d.recommendations[0].media, MediaKind::Movie);
    }

    #[test]
    fn details_tv_skips_specials_and_uses_episode_run_time() {
        let d = details_from(&fx(TV_DETAILS), MediaKind::Tv).unwrap();
        assert_eq!(d.runtime, Some(60));
        assert_eq!(d.seasons.len(), 2);
        assert_eq!(d.seasons[0].number, 1);
        assert_eq!(d.seasons[0].episode_count, 10);
        assert_eq!(d.imdb_id.as_deref(), Some("tt0944947"));
        assert_eq!(d.trailer_key, None);
    }

    #[test]
    fn season_maps_episodes_with_missing_fields() {
        let s = season_from(&fx(SEASON));
        assert_eq!(s.number, 1);
        assert_eq!(s.episodes.len(), 2);
        assert_eq!(s.episodes[0].still.as_deref(), Some("/s1.jpg"));
        assert_eq!(s.episodes[1].still, None);
        assert_eq!(s.episodes[1].runtime, None);
        assert_eq!(s.episodes[1].air_date, None);
    }

    #[test]
    fn hero_skips_items_without_backdrop_and_resolves_genres() {
        let genres = genres_from(&fx(GENRES));
        assert_eq!(
            genres,
            vec![
                (28, "Action".to_string()),
                (878, "Science Fiction".to_string())
            ]
        );
        let heroes = hero_items(&fx(MOVIE_LIST), MediaKind::Movie, &genres, 6);
        assert_eq!(heroes.len(), 1);
        assert_eq!(heroes[0].genres, vec!["Action", "Science Fiction"]);
        assert_eq!(heroes[0].overview, "A hacker.");
        assert_eq!(heroes[0].logo, None);
    }

    #[test]
    fn logo_takes_first_logo_path() {
        assert_eq!(logo_from(&fx(IMAGES)).as_deref(), Some("/logo1.png"));
        assert_eq!(logo_from(&fx(r#"{"logos":[]}"#)), None);
    }
}
