use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::AppError;
use crate::model::{Card, ContinueEntry, MediaKind};

const CONTINUE_CAP: i64 = 20;
const BUSY_TIMEOUT: Duration = Duration::from_millis(5000);
const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS watchlist (
    tmdb_id INTEGER NOT NULL,
    media_type TEXT NOT NULL,
    title TEXT NOT NULL,
    poster_path TEXT,
    added_at INTEGER NOT NULL,
    card_json TEXT NOT NULL,
    PRIMARY KEY (media_type, tmdb_id)
);
CREATE TABLE IF NOT EXISTS continue_watching (
    tmdb_id INTEGER NOT NULL,
    media_type TEXT NOT NULL,
    title TEXT NOT NULL,
    backdrop_path TEXT,
    season INTEGER,
    episode INTEGER,
    provider TEXT,
    progress REAL NULL,
    started_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (media_type, tmdb_id)
);";

#[derive(Clone)]
pub struct Library {
    conn: Arc<Mutex<Connection>>,
}

fn storage(e: rusqlite::Error) -> AppError {
    AppError::Storage(e.to_string())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn media_str(media: MediaKind) -> &'static str {
    match media {
        MediaKind::Movie => "movie",
        MediaKind::Tv => "tv",
    }
}

fn media_from(s: &str) -> Option<MediaKind> {
    match s {
        "movie" => Some(MediaKind::Movie),
        "tv" => Some(MediaKind::Tv),
        _ => None,
    }
}

impl Library {
    pub fn open(path: &Path) -> Result<Library, AppError> {
        let conn = Connection::open(path).map_err(storage)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        Self::from_conn(conn)
    }

    pub fn open_in_memory() -> Result<Library, AppError> {
        Self::from_conn(Connection::open_in_memory().map_err(storage)?)
    }

    fn from_conn(conn: Connection) -> Result<Library, AppError> {
        conn.busy_timeout(BUSY_TIMEOUT).map_err(storage)?;
        conn.execute_batch(SCHEMA).map_err(storage)?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)
            .map_err(storage)?;
        Ok(Library {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn watchlist_add(&self, card: &Card) -> Result<(), AppError> {
        self.watchlist_add_at(card, now_secs())
    }

    pub(crate) fn watchlist_add_at(&self, card: &Card, now: i64) -> Result<(), AppError> {
        let json = serde_json::to_string(card).map_err(|e| AppError::Storage(e.to_string()))?;
        lock(&self.conn)
            .execute(
                "INSERT INTO watchlist (tmdb_id, media_type, title, poster_path, added_at, card_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(media_type, tmdb_id) DO UPDATE SET
                    title = excluded.title, poster_path = excluded.poster_path,
                    card_json = excluded.card_json",
                params![card.id as i64, media_str(card.media), card.title, card.poster, now, json],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn watchlist_remove(&self, media: MediaKind, id: u64) -> Result<(), AppError> {
        lock(&self.conn)
            .execute(
                "DELETE FROM watchlist WHERE media_type = ?1 AND tmdb_id = ?2",
                params![media_str(media), id as i64],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn watchlist(&self) -> Result<Vec<Card>, AppError> {
        let conn = lock(&self.conn);
        let mut stmt = conn
            .prepare("SELECT card_json FROM watchlist ORDER BY added_at DESC, rowid DESC")
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(storage)?;
        let mut out = Vec::new();
        for json in rows {
            match serde_json::from_str(&json.map_err(storage)?) {
                Ok(card) => out.push(card),
                Err(e) => tracing::warn!(error = %e, "skipping corrupt watchlist row"),
            }
        }
        Ok(out)
    }

    pub fn in_watchlist(&self, media: MediaKind, id: u64) -> Result<bool, AppError> {
        lock(&self.conn)
            .query_row(
                "SELECT 1 FROM watchlist WHERE media_type = ?1 AND tmdb_id = ?2",
                params![media_str(media), id as i64],
                |_| Ok(()),
            )
            .optional()
            .map(|o| o.is_some())
            .map_err(storage)
    }

    pub fn continue_upsert(&self, entry: ContinueEntry) -> Result<(), AppError> {
        let mut conn = lock(&self.conn);
        let tx = conn.transaction().map_err(storage)?;
        tx.execute(
            "INSERT INTO continue_watching
                (tmdb_id, media_type, title, backdrop_path, season, episode, provider,
                 progress, started_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(media_type, tmdb_id) DO UPDATE SET
                title = excluded.title, backdrop_path = excluded.backdrop_path,
                season = excluded.season, episode = excluded.episode,
                provider = excluded.provider, progress = excluded.progress,
                updated_at = excluded.updated_at",
            params![
                entry.tmdb_id as i64,
                media_str(entry.media),
                entry.title,
                entry.backdrop,
                entry.season,
                entry.episode,
                entry.provider,
                entry.progress,
                entry.started_at,
                entry.updated_at,
            ],
        )
        .map_err(storage)?;
        tx.execute(
            "DELETE FROM continue_watching
             WHERE NOT (media_type = ?1 AND tmdb_id = ?2) AND rowid NOT IN
                (SELECT rowid FROM continue_watching WHERE NOT (media_type = ?1 AND tmdb_id = ?2)
                 ORDER BY updated_at DESC, rowid DESC LIMIT ?3)",
            params![
                media_str(entry.media),
                entry.tmdb_id as i64,
                CONTINUE_CAP - 1
            ],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)
    }

    pub fn continue_progress(&self, media: MediaKind, id: u64, pct: f32) -> Result<(), AppError> {
        self.continue_progress_at(media, id, pct, now_secs())
    }

    pub(crate) fn continue_progress_at(
        &self,
        media: MediaKind,
        id: u64,
        pct: f32,
        now: i64,
    ) -> Result<(), AppError> {
        let pct = if pct.is_nan() {
            0.0
        } else {
            pct.clamp(0.0, 100.0)
        };
        lock(&self.conn)
            .execute(
                "UPDATE continue_watching SET progress = ?1, updated_at = ?2
                 WHERE media_type = ?3 AND tmdb_id = ?4",
                params![pct, now, media_str(media), id as i64],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn continue_remove(&self, media: MediaKind, id: u64) -> Result<(), AppError> {
        lock(&self.conn)
            .execute(
                "DELETE FROM continue_watching WHERE media_type = ?1 AND tmdb_id = ?2",
                params![media_str(media), id as i64],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn continue_list(&self) -> Result<Vec<ContinueEntry>, AppError> {
        let conn = lock(&self.conn);
        let mut stmt = conn
            .prepare(
                "SELECT tmdb_id, media_type, title, backdrop_path, season, episode, provider,
                        progress, started_at, updated_at
                 FROM continue_watching ORDER BY updated_at DESC, rowid DESC",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                let media = r.get::<_, String>(1)?;
                let Some(media) = media_from(&media) else {
                    tracing::warn!(media = %media, "skipping continue-watching row with unknown media type");
                    return Ok(None);
                };
                Ok(Some(ContinueEntry {
                    tmdb_id: r.get::<_, i64>(0)? as u64,
                    media,
                    title: r.get(2)?,
                    backdrop: r.get(3)?,
                    season: r.get(4)?,
                    episode: r.get(5)?,
                    provider: r.get(6)?,
                    progress: r.get(7)?,
                    started_at: r.get(8)?,
                    updated_at: r.get(9)?,
                }))
            })
            .map_err(storage)?;
        rows.filter_map(|r| r.map_err(storage).transpose())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, media: MediaKind, ep: Option<(u32, u32)>, t: i64) -> ContinueEntry {
        ContinueEntry {
            tmdb_id: id,
            media,
            title: format!("T{id}"),
            backdrop: None,
            season: ep.map(|e| e.0),
            episode: ep.map(|e| e.1),
            provider: Some("p".into()),
            progress: Some(10.0),
            started_at: t,
            updated_at: t,
        }
    }

    fn card(id: u64) -> Card {
        Card {
            id,
            media: MediaKind::Movie,
            title: format!("C{id}"),
            year: Some(2020),
            release_date: Some("2020-05-01".into()),
            poster: Some("/p.jpg".into()),
            backdrop: None,
            rating: 7.5,
            genre_ids: vec![1, 2],
            rank: None,
        }
    }

    #[test]
    fn upsert_replaces_same_title() {
        let lib = Library::open_in_memory().unwrap();
        lib.continue_upsert(entry(1, MediaKind::Tv, Some((1, 1)), 100))
            .unwrap();
        let mut next = entry(1, MediaKind::Tv, Some((1, 2)), 200);
        next.progress = None;
        lib.continue_upsert(next).unwrap();
        let list = lib.continue_list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].episode, Some(2));
        assert_eq!(list[0].started_at, 100);
        assert_eq!(list[0].updated_at, 200);
        assert_eq!(list[0].progress, None);
    }

    #[test]
    fn same_id_different_media_are_separate() {
        let lib = Library::open_in_memory().unwrap();
        lib.continue_upsert(entry(1, MediaKind::Tv, Some((1, 1)), 100))
            .unwrap();
        lib.continue_upsert(entry(1, MediaKind::Movie, None, 200))
            .unwrap();
        assert_eq!(lib.continue_list().unwrap().len(), 2);
    }

    #[test]
    fn cap_keeps_20_most_recent() {
        let lib = Library::open_in_memory().unwrap();
        for i in 1..=25u64 {
            lib.continue_upsert(entry(i, MediaKind::Movie, None, i as i64))
                .unwrap();
        }
        let list = lib.continue_list().unwrap();
        assert_eq!(list.len(), 20);
        assert_eq!(list.first().unwrap().tmdb_id, 25);
        assert_eq!(list.last().unwrap().tmdb_id, 6);
    }

    #[test]
    fn progress_clamped() {
        let lib = Library::open_in_memory().unwrap();
        lib.continue_upsert(entry(1, MediaKind::Movie, None, 100))
            .unwrap();
        lib.continue_progress_at(MediaKind::Movie, 1, 150.0, 300)
            .unwrap();
        let e = &lib.continue_list().unwrap()[0];
        assert_eq!(e.progress, Some(100.0));
        assert_eq!(e.updated_at, 300);
        lib.continue_progress_at(MediaKind::Movie, 1, -5.0, 400)
            .unwrap();
        assert_eq!(lib.continue_list().unwrap()[0].progress, Some(0.0));
    }

    #[test]
    fn progress_missing_row_is_noop_and_remove_idempotent() {
        let lib = Library::open_in_memory().unwrap();
        lib.continue_progress(MediaKind::Movie, 9, 50.0).unwrap();
        lib.continue_remove(MediaKind::Movie, 9).unwrap();
        assert!(lib.continue_list().unwrap().is_empty());
    }

    #[test]
    fn watchlist_newest_first_keeps_added_at_on_readd() {
        let lib = Library::open_in_memory().unwrap();
        lib.watchlist_add_at(&card(1), 100).unwrap();
        lib.watchlist_add_at(&card(2), 200).unwrap();
        let mut updated = card(1);
        updated.title = "New".into();
        lib.watchlist_add_at(&updated, 300).unwrap();
        let list = lib.watchlist().unwrap();
        assert_eq!(list.iter().map(|c| c.id).collect::<Vec<_>>(), vec![2, 1]);
        assert_eq!(list[1].title, "New");
        assert!(lib.in_watchlist(MediaKind::Movie, 1).unwrap());
        lib.watchlist_remove(MediaKind::Movie, 1).unwrap();
        assert!(!lib.in_watchlist(MediaKind::Movie, 1).unwrap());
    }

    #[test]
    fn old_timestamp_upsert_survives_trim() {
        let lib = Library::open_in_memory().unwrap();
        for i in 1..=20u64 {
            lib.continue_upsert(entry(i, MediaKind::Movie, None, 1000 + i as i64))
                .unwrap();
        }
        lib.continue_upsert(entry(99, MediaKind::Movie, None, 1))
            .unwrap();
        let list = lib.continue_list().unwrap();
        assert_eq!(list.len(), 20);
        assert!(list.iter().any(|e| e.tmdb_id == 99));
    }

    #[test]
    fn corrupt_watchlist_row_is_skipped() {
        let lib = Library::open_in_memory().unwrap();
        lib.watchlist_add_at(&card(1), 100).unwrap();
        lib.watchlist_add_at(&card(2), 200).unwrap();
        lock(&lib.conn)
            .execute(
                "UPDATE watchlist SET card_json = '{bad' WHERE tmdb_id = 2",
                [],
            )
            .unwrap();
        let list = lib.watchlist().unwrap();
        assert_eq!(list.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn watchlist_rows_saved_before_release_date_still_load() {
        let lib = Library::open_in_memory().unwrap();
        lib.watchlist_add_at(&card(1), 100).unwrap();
        let old = r#"{"id":1,"media":"movie","title":"C1","year":2020,"poster":null,"backdrop":null,"rating":7.5,"genre_ids":[],"rank":null}"#;
        lock(&lib.conn)
            .execute("UPDATE watchlist SET card_json = ?1 WHERE tmdb_id = 1", [old])
            .unwrap();
        let list = lib.watchlist().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].release_date, None);
    }

    #[test]
    fn file_backed_library_persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        let lib = Library::open(&path).unwrap();
        lib.watchlist_add_at(&card(7), 100).unwrap();
        lib.continue_upsert(entry(8, MediaKind::Tv, Some((1, 2)), 200))
            .unwrap();
        drop(lib);
        let lib = Library::open(&path).unwrap();
        assert_eq!(lib.watchlist().unwrap()[0].id, 7);
        assert_eq!(lib.continue_list().unwrap()[0].tmdb_id, 8);
    }
}
