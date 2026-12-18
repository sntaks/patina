//! Filter-list ad blocking: downloads uBlock-style lists and converts them to
//! WebKit content-blocker JSON. The lists are fetched at runtime and never
//! committed (GPL / CC-BY-SA).

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::error::AppError;

/// Name of the compiled filter in the WebKit store. It carries the converter
/// version, so a converter fix never reuses a filter compiled by the old one.
pub const STORE_IDENTIFIER: &str = "patina-v3";

/// Files in the WebKit filter store left by older converter versions, which
/// can be deleted once the current filter has compiled (each is ~50 MB).
pub fn stale_store_files<'a>(
    names: impl IntoIterator<Item = &'a str>,
    current: &str,
) -> Vec<&'a str> {
    let keep = format!("ContentRuleList-{current}");
    names
        .into_iter()
        .filter(|n| n.starts_with("ContentRuleList-") && *n != keep)
        .collect()
}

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
const MAX_FUTURE_SKEW: Duration = Duration::from_secs(24 * 3600);

pub(crate) fn needs_refresh(mtime: Option<SystemTime>, now: SystemTime) -> bool {
    match mtime {
        None => true,
        Some(t) => match now.duration_since(t) {
            Ok(age) => age >= MAX_AGE,
            // A clock that was wrong when the file was written: trust small skews only.
            Err(e) => e.duration() > MAX_FUTURE_SKEW,
        },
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
    let client = crate::http::client_builder()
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
            Ok(differs) => {
                changed |= differs;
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

/// Fetches `url` into `file`. Returns whether the content differs from what
/// was there; identical content only refreshes the mtime.
async fn download(client: &reqwest::Client, url: &str, file: &Path) -> Result<bool, AppError> {
    // The source chain says why (TLS, DNS, timeout); the top error alone doesn't.
    let net = |e: reqwest::Error| {
        let e = e.without_url();
        let mut msg = e.to_string();
        let mut source = std::error::Error::source(&e);
        while let Some(s) = source {
            msg.push_str(": ");
            msg.push_str(&s.to_string());
            source = s.source();
        }
        AppError::Network(msg)
    };
    let resp = client.get(url).send().await.map_err(net)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::Network(format!("status {}", status.as_u16())));
    }
    let bytes = resp.bytes().await.map_err(net)?;
    if tokio::fs::read(file).await.is_ok_and(|old| old == bytes) {
        let touch = std::fs::File::options()
            .write(true)
            .open(file)
            .and_then(|f| f.set_modified(SystemTime::now()));
        return match touch {
            Ok(()) => Ok(false),
            // Could not mark it fresh: rewrite, which also does.
            Err(_) => crate::images::write_atomic(file, &bytes)
                .await
                .map(|()| false),
        };
    }
    crate::images::write_atomic(file, &bytes).await?;
    Ok(true)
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

const MARKER: &str = "converting";

/// Stable-per-build hash of the list contents, for the crash marker.
pub fn hash_lists(texts: &[String]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    texts.hash(&mut h);
    h.finish()
}

/// Whether to (re)convert. `marker` is the hash left behind by a conversion
/// that never finished; if it equals the current lists, that conversion died
/// on exactly these lists (a panic aborts release builds), so skip them.
pub fn should_convert(marker: Option<u64>, lists_hash: u64, changed: bool, loaded: bool) -> bool {
    (changed || !loaded) && marker != Some(lists_hash)
}

pub fn write_marker(dir: &Path, lists_hash: u64) -> Result<(), AppError> {
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(dir.join(MARKER), lists_hash.to_string()))
        .map_err(|e| AppError::Storage(e.to_string()))
}

pub fn read_marker(dir: &Path) -> Option<u64> {
    std::fs::read_to_string(dir.join(MARKER))
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn clear_marker(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(MARKER));
}

/// A domain in ASCII (punycode) form, or `None` when it is not a valid host.
fn ascii_domain(domain: &str) -> Option<String> {
    let (negated, name) = match domain.strip_prefix('~') {
        Some(name) => ("~", name),
        None => ("", domain),
    };
    if name.is_ascii() {
        return Some(domain.to_owned());
    }
    match url::Host::parse(name).ok()? {
        url::Host::Domain(d) => Some(format!("{negated}{d}")),
        _ => None,
    }
}

fn ascii_domains(list: &str, sep: char) -> Option<String> {
    let parts: Option<Vec<String>> = list.split(sep).map(ascii_domain).collect();
    Some(parts?.join(&sep.to_string()))
}

/// Rewrites the domains of a filter line to punycode so rules for
/// internationalised sites survive; anything else non-ASCII (selectors,
/// regexes, text) still drops the line. Covers `a.рф##sel`, `||a.рф^` and
/// `$domain=a.рф`.
fn ascii_line(line: &str) -> Option<Cow<'_, str>> {
    if line.is_ascii() {
        return Some(Cow::Borrowed(line));
    }
    let cosmetic = line.char_indices().find(|&(i, c)| {
        c == '#' && matches!(line[i + 1..].chars().next(), Some('#' | '@' | '?' | '$'))
    });
    let out = if let Some((i, _)) = cosmetic {
        let (domains, rest) = line.split_at(i);
        format!("{}{rest}", ascii_domains(domains, ',')?)
    } else {
        let (exception, body) = match line.strip_prefix("@@") {
            Some(body) => ("@@", body),
            None => ("", line),
        };
        let (pattern, options) = match body.rsplit_once('$') {
            Some((p, o)) => (p, Some(o)),
            None => (body, None),
        };
        let pattern = match pattern.strip_prefix("||") {
            Some(rest) => {
                let end = rest
                    .find(['^', '/', ':', '*', '|', '?'])
                    .unwrap_or(rest.len());
                format!("||{}{}", ascii_domain(&rest[..end])?, &rest[end..])
            }
            None => pattern.to_owned(),
        };
        let options = match options {
            Some(opts) => {
                let opts: Option<Vec<String>> = opts
                    .split(',')
                    .map(|o| match o.strip_prefix("domain=") {
                        Some(list) => Some(format!("domain={}", ascii_domains(list, '|')?)),
                        None => Some(o.to_owned()),
                    })
                    .collect();
                format!("${}", opts?.join(","))
            }
            None => String::new(),
        };
        format!("{exception}{pattern}{options}")
    };
    out.is_ascii().then_some(Cow::Owned(out))
}

/// Lines the converter would panic on (a panic aborts release builds), or
/// that it cannot represent anyway. Non-ASCII lines panic in the `$domain=`
/// IDNA step and are rejected by the converter regardless (`ascii_line`
/// rescues the ones whose only non-ASCII part is a domain); a bare `|ws://`
/// pattern with a negated option hits an `unreachable!`.
fn convertible(line: &str) -> bool {
    if !line.is_ascii() {
        return false;
    }
    let pattern = line.trim_start().trim_start_matches("@@");
    !(pattern.starts_with("|ws://") && pattern.contains('~'))
}

/// Converts filter lists to WebKit content-blocker JSON (a JSON array).
/// `$badfilter` handling and conversion come from adblock's `FilterSet`.
/// Order: blocks, element hiding, exceptions, then the first-party-document
/// exception, so exceptions only cancel earlier rules. Unsupported rules are
/// skipped.
pub fn to_content_rules(list_texts: &[String]) -> Result<String, AppError> {
    to_content_rules_capped(list_texts, MAX_RULES)
}

pub(crate) fn to_content_rules_capped(
    list_texts: &[String],
    cap: usize,
) -> Result<String, AppError> {
    use adblock::content_blocking::{CbType, ignore_previous_fp_documents};
    use adblock::lists::{FilterSet, ParseOptions};

    // Cosmetic exceptions (`site#@#selector`) are applied here, not by the
    // converter: it emits each one as "hide <selector> everywhere except site",
    // which turned `redtube.com#@#svg` into hiding every svg icon on every page.
    let mut exceptions_by_selector: HashMap<String, Exception> = HashMap::new();
    let mut unusable_exceptions = 0usize;
    let mut set = FilterSet::new(true);
    for text in list_texts {
        let safe = text
            .lines()
            .filter_map(ascii_line)
            .filter(|l| convertible(l))
            .filter(|l| {
                // No `#@#` line ever reaches the converter (see above).
                if !l.contains("#@#") || l.trim_start().starts_with('!') {
                    return true;
                }
                match cosmetic_exception(l) {
                    Some((scope, selector)) => {
                        exceptions_by_selector
                            .entry(selector)
                            .and_modify(|e| e.merge(scope.clone()))
                            .or_insert(scope);
                    }
                    None => unusable_exceptions += 1,
                }
                false
            })
            .collect::<Vec<_>>()
            .join("\n");
        set.add_filter_list(safe, ParseOptions::default());
    }
    tracing::debug!(
        count = unusable_exceptions,
        "adblock: cosmetic exceptions with no usable scope dropped"
    );
    let (mut rules, _) = set
        .into_content_blocking()
        .map_err(|()| AppError::InvalidRequest("filter set not in debug mode".into()))?;

    let fp = ignore_previous_fp_documents();
    let has_fp = rules.last() == Some(&fp);
    if has_fp {
        rules.pop();
    }
    let (mut exceptions, rest): (Vec<_>, Vec<_>) = rules
        .into_iter()
        .partition(|r| r.action.typ == CbType::IgnorePreviousRules);
    let (hides, mut blocks): (Vec<_>, Vec<_>) = rest
        .into_iter()
        .partition(|r| r.action.typ == CbType::CssDisplayNone);
    let mut hides = apply_cosmetic_exceptions(hides, &exceptions_by_selector);

    // Exceptions and the document exception keep their room; blocks, then
    // hides, fill what is left.
    let fp_room = usize::from(has_fp);
    exceptions.truncate(cap.saturating_sub(fp_room));
    let mut room = cap - exceptions.len() - fp_room;
    blocks.truncate(room);
    room -= blocks.len();
    hides.truncate(room);

    let mut all = blocks;
    all.extend(hides);
    all.extend(exceptions);
    if has_fp {
        all.push(fp);
    }
    serde_json::to_string(&all).map_err(|e| AppError::Storage(e.to_string()))
}

/// Where a cosmetic exception applies.
#[derive(Debug, Clone, PartialEq)]
enum Exception {
    /// `#@#sel` with no domain: the generic hide is cancelled everywhere.
    Everywhere,
    /// `a.com,b.com#@#sel`: the generic hide is cancelled on these sites.
    Sites(Vec<String>),
}

impl Exception {
    fn merge(&mut self, other: Exception) {
        match (self, other) {
            (Exception::Everywhere, _) => {}
            (me, Exception::Everywhere) => *me = Exception::Everywhere,
            (Exception::Sites(mine), Exception::Sites(theirs)) => {
                for d in theirs {
                    if !mine.contains(&d) {
                        mine.push(d);
                    }
                }
            }
        }
    }
}

/// Parses a `#@#` line. `#@#sel` cancels everywhere; `a.com,~b.com#@#sel`
/// keeps only the plain domains. A line whose domains are all negated
/// (`~a.com#@#sel`) means nothing we can express and returns `None`.
fn cosmetic_exception(line: &str) -> Option<(Exception, String)> {
    let (domains, selector) = line.trim().split_once("#@#")?;
    let selector = selector.trim();
    if selector.is_empty() {
        return None;
    }
    if domains.trim().is_empty() {
        return Some((Exception::Everywhere, selector.to_owned()));
    }
    let plain: Vec<String> = domains
        .split(',')
        .map(str::trim)
        .filter(|d| !d.is_empty() && !d.starts_with('~'))
        .map(str::to_owned)
        .collect();
    (!plain.is_empty()).then(|| (Exception::Sites(plain), selector.to_owned()))
}

/// Applies cosmetic exceptions to the generic (site-independent) hide rules:
/// selectors excepted everywhere are dropped, site exceptions become
/// `unless-domain`. Multi-selector rules are split so only the excepted
/// selector is affected.
fn apply_cosmetic_exceptions(
    hides: Vec<adblock::content_blocking::CbRule>,
    exceptions: &HashMap<String, Exception>,
) -> Vec<adblock::content_blocking::CbRule> {
    if exceptions.is_empty() {
        return hides;
    }
    let mut out = Vec::with_capacity(hides.len());
    for rule in hides {
        let generic = rule.trigger.if_domain.is_none();
        let selector = rule.action.selector.clone().unwrap_or_default();
        let parts: Vec<&str> = selector.split(',').map(str::trim).collect();
        if !generic || !parts.iter().any(|p| exceptions.contains_key(*p)) {
            out.push(rule);
            continue;
        }
        let (excepted, kept): (Vec<&str>, Vec<&str>) =
            parts.into_iter().partition(|p| exceptions.contains_key(*p));
        if !kept.is_empty() {
            let mut r = rule.clone();
            r.action.selector = Some(kept.join(", "));
            out.push(r);
        }
        for sel in excepted {
            let Exception::Sites(domains) = &exceptions[sel] else {
                continue; // cancelled everywhere
            };
            let mut r = rule.clone();
            r.action.selector = Some(sel.to_owned());
            let unless = r.trigger.unless_domain.get_or_insert_with(Vec::new);
            for d in domains {
                let d = format!("*{d}");
                if !unless.contains(&d) {
                    unless.push(d);
                }
            }
            out.push(r);
        }
    }
    out
}

/// Network blocking for a player whose WebView has no content-blocker API
/// (Android). Built from the same lists; cosmetic rules are not applied.
pub struct NetworkBlocker(adblock::Engine);

impl NetworkBlocker {
    pub fn from_lists(list_texts: &[String]) -> Self {
        let mut set = adblock::lists::FilterSet::new(false);
        for text in list_texts {
            set.add_filter_list(text.clone(), adblock::lists::ParseOptions::default());
        }
        Self(adblock::Engine::new_with_filter_set(set))
    }

    /// Whether a sub-resource request from `source_url`'s page should be dropped.
    /// `accept` is the request's Accept header, which tells documents, styles and
    /// images apart when the URL has no telling extension.
    pub fn blocks(&self, url: &str, source_url: &str, accept: &str) -> bool {
        adblock::request::Request::new(url, source_url, request_type(url, accept), "GET")
            .is_ok_and(|req| self.0.check_network_request(&req).should_block())
    }
}

/// The adblock request type for a WebView request, from its Accept header and
/// then the URL's extension.
pub fn request_type(url: &str, accept: &str) -> &'static str {
    let accept = accept.to_ascii_lowercase();
    if accept.contains("text/html") {
        return "subdocument";
    }
    if accept.starts_with("text/css") {
        return "stylesheet";
    }
    if accept.starts_with("image/") {
        return "image";
    }
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    match ext {
        "js" | "mjs" => "script",
        "css" => "stylesheet",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "ico" => "image",
        "woff" | "woff2" | "ttf" | "otf" => "font",
        "m3u8" | "ts" | "m4s" | "mp4" | "webm" | "vtt" | "srt" => "media",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_blocker_blocks_listed_requests_but_honours_exceptions() {
        let lists =
            vec!["||ads.example^\n||cdn.example/banner.js\n@@||ads.example/ok.js".to_string()];
        let b = NetworkBlocker::from_lists(&lists);
        let page = "https://player.example/embed/603";
        assert!(b.blocks("https://ads.example/x.js", page, "*/*"));
        assert!(b.blocks("https://ads.example/frame", page, "text/html"));
        assert!(b.blocks("https://cdn.example/banner.js", page, "*/*"));
        assert!(!b.blocks("https://ads.example/ok.js", page, "*/*"));
        assert!(!b.blocks("https://cdn.example/video.m3u8", page, "*/*"));
        assert!(!b.blocks("not a url", page, "*/*"));
    }

    #[test]
    fn type_specific_rules_follow_the_inferred_type() {
        let b = NetworkBlocker::from_lists(&["||track.example^$script".to_string()]);
        let page = "https://player.example/";
        assert!(b.blocks("https://track.example/t.js?v=1", page, "*/*"));
        assert!(!b.blocks("https://track.example/pixel.gif", page, "image/webp,*/*"));
    }

    #[test]
    fn request_type_from_accept_then_extension() {
        assert_eq!(
            request_type("https://a.b/x", "text/html,application/xhtml+xml"),
            "subdocument"
        );
        assert_eq!(
            request_type("https://a.b/x", "text/css,*/*;q=0.1"),
            "stylesheet"
        );
        assert_eq!(
            request_type("https://a.b/x", "image/avif,image/webp"),
            "image"
        );
        assert_eq!(request_type("https://a.b/app.JS?x=1.png", "*/*"), "script");
        assert_eq!(request_type("https://a.b/seg.ts#t", "*/*"), "media");
        assert_eq!(request_type("https://a.b/api", "*/*"), "other");
    }

    fn rules(text: &str, cap: usize) -> Vec<serde_json::Value> {
        let json = to_content_rules_capped(&[text.to_string()], cap).unwrap();
        serde_json::from_str(&json).unwrap()
    }

    fn hides(out: &[serde_json::Value]) -> Vec<&serde_json::Value> {
        out.iter()
            .filter(|r| r["action"]["type"] == "css-display-none")
            .collect()
    }

    #[test]
    fn stale_store_files_keeps_current_and_unrelated() {
        let names = [
            "ContentRuleList-patina",
            "ContentRuleList-patina-v2",
            "other.db",
        ];
        assert_eq!(
            stale_store_files(names, "patina-v2"),
            vec!["ContentRuleList-patina"]
        );
    }

    #[test]
    fn negated_only_exception_leaves_hide_untouched() {
        let out = rules("##.x-ad\n~a.example#@#.x-ad\n", 100);
        let h = hides(&out);
        assert_eq!(h.len(), 1);
        assert!(h[0]["trigger"].get("unless-domain").is_none(), "{:?}", h[0]);
    }

    #[test]
    fn domainless_exception_cancels_generic_hide_everywhere() {
        let out = rules("##.wps-player-wrap\n#@#.wps-player-wrap\n", 100);
        assert!(hides(&out).is_empty(), "{out:?}");
    }

    #[test]
    fn site_exceptions_for_one_selector_merge() {
        let lists = [
            "##.promo\na.example#@#.promo\n".to_string(),
            "b.example#@#.promo\n".to_string(),
        ];
        let out: Vec<serde_json::Value> =
            serde_json::from_str(&to_content_rules_capped(&lists, 100).unwrap()).unwrap();
        let h = hides(&out);
        assert_eq!(h.len(), 1);
        assert_eq!(
            h[0]["trigger"]["unless-domain"],
            serde_json::json!(["*a.example", "*b.example"])
        );
    }

    #[test]
    fn everywhere_exception_wins_over_site_exceptions_in_either_order() {
        for lists in [
            ["##.promo\na.example#@#.promo\n", "#@#.promo\n"],
            ["##.promo\n#@#.promo\n", "a.example#@#.promo\n"],
        ] {
            let lists = lists.map(str::to_owned);
            let out: Vec<serde_json::Value> =
                serde_json::from_str(&to_content_rules_capped(&lists, 100).unwrap()).unwrap();
            assert!(hides(&out).is_empty(), "{out:?}");
        }
    }

    #[test]
    fn internationalised_domains_are_punycoded_not_dropped() {
        assert_eq!(
            ascii_line("||пример.рф^$script,domain=~тест.рф|a.com").as_deref(),
            Some("||xn--e1afmkfd.xn--p1ai^$script,domain=~xn--e1aybc.xn--p1ai|a.com")
        );
        assert_eq!(
            ascii_line("пример.рф,b.com##.ad").as_deref(),
            Some("xn--e1afmkfd.xn--p1ai,b.com##.ad")
        );
        assert_eq!(ascii_line("##.реклама"), None);
        let out = rules("||пример.рф^\n", 100);
        assert!(
            out.iter().any(|r| r["trigger"]["url-filter"]
                .as_str()
                .is_some_and(|f| f.contains("xn--e1afmkfd"))),
            "{out:?}"
        );
    }

    #[test]
    fn lone_cosmetic_exception_hides_nothing() {
        // uBO "unbreak" has `redtube.com#@#svg` with no `##svg` to cancel; it
        // must not become "hide every svg everywhere except redtube.com".
        let out = rules("redtube.com#@#svg\n", 100);
        assert!(hides(&out).is_empty(), "unexpected hide rules: {out:?}");
    }

    #[test]
    fn cosmetic_exception_still_cancels_its_generic_hide() {
        let out = rules("##.ad-banner\nsite.example#@#.ad-banner\n", 100);
        let h = hides(&out);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0]["action"]["selector"], ".ad-banner");
        assert_eq!(h[0]["trigger"]["unless-domain"][0], "*site.example");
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
            Some(now + Duration::from_secs(2 * 24 * 3600)),
            now
        ));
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
    fn crashed_lists_skipped() {
        assert!(!should_convert(Some(7), 7, true, false));
        assert!(!should_convert(Some(7), 7, false, false));
    }

    #[test]
    fn changed_lists_retried() {
        assert!(should_convert(Some(7), 8, true, true));
    }

    #[test]
    fn no_marker_converts_when_needed() {
        assert!(should_convert(None, 7, true, true));
        assert!(should_convert(None, 7, false, false));
        assert!(!should_convert(None, 7, false, true));
    }

    #[test]
    fn marker_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_marker(dir.path()), None);
        write_marker(dir.path(), 42).unwrap();
        assert_eq!(read_marker(dir.path()), Some(42));
        clear_marker(dir.path());
        assert_eq!(read_marker(dir.path()), None);
    }

    #[test]
    fn rule_cap_enforced() {
        let mut text: String = (0..50).map(|i| format!("||ad{i}.example.com^\n")).collect();
        text.push_str("@@||ok1.example.com^\n@@||ok2.example.com^\n");
        let ignores = |out: &[serde_json::Value]| {
            out.iter()
                .filter(|r| r["action"]["type"] == "ignore-previous-rules")
                .count()
        };
        let uncapped = rules(&text, 1000);
        assert!(uncapped.len() > 50);
        let out = rules(&text, 10);
        assert_eq!(out.len(), 10);
        // Two exceptions plus the document exception survive the cap.
        assert_eq!(ignores(&out), ignores(&uncapped));
    }

    #[test]
    fn badfilter_disables_target() {
        let out = rules(
            "||ads.example.com^\n||ads.example.com^$badfilter\n||keep.example.com^\n",
            100,
        );
        let text = serde_json::to_string(&out).unwrap();
        assert!(!text.contains(r"ads\\.example\\.com"), "{text}");
        assert!(text.contains(r"keep\\.example\\.com"), "{text}");
    }

    #[test]
    fn malformed_lines_do_not_panic() {
        let bad = [
            "||x.com^$domain=\u{fc}.xn--zz",
            "||\u{fc}ber.example^",
            "##.\u{fc}ber",
            "|ws://$~websocket",
            "@@|ws://$script,~websocket",
        ];
        let text = format!("{}\n||fine.example.com^\n", bad.join("\n"));
        let out = rules(&text, 100);
        let text = serde_json::to_string(&out).unwrap();
        assert!(text.contains(r"fine\\.example\\.com"));
        assert!(!text.contains("xn--zz") && !text.contains("ws:"));
    }

    #[test]
    #[ignore = "needs the app's cached filter lists"]
    fn converts_cached_real_lists() {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let dir = std::path::Path::new(&home).join(".cache/dev.patina.app/adblock");
        let texts: Vec<String> = FILTER_LISTS
            .iter()
            .filter_map(|(name, _)| std::fs::read_to_string(list_path(&dir, name)).ok())
            .collect();
        if texts.is_empty() {
            eprintln!("no cached lists in {}", dir.display());
            return;
        }
        let json = to_content_rules(&texts).unwrap();
        let n = serde_json::from_str::<Vec<serde_json::Value>>(&json)
            .unwrap()
            .len();
        eprintln!("converted {n} rules from {} lists", texts.len());
        assert!(n > 0 && n <= MAX_RULES);
    }
}
