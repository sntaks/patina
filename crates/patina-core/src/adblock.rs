//! Filter-list ad blocking: downloads uBlock-style lists and converts them to
//! WebKit content-blocker JSON. The lists are fetched at runtime and never
//! committed (GPL / CC-BY-SA).

use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::error::AppError;

/// (name, url). Order matters: earlier lists win when the rule cap is hit.
pub const FILTER_LISTS: &[(&str, &str)] = &[
    ("easylist", "https://easylist.to/easylist/easylist.txt"),
    (
        "easyprivacy",
        "https://easylist.to/easylist/easyprivacy.txt",
    ),
    (
        "ubo-filters",
        "https://ublockorigin.github.io/uAssets/filters/filters.txt",
    ),
    (
        "ubo-privacy",
        "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
    ),
    (
        "ubo-unbreak",
        "https://ublockorigin.github.io/uAssets/filters/unbreak.txt",
    ),
    (
        "ubo-badware",
        "https://ublockorigin.github.io/uAssets/filters/badware.txt",
    ),
];

/// WebKit refuses content blockers with more rules than this.
pub const MAX_RULES: usize = 150_000;

const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

pub(crate) fn needs_refresh(mtime: Option<SystemTime>, now: SystemTime) -> bool {
    match mtime {
        None => true,
        Some(t) => now.duration_since(t).is_ok_and(|age| age >= MAX_AGE),
    }
}

fn list_path(dir: &Path, name: &str) -> std::path::PathBuf {
    dir.join(format!("{name}.txt"))
}

/// Downloads every list that is missing or older than 7 days into `dir`.
/// Returns whether any file changed. A failed download keeps the old file;
/// only having no list at all is an error.
pub async fn refresh_lists(dir: &Path) -> Result<bool, AppError> {
    refresh_from(dir, FILTER_LISTS).await
}

pub(crate) async fn refresh_from(dir: &Path, lists: &[(&str, &str)]) -> Result<bool, AppError> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| AppError::Network(e.without_url().to_string()))?;
    let now = SystemTime::now();
    let mut changed = false;
    let mut have_any = false;
    for (name, url) in lists {
        let file = list_path(dir, name);
        let mtime = tokio::fs::metadata(&file)
            .await
            .ok()
            .and_then(|m| m.modified().ok());
        if !needs_refresh(mtime, now) {
            have_any = true;
            continue;
        }
        match download(&client, url, &file).await {
            Ok(()) => {
                changed = true;
                have_any = true;
            }
            Err(e) => {
                tracing::warn!(list = name, error = %e, "filter list download failed");
                have_any |= mtime.is_some();
            }
        }
    }
    if have_any {
        Ok(changed)
    } else {
        Err(AppError::Network("no filter list available".into()))
    }
}

async fn download(client: &reqwest::Client, url: &str, file: &Path) -> Result<(), AppError> {
    let net = |e: reqwest::Error| AppError::Network(e.without_url().to_string());
    let resp = client.get(url).send().await.map_err(net)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::Network(format!("status {}", status.as_u16())));
    }
    let bytes = resp.bytes().await.map_err(net)?;
    crate::images::write_atomic(file, &bytes).await
}

/// Reads the downloaded lists in `FILTER_LISTS` order, skipping missing ones.
pub async fn read_lists(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for (name, _) in FILTER_LISTS {
        if let Ok(text) = tokio::fs::read_to_string(list_path(dir, name)).await {
            out.push(text);
        }
    }
    out
}

/// Converts filter lists to WebKit content-blocker JSON (a JSON array).
/// Order: block rules, exceptions, the first-party-document exception, then
/// element hiding, so exceptions only cancel earlier blocks. Rules the
/// converter does not support are skipped.
pub fn to_content_rules(list_texts: &[String]) -> Result<String, AppError> {
    to_content_rules_capped(list_texts, MAX_RULES)
}

pub(crate) fn to_content_rules_capped(
    list_texts: &[String],
    cap: usize,
) -> Result<String, AppError> {
    use adblock::content_blocking::{CbRuleEquivalent, CbType, ignore_previous_fp_documents};
    use adblock::lists::{ParseOptions, ParsedLine, parse_filter};

    let opts = ParseOptions::default();
    let (mut blocks, mut exceptions, mut hides) = (Vec::new(), Vec::new(), Vec::new());
    for text in list_texts {
        for line in text.lines() {
            // debug=true keeps the raw line, which the converter requires.
            let Ok(parsed) = parse_filter(line, true, opts) else {
                continue;
            };
            if matches!(&parsed, ParsedLine::Network(f) if f.is_badfilter()) {
                continue;
            }
            let cosmetic = matches!(parsed, ParsedLine::Cosmetic(_));
            let Ok(equivalent) = CbRuleEquivalent::try_from(parsed) else {
                continue;
            };
            for rule in equivalent {
                match (&rule.action.typ, cosmetic) {
                    (_, true) => hides.push(rule),
                    (CbType::IgnorePreviousRules, false) => exceptions.push(rule),
                    _ => blocks.push(rule),
                }
            }
        }
    }
    let network_budget = cap.saturating_sub(1);
    blocks.extend(exceptions);
    blocks.truncate(network_budget);
    let mut all = blocks;
    all.push(ignore_previous_fp_documents());
    all.extend(hides);
    all.truncate(cap);
    serde_json::to_string(&all).map_err(|e| AppError::Storage(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str, cap: usize) -> Vec<serde_json::Value> {
        let json = to_content_rules_capped(&[text.to_string()], cap).unwrap();
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn converts_network_rule() {
        let out = rules("||ads.example.com^\n", 100);
        let blocks: Vec<_> = out
            .iter()
            .filter(|r| r["action"]["type"] == "block")
            .collect();
        assert_eq!(blocks.len(), 1);
        let filter = blocks[0]["trigger"]["url-filter"].as_str().unwrap();
        assert!(filter.contains(r"ads\.example\.com"), "{filter}");
    }

    #[test]
    fn converts_cosmetic_rule() {
        let out = rules("##.ad-banner\n", 100);
        let hide: Vec<_> = out
            .iter()
            .filter(|r| r["action"]["type"] == "css-display-none")
            .collect();
        assert_eq!(hide.len(), 1);
        assert_eq!(hide[0]["action"]["selector"], ".ad-banner");
    }

    #[test]
    fn skips_stale_check_when_fresh() {
        let now = SystemTime::now();
        assert!(needs_refresh(None, now));
        assert!(!needs_refresh(Some(now - Duration::from_secs(3600)), now));
        assert!(!needs_refresh(Some(now + Duration::from_secs(60)), now));
        assert!(needs_refresh(
            Some(now - Duration::from_secs(8 * 24 * 3600)),
            now
        ));
    }

    #[tokio::test]
    async fn fresh_files_make_no_request() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/list.txt", listener.local_addr().unwrap());
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("t.txt"), "||a.example^\n").unwrap();
        let changed = refresh_from(dir.path(), &[("t", url.as_str())])
            .await
            .unwrap();
        assert!(!changed);
        assert!(matches!(
            listener.accept(),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock
        ));
    }

    #[test]
    fn rule_cap_enforced() {
        let text: String = (0..50).map(|i| format!("||ad{i}.example.com^\n")).collect();
        let out = rules(&text, 10);
        assert_eq!(out.len(), 10);
        let uncapped = rules(&text, 1000);
        assert!(uncapped.len() > 50);
    }
}
