//! Strict-Transport-Security (S-hsts). A site that answers over https with
//! `Strict-Transport-Security: max-age=…` has asked to be reached over https only. The downgrade the
//! header exists to prevent is the *next* plain `http://` request for that host — a link, a typed
//! address, a redirect target — which would be sent in the clear before the site could redirect it.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// RFC 6797 lets a user agent cap what it will remember, and a `max-age` far in the future must not
/// overflow the clock. Ten years is far past what any site asks for, and no entry here can outlive
/// the run anyway: the table is in memory and there is no profile file (a stored table is a separate
/// decision), so a restart re-learns it from the sites visited again and a site never visited has no
/// entry, exactly as in a fresh browser profile.
const MAX_AGE: Duration = Duration::from_secs(10 * 365 * 24 * 60 * 60);

/// One host's entry: when the site's request runs out, and whether it covers subdomains.
struct Entry {
    expires: Instant,
    include_subdomains: bool,
}

/// The hosts that have asked for https only, for this run.
fn table() -> &'static Mutex<HashMap<String, Entry>> {
    static TABLE: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The host `url` names, lowercased, and its scheme: `None` when the URL is not one this module can
/// read. Only `http` and `https` are of any interest.
fn host_and_scheme(url: &str) -> Option<(String, String)> {
    let uri = ureq::http::Uri::try_from(url).ok()?;
    let host = uri.host()?.to_ascii_lowercase();
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    Some((host, scheme))
}

/// What one `Strict-Transport-Security` value asks for: the `max-age` in seconds, and whether
/// `includeSubDomains` is present. `None` when the value has no usable `max-age`, which RFC 6797 6.1.1
/// says to ignore. A token this module does not know (`preload`, or anything else) is ignored: the
/// header's own rules say unknown directives are not an error.
fn parse(value: &str) -> Option<(u64, bool)> {
    let mut max_age = None;
    let mut include_subdomains = false;
    for directive in value.split(';') {
        let (name, argument) = match directive.split_once('=') {
            Some((name, argument)) => (name.trim(), Some(argument.trim().trim_matches('"'))),
            None => (directive.trim(), None),
        };
        if name.eq_ignore_ascii_case("max-age") {
            max_age = argument.and_then(|value| value.parse::<u64>().ok());
        } else if name.eq_ignore_ascii_case("includeSubDomains") {
            include_subdomains = true;
        }
    }
    max_age.map(|seconds| (seconds, include_subdomains))
}

/// Read the header off a response. Only an https response counts: RFC 6797 7.2 says a user agent must
/// ignore `Strict-Transport-Security` received over http, and honouring one would let a plain-text
/// response force the browser to https. `max-age=0` is how a site asks to be forgotten. Any other
/// value can only strengthen what this host already asked for — the entry keeps the longer lifetime
/// and never loses `includeSubDomains` — so a later, weaker header cannot take back what a stronger
/// one asked for.
pub(crate) fn observe(url: &str, headers: &ureq::http::HeaderMap) {
    let Some((host, scheme)) = host_and_scheme(url) else {
        return;
    };
    if scheme != "https" {
        return;
    }
    for value in headers
        .get_all(ureq::http::header::STRICT_TRANSPORT_SECURITY)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        let Some((seconds, include_subdomains)) = parse(value) else {
            continue;
        };
        let mut table = table().lock().unwrap();
        if seconds == 0 {
            table.remove(&host);
            continue;
        }
        let expires = Instant::now() + Duration::from_secs(seconds).min(MAX_AGE);
        let entry = table.entry(host.clone()).or_insert(Entry {
            expires,
            include_subdomains,
        });
        entry.expires = entry.expires.max(expires);
        entry.include_subdomains |= include_subdomains;
    }
}

/// The URL to request instead of `url`: `https://…` when the host — or, when its entry asks for it,
/// one of its parent domains — asked for https only and that entry is still live, `None` otherwise.
///
/// Only the scheme changes: the host, port, path, query and fragment are left exactly as they were, so
/// the address is never rewritten (no `www.`, no default port, no trailing slash), and a URL that
/// already says https is left alone. An expired entry is dropped here, the clock being the only thing
/// that ends one. There is no fallback to the original `http://` URL anywhere: a request that cannot
/// be made over https fails as a request, it is not quietly sent in the clear.
pub(crate) fn upgrade(url: &str) -> Option<String> {
    let (host, scheme) = host_and_scheme(url)?;
    if scheme != "http" {
        return None;
    }
    let mut table = table().lock().unwrap();
    let now = Instant::now();
    table.retain(|_, entry| entry.expires > now);
    let live = table.contains_key(&host)
        || (!is_numeric(&host)
            && parents(&host)
                .any(|parent| table.get(parent).is_some_and(|e| e.include_subdomains)));
    if !live {
        return None;
    }
    // Only the scheme: everything after `http://` is carried over untouched.
    url.strip_prefix("http://")
        .map(|rest| format!("https://{rest}"))
}

/// Whether `host` is a numeric address. RFC 6797 6.1 ignores `includeSubDomains` for one, and it has
/// no subdomains to cover anyway.
fn is_numeric(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
}

/// The domains above `host`, at each dot: `a.b.example.com` gives `b.example.com`, then `example.com`.
/// A domain that merely ends in the same characters (`nothsts-three.example` against
/// `hsts-three.example`) is not a parent, because only dots split a domain.
fn parents(host: &str) -> impl Iterator<Item = &str> {
    host.match_indices('.').map(|(dot, _)| &host[dot + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header map with one `Strict-Transport-Security` value.
    fn headers(value: &str) -> ureq::http::HeaderMap {
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert(
            ureq::http::header::STRICT_TRANSPORT_SECURITY,
            value.parse().unwrap(),
        );
        headers
    }

    #[test]
    fn a_usable_header_upgrades_that_host_only() {
        observe("https://hsts-one.example/page", &headers("max-age=3600"));
        assert_eq!(
            upgrade("http://hsts-one.example/next").as_deref(),
            Some("https://hsts-one.example/next")
        );
        assert_eq!(
            upgrade("http://sub.hsts-one.example/next"),
            None,
            "a subdomain without includeSubDomains"
        );
        assert_eq!(
            upgrade("https://hsts-one.example/next"),
            None,
            "already https"
        );
        assert_eq!(
            upgrade("http://hsts-other.example/next"),
            None,
            "another host"
        );

        // Only the scheme changes: host, port, path, query and fragment stay.
        observe(
            "https://hsts-two.example:8443/page",
            &headers("max-age=3600"),
        );
        assert_eq!(
            upgrade("http://hsts-two.example:8443/a?b=1#c").as_deref(),
            Some("https://hsts-two.example:8443/a?b=1#c")
        );
    }

    #[test]
    fn include_subdomains_covers_a_subdomain_and_only_at_a_dot() {
        observe(
            "https://hsts-three.example/page",
            &headers("max-age=3600; includeSubDomains"),
        );
        assert_eq!(
            upgrade("http://deep.sub.hsts-three.example/x").as_deref(),
            Some("https://deep.sub.hsts-three.example/x")
        );
        assert_eq!(
            upgrade("http://nothsts-three.example/x"),
            None,
            "a suffix that is not a dot boundary"
        );
    }

    #[test]
    fn a_header_without_a_usable_max_age_is_ignored_and_unknown_tokens_are_harmless() {
        observe(
            "https://hsts-four.example/page",
            &headers("includeSubDomains; preload"),
        );
        assert_eq!(upgrade("http://hsts-four.example/x"), None, "no max-age");
        observe(
            "https://hsts-five.example/page",
            &headers("max-age=abc; includeSubDomains"),
        );
        assert_eq!(
            upgrade("http://hsts-five.example/x"),
            None,
            "an unparseable max-age"
        );
        observe(
            "https://hsts-six.example/page",
            &headers("max-age=3600; preload; foo=bar"),
        );
        assert_eq!(
            upgrade("http://hsts-six.example/x").as_deref(),
            Some("https://hsts-six.example/x"),
            "unknown tokens do not stop the header"
        );
    }

    #[test]
    fn a_header_over_http_is_ignored_entirely() {
        observe("http://hsts-seven.example/page", &headers("max-age=3600"));
        assert_eq!(upgrade("http://hsts-seven.example/x"), None);
    }

    #[test]
    fn max_age_zero_forgets_the_host() {
        observe("https://hsts-eight.example/page", &headers("max-age=3600"));
        assert!(upgrade("http://hsts-eight.example/x").is_some());
        observe("https://hsts-eight.example/page", &headers("max-age=0"));
        assert_eq!(upgrade("http://hsts-eight.example/x"), None);
    }

    #[test]
    fn a_weaker_second_header_never_weakens_the_entry() {
        observe(
            "https://hsts-nine.example/page",
            &headers("max-age=3600; includeSubDomains"),
        );
        observe("https://hsts-nine.example/page", &headers("max-age=60"));
        assert_eq!(
            upgrade("http://sub.hsts-nine.example/x").as_deref(),
            Some("https://sub.hsts-nine.example/x"),
            "the second header dropped includeSubDomains"
        );
    }

    #[test]
    fn an_expired_entry_is_dropped() {
        observe("https://hsts-ten.example/page", &headers("max-age=1"));
        assert!(upgrade("http://hsts-ten.example/x").is_some());
        std::thread::sleep(Duration::from_millis(1_100));
        assert_eq!(
            upgrade("http://hsts-ten.example/x"),
            None,
            "still live past its max-age"
        );
    }
}
