use crate::error::AppError;
use crate::model::{MediaKind, PlayRequest};

pub const ACCENT_HEX: &str = "e8a33d";

pub struct Provider {
    pub key: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub movie_path: &'static str,
    pub tv_path: &'static str,
    pub params: &'static [(&'static str, &'static str)],
}

/// Ordered by availability from the Task 2 spike (docs/spike-results.md):
/// working providers first.
static PROVIDERS: [Provider; 7] = [
    Provider {
        key: "vidcore",
        name: "VidCore",
        base_url: "https://vidcore.io",
        movie_path: "/movie/{id}",
        tv_path: "/tv/{id}/{season}/{episode}",
        params: &[],
    },
    Provider {
        key: "vidrock",
        name: "VidRock",
        base_url: "https://vidrock.net",
        movie_path: "/movie/{id}",
        tv_path: "/tv/{id}/{season}/{episode}",
        params: &[],
    },
    Provider {
        key: "vixsrc",
        name: "VixSRC",
        base_url: "https://vixsrc.to",
        movie_path: "/movie/{id}",
        tv_path: "/tv/{id}/{season}/{episode}",
        params: &[("primaryColor", ACCENT_HEX), ("autoplay", "false")],
    },
    Provider {
        key: "vidfast",
        name: "VidFast",
        base_url: "https://vidfast.pro",
        movie_path: "/movie/{id}",
        tv_path: "/tv/{id}/{season}/{episode}",
        params: &[("theme", ACCENT_HEX), ("autoPlay", "false")],
    },
    Provider {
        key: "vidsrc_mov",
        name: "VidSrc",
        base_url: "https://vidsrc.mov",
        movie_path: "/embed/movie/{id}",
        tv_path: "/embed/tv/{id}/{s}/{e}",
        params: &[],
    },
    Provider {
        key: "vsembed",
        name: "VidSrc",
        base_url: "https://vsembed.ru",
        movie_path: "/embed/movie/{id}",
        tv_path: "/embed/tv/{id}/{season}/{episode}",
        params: &[],
    },
    Provider {
        key: "vidking",
        name: "VidKing",
        base_url: "https://www.vidking.net",
        movie_path: "/embed/movie/{id}",
        tv_path: "/embed/tv/{id}/{season}/{episode}",
        params: &[("color", ACCENT_HEX), ("autoPlay", "false")],
    },
];

pub fn providers() -> &'static [Provider] {
    &PROVIDERS
}

pub fn provider(key: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.key == key)
}

pub fn embed_url(p: &Provider, req: &PlayRequest) -> Result<String, AppError> {
    let path = match req.media {
        MediaKind::Movie => {
            let id = req
                .imdb_id
                .clone()
                .unwrap_or_else(|| req.tmdb_id.to_string());
            p.movie_path.replace("{id}", &id)
        }
        MediaKind::Tv => {
            let (Some(season), Some(episode)) = (req.season, req.episode) else {
                return Err(AppError::InvalidRequest(
                    "season and episode are required for TV".into(),
                ));
            };
            let (season, episode) = (season.to_string(), episode.to_string());
            p.tv_path
                .replace("{id}", &req.tmdb_id.to_string())
                .replace("{season}", &season)
                .replace("{episode}", &episode)
                .replace("{s}", &season)
                .replace("{e}", &episode)
        }
    };
    let mut url = format!("{}{}", p.base_url, path);
    if !p.params.is_empty() {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(p.params.iter().copied())
            .finish();
        url.push('?');
        url.push_str(&query);
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MediaKind;

    fn movie(tmdb_id: u64, imdb_id: Option<&str>) -> PlayRequest {
        PlayRequest {
            media: MediaKind::Movie,
            tmdb_id,
            imdb_id: imdb_id.map(String::from),
            season: None,
            episode: None,
            provider: None,
        }
    }

    fn tv(tmdb_id: u64, season: Option<u32>, episode: Option<u32>) -> PlayRequest {
        PlayRequest {
            media: MediaKind::Tv,
            tmdb_id,
            imdb_id: None,
            season,
            episode,
            provider: None,
        }
    }

    fn url(key: &str, req: &PlayRequest) -> Result<String, AppError> {
        embed_url(provider(key).unwrap(), req)
    }

    #[test]
    fn vixsrc_movie_url() {
        assert_eq!(
            url("vixsrc", &movie(603, None)).unwrap(),
            format!("https://vixsrc.to/movie/603?primaryColor={ACCENT_HEX}&autoplay=false")
        );
    }

    #[test]
    fn vidsrc_mov_tv_uses_s_e() {
        assert_eq!(
            url("vidsrc_mov", &tv(1399, Some(2), Some(5))).unwrap(),
            "https://vidsrc.mov/embed/tv/1399/2/5"
        );
    }

    #[test]
    fn vidking_tv_url() {
        assert_eq!(
            url("vidking", &tv(1399, Some(1), Some(1))).unwrap(),
            format!("https://www.vidking.net/embed/tv/1399/1/1?color={ACCENT_HEX}&autoPlay=false")
        );
    }

    #[test]
    fn no_params_no_query_string() {
        assert!(!url("vidrock", &movie(603, None)).unwrap().contains('?'));
    }

    #[test]
    fn tv_without_episode_errors() {
        assert!(matches!(
            url("vixsrc", &tv(1399, Some(1), None)),
            Err(AppError::InvalidRequest(_))
        ));
        assert!(matches!(
            url("vixsrc", &tv(1399, None, Some(1))),
            Err(AppError::InvalidRequest(_))
        ));
    }

    #[test]
    fn movie_prefers_imdb_id() {
        assert!(
            url("vixsrc", &movie(603, Some("tt0133093")))
                .unwrap()
                .starts_with("https://vixsrc.to/movie/tt0133093")
        );
    }

    #[test]
    fn tv_ignores_imdb_id() {
        let mut req = tv(1399, Some(1), Some(1));
        req.imdb_id = Some("tt0944947".into());
        assert!(
            url("vixsrc", &req)
                .unwrap()
                .starts_with("https://vixsrc.to/tv/1399/1/1")
        );
    }

    #[test]
    fn providers_order_and_lookup() {
        let keys: Vec<_> = providers().iter().map(|p| p.key).collect();
        assert_eq!(
            keys,
            [
                "vidcore",
                "vidrock",
                "vixsrc",
                "vidfast",
                "vidsrc_mov",
                "vsembed",
                "vidking"
            ]
        );
        assert!(provider("nope").is_none());
    }
}
