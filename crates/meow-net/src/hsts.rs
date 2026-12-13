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

/// One host's entry: when the site's request runs out, whether it covers subdomains, and the site the
/// host belongs to, so the cap can hold one domain to its share (§[`MAX_HOSTS_PER_SITE`]).
struct Entry {
    expires: Instant,
    include_subdomains: bool,
    site: String,
}

/// How many hosts one run remembers. RFC 6797 lets a user agent cap what it keeps, and a page can walk
/// through as many hosts as it likes (a redirect chain, a mirror, images from a thousand domains), so
/// an uncapped table is memory a page chooses to spend. A few thousand entries of under a hundred bytes
/// is far more than a session visits, and the cap never takes away a host it has already learned: a new
/// host is simply not remembered at the limit (4dc9413 review B1 — evicting the oldest let a page drop
/// the protection of the site the user had opened first, a downgrade main does not have).
const MAX_HOSTS: usize = 4096;

/// How many hosts one site may hold while the table still has room. The share below is suspended until
/// the table is more than half full so a real site can list its hosts; a wildcard-certificate site can
/// list thousands, and giving it the whole free half left only about 33 sites able to exhaust a 4096
/// table (b5a5556 review 1). A quarter of the table is still far more than a site's `www`, `mail`,
/// `accounts` and `docs` put together, and the cap never forgets a host already learned.
const MAX_HOSTS_PER_SITE_EARLY: usize = MAX_HOSTS / 4;

/// How many hosts one site may hold **once the table is under pressure** (more than half of
/// [`MAX_HOSTS`] full), so a single wildcard domain cannot spend the whole table on itself. A site with
/// more hosts than this keeps the ones it learned and learns no more until the table empties. While the
/// table has room the looser [`MAX_HOSTS_PER_SITE_EARLY`] applies instead, so a real site listing its
/// hosts without `includeSubDomains` (`www`, `mail`, `accounts`, `docs`, …) still learns each of them
/// (b1f914c item 2).
const MAX_HOSTS_PER_SITE: usize = 64;

/// The hosts that have asked for https only, for this run.
#[derive(Default)]
struct Table {
    entries: HashMap<String, Entry>,
}

/// The table, for this run.
fn table() -> &'static Mutex<Table> {
    static TABLE: OnceLock<Mutex<Table>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(Table::default()))
}

/// The host `url` names, lowercased, and its scheme: `None` when the URL is not one this module can
/// read. Only `http` and `https` are of any interest.
fn host_and_scheme(url: &str) -> Option<(String, String)> {
    // The scheme is case-insensitive (RFC 3986 3.1), and `HTTP://host/x` is the same address as
    // `http://host/x`: a page naming it that way must not slip past the upgrade. `http::Uri` reads a
    // lower-case scheme only, so the scheme is lowered before it is parsed.
    let lowered;
    let url = match url.split_once("://") {
        Some((scheme, rest)) if scheme.bytes().any(|byte| byte.is_ascii_uppercase()) => {
            lowered = format!("{}://{rest}", scheme.to_ascii_lowercase());
            lowered.as_str()
        }
        _ => url,
    };
    let uri = ureq::http::Uri::try_from(url).ok()?;
    let host = uri.host()?.to_ascii_lowercase();
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    Some((host, scheme))
}

/// What one `Strict-Transport-Security` value asks for: the `max-age` in seconds, and whether
/// `includeSubDomains` is present. `None` when the value has no usable `max-age`, which RFC 6797 6.1.1
/// says to ignore, or when a directive name repeats: RFC 6797 6.1 says the whole header field is then
/// ignored, so the last `max-age` cannot win and a repeated `includeSubDomains` cannot stick. A token
/// this module does not know (`preload`, or anything else) is ignored, but a repetition of any name —
/// known or not — is still the malformed field the RFC says to drop.
fn parse(value: &str) -> Option<(u64, bool)> {
    let mut max_age = None;
    let mut include_subdomains = false;
    let mut seen: Vec<&str> = Vec::new();
    for directive in value.split(';') {
        let (name, argument) = match directive.split_once('=') {
            Some((name, argument)) => (name.trim(), Some(argument.trim().trim_matches('"'))),
            None => (directive.trim(), None),
        };
        if seen.iter().any(|seen| seen.eq_ignore_ascii_case(name)) {
            return None;
        }
        seen.push(name);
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
    remember(
        &mut table().lock().unwrap_or_else(|e| e.into_inner()),
        url,
        headers,
    );
}

/// `observe`, against a table the caller holds: the cap's test needs one of its own, so the headers
/// never touch the table the rest of the run shares.
fn remember(table: &mut Table, url: &str, headers: &ureq::http::HeaderMap) {
    let Some((host, scheme)) = host_and_scheme(url) else {
        return;
    };
    if scheme != "https" {
        return;
    }
    let now = Instant::now();
    for value in headers
        .get_all(ureq::http::header::STRICT_TRANSPORT_SECURITY)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        let Some((seconds, include_subdomains)) = parse(value) else {
            continue;
        };
        if seconds == 0 {
            table.entries.remove(&host);
            continue;
        }
        let expires = now + Duration::from_secs(seconds).min(MAX_AGE);
        if let Some(entry) = table.entries.get_mut(&host) {
            entry.expires = entry.expires.max(expires);
            entry.include_subdomains |= include_subdomains;
            crate::forget_certificates_under(&host, entry.include_subdomains);
            continue;
        }
        // Once the table is under pressure, a short `max-age` from a host nobody looked up again would
        // otherwise hold its slot for the rest of the run. `upgrade_in` drops expired entries on a
        // lookup; this is the same sweep for a new host, before any cap is applied (b5a5556 review 2).
        if table.entries.len() >= MAX_HOSTS / 2 {
            table.entries.retain(|_, entry| entry.expires > now);
        }
        // A new host is remembered only while both caps have room. At the limit it is *this* host that is
        // not learned, never one already protecting the user: a page can then only stop new hosts from
        // being learned, which is no worse than the run before HSTS existed (4dc9413 review B1).
        // The per-site share is for an attacking domain: while the table is under half full there is room
        // for a real site's many hosts, and the share takes over only once the table is under pressure.
        let site = crate::site::site_of(&format!("https://{host}"));
        let crowded = table.entries.len() > MAX_HOSTS / 2;
        let held = table
            .entries
            .values()
            .filter(|entry| entry.site == site)
            .count();
        if held >= MAX_HOSTS_PER_SITE_EARLY
            || (crowded && held >= MAX_HOSTS_PER_SITE)
            || table.entries.len() >= MAX_HOSTS
        {
            continue;
        }
        table.entries.insert(
            host.clone(),
            Entry {
                expires,
                include_subdomains,
                site,
            },
        );
        crate::forget_certificates_under(&host, include_subdomains);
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
    upgrade_in(&mut table().lock().unwrap_or_else(|e| e.into_inner()), url)
}

/// `upgrade`, against a table the caller holds.
fn upgrade_in(table: &mut Table, url: &str) -> Option<String> {
    let (host, scheme) = host_and_scheme(url)?;
    if scheme != "http" {
        return None;
    }
    let now = Instant::now();
    table.entries.retain(|_, entry| entry.expires > now);
    let live = table.entries.contains_key(&host)
        || (!is_numeric(&host)
            && parents(&host).any(|parent| {
                table
                    .entries
                    .get(parent)
                    .is_some_and(|e| e.include_subdomains)
            }));
    if !live {
        return None;
    }
    // Only the scheme changes, and the URL is taken apart at its `://` rather than at a lower-case
    // `http://` prefix — the scheme was matched case-insensitively, so `HTTP://` must be rewritten too.
    // A host the address reached on http's default port keeps the default: `http://host:80/` asks for
    // https on 443, not for TLS on the port a cleartext client was using. Any other port stays.
    let rest = url.split_once("://")?.1;
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    let authority = authority.strip_suffix(":80").unwrap_or(authority);
    Some(format!("https://{authority}{tail}"))
}

/// Whether `host` has a live entry — its own, or a parent's that covers subdomains. Used where a
/// certificate error must not offer the user a way through (RFC 6797 12.1): a host that asked for https
/// only gets no recourse at all, not a page that can accept the bad certificate.
pub fn hsts_known(host: &str) -> bool {
    let host = host.trim().trim_start_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    let mut table = table().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    table.entries.retain(|_, entry| entry.expires > now);
    table.entries.contains_key(&host)
        || (!is_numeric(&host)
            && parents(&host).any(|parent| {
                table
                    .entries
                    .get(parent)
                    .is_some_and(|entry| entry.include_subdomains)
            }))
}

/// Put an entry in the table without a response, for a test that needs a host to be HSTS-known before
/// any verified https load could have taught it — the self-signed fixtures in the tests never can.
/// Not part of the browser's behaviour; nothing in a normal run calls it.
#[doc(hidden)]
pub fn hsts_seed(host: &str, max_age_secs: u64) {
    let host = host.trim().trim_start_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return;
    }
    let mut table = table().lock().unwrap_or_else(|e| e.into_inner());
    table.entries.insert(
        host.clone(),
        Entry {
            expires: Instant::now() + Duration::from_secs(max_age_secs).min(MAX_AGE),
            include_subdomains: false,
            site: crate::site::site_of(&format!("https://{host}")),
        },
    );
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
    fn learning_hsts_drops_a_certificate_exception_it_covers() {
        let host = "hsts-drop.example";
        crate::accept_certificate(host, 443, &[7u8; 32]);
        assert!(crate::certificate_accepted(host, 443));
        observe(
            "https://hsts-drop.example/page",
            &headers("max-age=3600; includeSubDomains"),
        );
        assert!(
            !crate::certificate_accepted(host, 443),
            "an exception accepted before the HSTS entry stayed in force"
        );

        let sub = "deep.hsts-drop.example";
        crate::accept_certificate(sub, 443, &[8u8; 32]);
        observe(
            "https://hsts-drop.example/page",
            &headers("max-age=3600; includeSubDomains"),
        );
        assert!(
            !crate::certificate_accepted(sub, 443),
            "an exception covered by an existing includeSubDomains entry stayed in force"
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

    /// RFC 6797 6.1: a header field that carries more than one directive of the same name is ignored
    /// as a whole — the last `max-age` must not win and `includeSubDomains` must not stick.
    #[test]
    fn a_header_that_repeats_a_directive_is_ignored_whole() {
        observe(
            "https://hsts-repeat.example/page",
            &headers("max-age=60; max-age=31536000"),
        );
        assert_eq!(
            upgrade("http://hsts-repeat.example/x"),
            None,
            "the last max-age of a repeated directive was honoured"
        );

        observe(
            "https://hsts-repeat-sub.example/page",
            &headers("max-age=3600; includeSubDomains; includeSubDomains"),
        );
        assert_eq!(
            upgrade("http://hsts-repeat-sub.example/x"),
            None,
            "a repeated includeSubDomains was honoured"
        );

        // Directive names are case-insensitive, so two spellings are the same directive.
        observe(
            "https://hsts-repeat-case.example/page",
            &headers("MAX-AGE=3600; max-age=60"),
        );
        assert_eq!(
            upgrade("http://hsts-repeat-case.example/x"),
            None,
            "a repeated directive in another case was honoured"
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
    fn an_explicit_port_80_becomes_the_default_https_port() {
        // 30150b4 review 5: `http://host:80/` upgraded to `https://host:80/` reached a TLS client at port
        // 80 and failed, where the browser asks for `https://host/` and lands on 443.
        observe("https://hsts-eleven.example/page", &headers("max-age=3600"));
        assert_eq!(
            upgrade("http://hsts-eleven.example:80/a?b=1#c").as_deref(),
            Some("https://hsts-eleven.example/a?b=1#c")
        );
        assert_eq!(
            upgrade("http://hsts-eleven.example:80").as_deref(),
            Some("https://hsts-eleven.example")
        );
        // Any other port stays.
        assert_eq!(
            upgrade("http://hsts-eleven.example:8080/x").as_deref(),
            Some("https://hsts-eleven.example:8080/x")
        );
    }

    #[test]
    fn an_upper_case_scheme_is_upgraded_too() {
        // 30150b4 review 5: the scheme matched case-insensitively but the rewrite did not, so `HTTP://`
        // went out in the clear — a downgrade a page could choose on purpose.
        observe("https://hsts-twelve.example/page", &headers("max-age=3600"));
        assert_eq!(
            upgrade("HTTP://hsts-twelve.example/x").as_deref(),
            Some("https://hsts-twelve.example/x")
        );
        assert_eq!(
            upgrade("HtTp://hsts-twelve.example:80/x").as_deref(),
            Some("https://hsts-twelve.example/x")
        );
    }

    #[test]
    fn a_page_cannot_evict_the_protection_of_a_host_learned_before_it() {
        // 4dc9413 review B1: the cap dropped the entry seen first, so a page that named 256 hosts of its
        // own could take away the upgrade of the site the user visited earlier in the run — the
        // downgrade HSTS exists to prevent, which main never does. New entries are refused instead now,
        // and one site may hold only a handful.
        let mut table = Table::default();
        remember(
            &mut table,
            "https://bank.example/page",
            &headers("max-age=3600"),
        );
        for n in 0..300 {
            let url = format!("https://{n}.evil.test/img");
            remember(&mut table, &url, &headers("max-age=1"));
        }
        assert_eq!(
            upgrade_in(&mut table, "http://bank.example/x").as_deref(),
            Some("https://bank.example/x"),
            "a page took away the protection of a host learned earlier"
        );
        assert_eq!(
            table
                .entries
                .values()
                .filter(|entry| entry.site == "evil.test")
                .count(),
            300,
            "the page's hosts were not learned while the table had room"
        );
        // And a site with room is still learned.
        remember(
            &mut table,
            "https://shop.example/page",
            &headers("max-age=3600"),
        );
        assert!(upgrade_in(&mut table, "http://shop.example/x").is_some());
    }

    /// 01-hsts-per-site-share (b1f914c item 2): the per-site share is meant for an attacking domain, not
    /// for a real one. A large site that asks for HSTS per host without `includeSubDomains` on its parent
    /// — Google-style: `www`, `mail`, `accounts`, `docs`, `drive`, `maps`, … — used to stop being learned
    /// after its eighth host, and a later `http://` link to its ninth then went out in the clear.
    #[test]
    fn a_large_site_keeps_learning_hosts_while_the_table_has_room() {
        let mut table = Table::default();
        for n in 0..64 {
            remember(
                &mut table,
                &format!("https://h{n}.big.example/page"),
                &headers("max-age=3600"),
            );
        }
        assert_eq!(
            table.entries.len(),
            64,
            "a site lost hosts while the table was empty"
        );
        assert_eq!(
            upgrade_in(&mut table, "http://h8.big.example/x").as_deref(),
            Some("https://h8.big.example/x"),
            "the ninth host of one site was not learned"
        );
        assert_eq!(
            upgrade_in(&mut table, "http://h63.big.example/x").as_deref(),
            Some("https://h63.big.example/x")
        );
    }

    /// The share still applies once the table is more than half full, so one domain cannot spend it all,
    /// and it never takes away a host that was learned earlier.
    #[test]
    fn a_site_cannot_hold_more_than_its_share_once_the_table_is_under_pressure() {
        let mut table = Table::default();
        for n in 0..MAX_HOSTS / 2 + 1 {
            remember(
                &mut table,
                &format!("https://fill{n}.example/page"),
                &headers("max-age=3600"),
            );
        }
        assert!(table.entries.len() > MAX_HOSTS / 2, "the table is not full");
        remember(
            &mut table,
            "https://bank.example/page",
            &headers("max-age=3600"),
        );
        for n in 0..300 {
            remember(
                &mut table,
                &format!("https://g{n}.evil.test/img"),
                &headers("max-age=3600"),
            );
        }
        let held = table
            .entries
            .values()
            .filter(|entry| entry.site == "evil.test")
            .count();
        assert_eq!(
            held, MAX_HOSTS_PER_SITE,
            "one site spent more than its share under pressure"
        );
        assert!(
            upgrade_in(&mut table, "http://bank.example/x").is_some(),
            "the share took away a host learned earlier"
        );
    }

    /// The table has a total too: at the cap a new host is not learned, and nothing already learned is
    /// dropped for it.
    #[test]
    fn the_table_refuses_new_hosts_instead_of_forgetting_learned_ones() {
        let mut table = Table::default();
        remember(
            &mut table,
            "https://bank.example/page",
            &headers("max-age=3600"),
        );
        for n in 0..MAX_HOSTS + 20 {
            remember(
                &mut table,
                &format!("https://host-{n}.example/page"),
                &headers("max-age=3600"),
            );
        }
        assert_eq!(table.entries.len(), MAX_HOSTS, "the table outgrew its cap");
        assert!(
            upgrade_in(&mut table, "http://bank.example/x").is_some(),
            "the cap forgot a host that was learned first"
        );
        assert_eq!(
            upgrade_in(
                &mut table,
                &format!("http://host-{}.example/x", MAX_HOSTS + 19)
            ),
            None,
            "a host past the cap was learned anyway"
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

    /// b5a5556 review 2: `upgrade_in` drops an expired entry only when that exact host is looked up, so
    /// a run that never asks for the `max-age=1` hosts again keeps their slots until the table fills and
    /// then refuses every new host. A sweep on insert frees them; the test ages a full table without
    /// sleeping through a real expiry.
    #[test]
    fn expired_entries_give_their_slots_back_to_new_hosts() {
        let mut table = Table::default();
        for n in 0..MAX_HOSTS {
            remember(
                &mut table,
                &format!("https://junk-{n}.example/page"),
                &headers("max-age=3600"),
            );
        }
        assert_eq!(table.entries.len(), MAX_HOSTS, "the table was not filled");
        for entry in table.entries.values_mut() {
            entry.expires = Instant::now() - Duration::from_secs(1);
        }
        remember(
            &mut table,
            "https://late.example/page",
            &headers("max-age=3600"),
        );
        assert!(
            upgrade_in(&mut table, "http://late.example/x").is_some(),
            "a host visited after the junk expired was not learned"
        );
    }

    /// b5a5556 review 1: while the table is under half full the per-site share is suspended, so one
    /// wildcard-certificate site can take 2049 of 4096 slots and about 33 sites exhaust the table. The
    /// free half still has to be shared, or no host visited later in the run is learned.
    #[test]
    fn one_site_cannot_take_the_free_half_of_the_table() {
        let mut table = Table::default();
        for n in 0..MAX_HOSTS / 2 + 1 {
            remember(
                &mut table,
                &format!("https://wild-{n}.big.example/page"),
                &headers("max-age=3600"),
            );
        }
        let held = table
            .entries
            .values()
            .filter(|entry| entry.site == "big.example")
            .count();
        assert!(
            held <= MAX_HOSTS / 4,
            "one site took {held} hosts while the table had room"
        );
    }
}
