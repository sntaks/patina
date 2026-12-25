//! Navigation guard for the player webview: decides which URLs the embed's
//! frames may navigate to.

use url::Url;

use crate::providers::Provider;

/// Extra hosts each provider needs beyond its base host, keyed by provider key.
/// Filled from the Task 2 spike results (`docs/spike-results.md`).
/// `stellarconductornexus.com` is the player host vidsrc_mov and vsembed share;
/// allowed after the 2026-12-18 Android probe showed both play with it.
const EXTRA_HOSTS: &[(&str, &[&str])] = &[
    ("vidfast", &["vidfast.vc"]),
    ("vidsrc_mov", &["vidsrc.sh", "stellarconductornexus.com"]),
    ("vsembed", &["stellarconductornexus.com"]),
];

/// Label-aligned suffix match: `cdn.vixsrc.to` matches `vixsrc.to`,
/// `evilvixsrc.to` and `vixsrc.to.evil.com` do not.
pub fn host_allowed(host: &str, allow: &[String]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    allow.iter().any(|a| {
        let a = a.to_ascii_lowercase();
        host == a || host.ends_with(&format!(".{a}"))
    })
}

/// Applies to navigations of the player's frames, not only the top document.
/// Navigation is allowed to https URLs on an allowlisted host, to `about:`
/// and `data:` documents (players use them for frames and seeking), and to
/// `blob:` URLs created by an allowlisted origin (HLS/MSE playback).
/// Everything else is denied.
pub fn navigation_allowed(url: &Url, allow: &[String]) -> bool {
    match url.scheme() {
        "https" => url.host_str().is_some_and(|h| host_allowed(h, allow)),
        "about" | "data" => true,
        "blob" => match url.origin() {
            url::Origin::Tuple(scheme, host, _) => {
                scheme == "https" && host_allowed(&host.to_string(), allow)
            }
            url::Origin::Opaque(_) => false,
        },
        _ => false,
    }
}

/// The provider's base host (without a leading `www.`) plus its known extra hosts.
pub fn allowlist_for(p: &Provider) -> Vec<String> {
    let mut hosts = Vec::new();
    if let Some(host) = Url::parse(p.base_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
    {
        hosts.push(host.strip_prefix("www.").unwrap_or(&host).to_owned());
    }
    if let Some((_, extra)) = EXTRA_HOSTS.iter().find(|(k, _)| *k == p.key) {
        hosts.extend(extra.iter().map(|h| (*h).to_owned()));
    }
    hosts
}

/// For a WebView that reports sub-frame navigations only as requests (Android):
/// whether this request loads a frame document the guard denies. Main-frame
/// navigations and non-document requests are decided elsewhere.
pub fn subframe_document_denied(
    url: &str,
    main_frame: bool,
    accept: &str,
    allow: &[String],
) -> bool {
    !main_frame
        && accept.to_ascii_lowercase().contains("text/html")
        && !Url::parse(url).is_ok_and(|u| navigation_allowed(&u, allow))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::provider;

    #[test]
    fn only_foreign_subframe_documents_are_denied() {
        let allow = vec!["vidcore.to".to_string()];
        let html = "text/html,application/xhtml+xml";
        assert!(subframe_document_denied(
            "https://ads.example/pop",
            false,
            html,
            &allow
        ));
        assert!(!subframe_document_denied(
            "https://cdn.vidcore.to/p",
            false,
            html,
            &allow
        ));
        assert!(!subframe_document_denied(
            "about:blank",
            false,
            html,
            &allow
        ));
        assert!(subframe_document_denied(
            "http://vidcore.to/p",
            false,
            html,
            &allow
        ));
        assert!(!subframe_document_denied(
            "https://ads.example/x.js",
            false,
            "*/*",
            &allow
        ));
        assert!(!subframe_document_denied(
            "https://ads.example/pop",
            true,
            html,
            &allow
        ));
        assert!(subframe_document_denied("::", false, html, &allow));
    }

    fn allow() -> Vec<String> {
        vec!["vixsrc.to".to_owned()]
    }

    #[test]
    fn host_suffix_match_is_label_aligned() {
        assert!(host_allowed("cdn.vixsrc.to", &allow()));
        assert!(host_allowed("vixsrc.to", &allow()));
        assert!(host_allowed("VIXSRC.TO.", &allow()));
        assert!(!host_allowed("vixsrc.to.evil.com", &allow()));
        assert!(!host_allowed("evilvixsrc.to", &allow()));
    }

    #[test]
    fn navigation_rules_per_scheme() {
        let ok = |s: &str| navigation_allowed(&Url::parse(s).unwrap(), &allow());
        assert!(ok("https://vixsrc.to/movie/603"));
        assert!(ok("https://cdn.vixsrc.to/x"));
        assert!(!ok("http://vixsrc.to/x"));
        assert!(ok("about:blank"));
        assert!(ok("blob:https://vixsrc.to/3f2a-11"));
        assert!(!ok("blob:https://ads.example.com/3f2a"));
        assert!(!ok("blob:http://vixsrc.to/3f2a"));
        assert!(ok("data:text/html,hi"));
        assert!(!ok("javascript:alert(1)"));
        assert!(!ok("https://ads.example.com/"));
    }

    #[test]
    fn allowlist_strips_www() {
        let p = Provider {
            base_url: "https://www.example.org",
            ..*provider("vidcore").unwrap()
        };
        let hosts = allowlist_for(&p);
        assert_eq!(hosts[0], "example.org");
        assert!(host_allowed("www.example.org", &hosts));
    }

    #[test]
    fn shared_player_host_only_for_its_providers() {
        let shared = "player.stellarconductornexus.com";
        for key in ["vidsrc_mov", "vsembed"] {
            assert!(host_allowed(shared, &allowlist_for(provider(key).unwrap())));
        }
        assert!(!host_allowed(
            shared,
            &allowlist_for(provider("vidcore").unwrap())
        ));
    }
}
