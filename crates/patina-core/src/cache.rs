use std::collections::HashSet;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    Fresh,
    Stale,
    Missing,
}

pub fn freshness(fetched_at: i64, ttl: i64, now: i64) -> Freshness {
    if now - fetched_at < ttl {
        Freshness::Fresh
    } else {
        Freshness::Stale
    }
}

struct Inner {
    conn: Mutex<Connection>,
    in_flight: Mutex<HashSet<String>>,
}

#[derive(Clone)]
pub struct Cache {
    inner: Arc<Inner>,
}

struct InFlightGuard {
    inner: Arc<Inner>,
    key: String,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        lock(&self.inner.in_flight).remove(&self.key);
    }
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

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS responses (
    key TEXT PRIMARY KEY,
    json TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    ttl INTEGER NOT NULL
)";

impl Cache {
    fn from_conn(conn: Connection) -> Result<Cache, AppError> {
        conn.execute(SCHEMA, []).map_err(storage)?;
        Ok(Cache {
            inner: Arc::new(Inner {
                conn: Mutex::new(conn),
                in_flight: Mutex::new(HashSet::new()),
            }),
        })
    }

    pub fn open(path: &Path) -> Result<Cache, AppError> {
        let conn = Connection::open(path).map_err(storage)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        Self::from_conn(conn)
    }

    pub fn open_in_memory() -> Result<Cache, AppError> {
        Self::from_conn(Connection::open_in_memory().map_err(storage)?)
    }

    pub(crate) fn put_at(
        &self,
        key: &str,
        json: &str,
        fetched_at: i64,
        ttl: i64,
    ) -> Result<(), AppError> {
        lock(&self.inner.conn)
            .execute(
                "INSERT INTO responses (key, json, fetched_at, ttl) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(key) DO UPDATE SET
                    json = excluded.json, fetched_at = excluded.fetched_at, ttl = excluded.ttl",
                params![key, json, fetched_at, ttl],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn put(&self, key: &str, value: &serde_json::Value, ttl: Duration) -> Result<(), AppError> {
        let json = serde_json::to_string(value).map_err(|e| AppError::Storage(e.to_string()))?;
        self.put_at(key, &json, now_secs(), ttl.as_secs() as i64)
    }

    fn read(&self, key: &str) -> Result<Option<(String, i64)>, AppError> {
        lock(&self.inner.conn)
            .query_row(
                "SELECT json, fetched_at FROM responses WHERE key = ?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(storage)
    }

    pub async fn get_or_fetch<F, Fut>(
        &self,
        key: &str,
        ttl: Duration,
        fetch: F,
        on_refresh: impl Fn(&str) + Send + Sync + 'static,
    ) -> Result<serde_json::Value, AppError>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<serde_json::Value, AppError>> + Send + 'static,
    {
        let cached = self
            .read(key)?
            .and_then(|(json, at)| serde_json::from_str(&json).ok().map(|v| (v, at)));

        match cached {
            Some((value, at)) => {
                if freshness(at, ttl.as_secs() as i64, now_secs()) == Freshness::Stale {
                    self.spawn_refresh(key, ttl, fetch, on_refresh);
                }
                Ok(value)
            }
            None => {
                let value = fetch().await?;
                self.put(key, &value, ttl)?;
                Ok(value)
            }
        }
    }

    fn spawn_refresh<F, Fut>(
        &self,
        key: &str,
        ttl: Duration,
        fetch: F,
        on_refresh: impl Fn(&str) + Send + Sync + 'static,
    ) where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<serde_json::Value, AppError>> + Send + 'static,
    {
        if !lock(&self.inner.in_flight).insert(key.to_string()) {
            return;
        }
        let cache = self.clone();
        let key = key.to_string();
        let _guard = InFlightGuard {
            inner: self.inner.clone(),
            key: key.clone(),
        };
        tokio::spawn(async move {
            let _guard = _guard;
            let result = match fetch().await {
                Ok(value) => cache.put(&key, &value, ttl),
                Err(e) => Err(e),
            };
            match result {
                Ok(()) => on_refresh(&key),
                Err(e) => tracing::warn!(key = %key, kind = e.kind(), "cache refresh failed"),
            }
        });
    }

    pub fn evict_to(&self, max_bytes: u64) {
        let conn = lock(&self.inner.conn);
        // One statement: deletes the oldest rows whose preceding bytes are
        // still below the excess, so the lock is held briefly.
        let result = (|| -> rusqlite::Result<()> {
            let total: i64 = conn.query_row(
                "SELECT COALESCE(SUM(length(json)), 0) FROM responses",
                [],
                |r| r.get(0),
            )?;
            let excess = total - max_bytes.min(i64::MAX as u64) as i64;
            if excess <= 0 {
                return Ok(());
            }
            conn.execute(
                "DELETE FROM responses WHERE key IN (
                    SELECT key FROM (
                        SELECT key, SUM(length(json)) OVER (ORDER BY fetched_at, key)
                            - length(json) AS before
                        FROM responses
                    ) WHERE before < ?1
                )",
                [excess],
            )?;
            Ok(())
        })();
        if let Err(e) = result {
            tracing::warn!(error = %e, "cache eviction failed");
        }
    }

    /// Deletes every cached response and returns the payload bytes freed.
    pub fn clear(&self) -> u64 {
        let conn = lock(&self.inner.conn);
        let result = (|| -> rusqlite::Result<i64> {
            let bytes = conn.query_row(
                "SELECT COALESCE(SUM(length(json)), 0) FROM responses",
                [],
                |r| r.get(0),
            )?;
            conn.execute("DELETE FROM responses", [])?;
            Ok(bytes)
        })();
        match result {
            Ok(bytes) => bytes.max(0) as u64,
            Err(e) => {
                tracing::warn!(error = %e, "cache clear failed");
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    impl Cache {
        fn has(&self, key: &str) -> bool {
            lock(&self.inner.conn)
                .query_row("SELECT 1 FROM responses WHERE key = ?1", [key], |_| Ok(()))
                .optional()
                .unwrap()
                .is_some()
        }

        async fn wait_idle(&self) {
            tokio::time::timeout(Duration::from_secs(5), async {
                while !lock(&self.inner.in_flight).is_empty() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("refresh did not finish");
        }
    }

    #[test]
    fn freshness_boundaries() {
        assert_eq!(freshness(100, 50, 149), Freshness::Fresh);
        assert_eq!(freshness(100, 50, 150), Freshness::Stale);
        assert_eq!(freshness(100, 50, 151), Freshness::Stale);
    }

    #[tokio::test]
    async fn missing_awaits_fetch() {
        let cache = Cache::open_in_memory().unwrap();
        let v = cache
            .get_or_fetch(
                "k",
                Duration::from_secs(60),
                || async { Ok(json!({"a": 1})) },
                |_| {},
            )
            .await
            .unwrap();
        assert_eq!(v, json!({"a": 1}));
        assert!(cache.has("k"));

        let err = cache
            .get_or_fetch(
                "bad",
                Duration::from_secs(60),
                || async { Err(AppError::Network("x".into())) },
                |_| {},
            )
            .await;
        assert!(matches!(err, Err(AppError::Network(_))));
        assert!(!cache.has("bad"));
    }

    #[tokio::test]
    async fn fresh_entry_skips_fetch() {
        let cache = Cache::open_in_memory().unwrap();
        cache.put_at("k", "{\"a\":1}", now_secs(), 60).unwrap();
        let v = cache
            .get_or_fetch(
                "k",
                Duration::from_secs(60),
                || async { Err(AppError::Network("must not run".into())) },
                |_| {},
            )
            .await
            .unwrap();
        assert_eq!(v, json!({"a": 1}));
    }

    #[tokio::test]
    async fn stale_entry_returned_when_refresh_fails() {
        let cache = Cache::open_in_memory().unwrap();
        cache
            .put_at("k", "{\"old\":true}", now_secs() - 1000, 10)
            .unwrap();
        let v = cache
            .get_or_fetch(
                "k",
                Duration::from_secs(10),
                || async { Err(AppError::Tmdb { status: 500 }) },
                |_| panic!("on_refresh must not fire on failure"),
            )
            .await
            .unwrap();
        assert_eq!(v, json!({"old": true}));
        cache.wait_idle().await;
        assert!(cache.has("k"));
        let again = cache
            .get_or_fetch(
                "k",
                Duration::from_secs(10),
                || async { Err(AppError::NoToken) },
                |_| {},
            )
            .await
            .unwrap();
        assert_eq!(again, json!({"old": true}));
    }

    #[tokio::test]
    async fn stale_entry_refreshed_in_background() {
        let cache = Cache::open_in_memory().unwrap();
        cache
            .put_at("k", "{\"old\":true}", now_secs() - 1000, 10)
            .unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let v = cache
            .get_or_fetch(
                "k",
                Duration::from_secs(10),
                || async { Ok(json!({"new": true})) },
                move |key| {
                    if let Some(tx) = lock(&tx).take() {
                        let _ = tx.send(key.to_string());
                    }
                },
            )
            .await
            .unwrap();
        assert_eq!(v, json!({"old": true}));
        let key = tokio::time::timeout(Duration::from_secs(5), rx)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(key, "k");
        let now = cache
            .get_or_fetch(
                "k",
                Duration::from_secs(10),
                || async { Err(AppError::NoToken) },
                |_| {},
            )
            .await
            .unwrap();
        assert_eq!(now, json!({"new": true}));
    }

    #[tokio::test]
    async fn refresh_retries_after_panicking_fetch() {
        let cache = Cache::open_in_memory().unwrap();
        cache
            .put_at("k", "{\"old\":true}", now_secs() - 1000, 10)
            .unwrap();
        let ttl = Duration::from_secs(10);
        cache
            .get_or_fetch(
                "k",
                ttl,
                || async {
                    panic!("fetch panicked");
                    #[allow(unreachable_code)]
                    Ok(json!(null))
                },
                |_| {},
            )
            .await
            .unwrap();
        cache.wait_idle().await;

        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        cache
            .get_or_fetch(
                "k",
                ttl,
                || async { Ok(json!({"new": true})) },
                move |key| {
                    if let Some(tx) = lock(&tx).take() {
                        let _ = tx.send(key.to_string());
                    }
                },
            )
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), rx)
            .await
            .unwrap()
            .unwrap();
        let now = cache
            .get_or_fetch("k", ttl, || async { Err(AppError::NoToken) }, |_| {})
            .await
            .unwrap();
        assert_eq!(now, json!({"new": true}));
    }

    #[test]
    fn evict_removes_oldest_first() {
        let cache = Cache::open_in_memory().unwrap();
        let body = "x".repeat(100);
        cache.put_at("oldest", &body, 1, 10).unwrap();
        cache.put_at("middle", &body, 2, 10).unwrap();
        cache.put_at("newest", &body, 3, 10).unwrap();
        cache.evict_to(250);
        assert!(!cache.has("oldest"));
        assert!(cache.has("middle") && cache.has("newest"));
        cache.evict_to(100);
        assert!(!cache.has("middle"));
        assert!(cache.has("newest"));
        cache.clear();
        assert!(!cache.has("newest"));
    }
}
