use crate::model::SeasonSummary;

pub fn next_episode(seasons: &[SeasonSummary], season: u32, episode: u32) -> Option<(u32, u32)> {
    let current = seasons.iter().find(|s| s.number == season)?;
    if episode < current.episode_count {
        return Some((season, episode + 1));
    }
    seasons
        .iter()
        .filter(|s| s.number > season && s.number > 0 && s.episode_count > 0)
        .min_by_key(|s| s.number)
        .map(|s| (s.number, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(number: u32, episode_count: u32) -> SeasonSummary {
        SeasonSummary {
            number,
            episode_count,
        }
    }

    #[test]
    fn next_within_season() {
        assert_eq!(next_episode(&[s(1, 10)], 1, 3), Some((1, 4)));
    }

    #[test]
    fn next_crosses_season() {
        assert_eq!(next_episode(&[s(2, 8), s(1, 10)], 1, 10), Some((2, 1)));
    }

    #[test]
    fn next_skips_specials_and_empty() {
        let seasons = [s(0, 5), s(1, 2), s(2, 0), s(3, 4)];
        assert_eq!(next_episode(&seasons, 1, 2), Some((3, 1)));
    }

    #[test]
    fn last_episode_returns_none() {
        assert_eq!(next_episode(&[s(0, 3), s(1, 2)], 1, 2), None);
    }

    #[test]
    fn unknown_current_season_returns_none() {
        assert_eq!(next_episode(&[s(1, 2), s(2, 2)], 5, 1), None);
    }
}
