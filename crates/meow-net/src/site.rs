//! Which requests are first-party (D30): a sub-resource is first-party when its host shares the
//! document's registrable domain, and only first-party requests use the cookie jar.

use blitz_traits::net::Url;

/// The part of `host` that identifies the site: its registrable domain from the Public Suffix List
/// (`example.co.uk`, not `co.uk`; `a.github.io`, not `github.io`), so `attacker.github.io` and
/// `victim.github.io` are two sites, not one (B4/S4, D73). `psl` keeps that list compiled in, so the
/// check needs no runtime file or network. A host the list has no registrable domain for — an IP
/// address, `localhost`, or a bare public suffix — is its own site, which is right for those.
fn site_key(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    // An IP address (v4 all digits and dots, v6 with a colon) and a single-label host (`localhost`)
    // are their own site: the PSL has no entry for them and would read `127.0.0.1` as `0.1`, which
    // would make every `…0.1` address one site.
    let is_ip = host.contains(':') || host.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if is_ip || !host.contains('.') {
        return host;
    }
    psl::domain_str(&host).map(str::to_owned).unwrap_or(host)
}

/// The site `url` belongs to, the same notion [`same_site`] compares; empty for a URL with no host
/// (`file:`, `data:`) or an unparseable one. It is the cache's partition (P2-14).
pub fn site_of(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(site_key))
        .unwrap_or_default()
}

/// Partition name for a `file:` document. It ends in `:`, which no host can contain — a host has a colon
/// only inside an IPv6 bracket pair, and such a host starts with `[` — so a single-label intranet host
/// called `file` gets a partition of its own instead of sharing this one (f8014c6 review, P2-14
/// follow-up: `http://file/` used to share the `file:` documents' cache partition and each could read
/// the other's cached response).
pub const FILE_PARTITION: &str = "file:";
/// Partition name for a `data:` document: no host can be `data:` either, for the same reason.
pub const DATA_PARTITION: &str = "data:";
/// Partition name for a request with no document at all, and for one whose document URL names no host:
/// no host can be `none:` either.
pub const NO_DOCUMENT_PARTITION: &str = "none:";

/// The cache partition for a request made for the document or URL `url`: its site, or for a URL with no
/// host a fixed name per scheme ([`FILE_PARTITION`], [`DATA_PARTITION`]), and [`NO_DOCUMENT_PARTITION`]
/// for anything else. Without the names, every hostless document shared the empty partition, so a `file:`
/// page's cached response could be served to a `data:` page or a request with no document (P2-14
/// follow-up). Each name carries a `:`, so no host can be mistaken for one of them.
pub fn partition_of(url: &str) -> String {
    let site = site_of(url);
    if !site.is_empty() {
        return site;
    }
    match Url::parse(url).ok().as_ref().map(Url::scheme) {
        Some("file") => FILE_PARTITION.to_owned(),
        Some("data") => DATA_PARTITION.to_owned(),
        _ => NO_DOCUMENT_PARTITION.to_owned(),
    }
}

/// True when `url` is plain `http` while the document at `doc_url` is `https`: mixed content, which this
/// browser refuses instead of fetching (S5). An http script on an https page is script injection for
/// any network attacker, and a stylesheet or an image is the same mix at lower stakes. A missing or
/// unparseable document URL is not https, so nothing is refused for a page whose scheme we do not know
/// (`file:`, `data:`), and an https sub-resource on an https page is not a mix.
pub fn mixed_content(doc_url: Option<&str>, url: &str) -> bool {
    let scheme = |s: &str| Url::parse(s).ok().map(|u| u.scheme().to_owned());
    match (doc_url.and_then(scheme), scheme(url)) {
        (Some(document), Some(target)) => document == "https" && target == "http",
        _ => false,
    }
}

/// The scheme, host and port of `doc_url`: what a request's `Origin` header names (S4). `None` for an
/// unparseable URL or one with no host (`file:`, `data:`), the same set [`same_site`] refuses to
/// compare. A default port is left out, as the `Origin` header's own grammar requires.
pub fn origin(doc_url: &str) -> Option<String> {
    let url = Url::parse(doc_url).ok()?;
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

/// True when `url` is on the same site as the document at `doc_url`. No document, an unparseable URL or
/// a host-less document (`file://`, `data:`) is never the same site.
pub fn same_site(doc_url: Option<&str>, url: &str) -> bool {
    let host = |s: &str| Url::parse(s).ok().and_then(|u| u.host_str().map(site_key));
    match (doc_url.and_then(host), host(url)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Whether `ip` is this machine or the local network: loopback, private, link-local, carrier-grade
/// NAT, unspecified, or an IPv4-mapped IPv6 address of one of those.
pub(crate) fn local_address(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return local_address(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Whether a host, as written in a URL, is this machine or the local network on its face.
pub(crate) fn local_host(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return local_address(ip);
    }
    let lower = bare.to_ascii_lowercase();
    lower == "localhost" || lower.ends_with(".localhost")
}

/// Where a lookup found a host: `Public` when any lookup of it answered an address outside this
/// machine and the local network, `Local` when only a top-level load's lookup found local ones and
/// none ever found it outside.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reach {
    Local,
    Public,
}

/// How many hosts [`REACH`] remembers. Past it a new `Local` entry is not kept, so a LAN site loaded
/// after the map filled is judged as a public page is (the safe side), and a new `Public` entry takes
/// a `Local` one's place. A `Public` entry is never pushed out.
const MAX_REACH_HOSTS: usize = 4096;

/// Each host this process resolved, by where it answered. A name is judged by its address, not its
/// spelling: `nas.local` or `intranet.corp.example` answering a LAN address is a local page, whose
/// requests to its own host must load. `Public` comes from any lookup that answered outside, and is
/// for good: a host once found at a public address stays a public page's host even after it is
/// rebound to 127.0.0.1 and opened again. Every way an attacker's bytes can sit under a host (the
/// HTTP cache, a pooled connection, a redirect hop) starts with a lookup at a public address, so a
/// page can neither `window.open` its own rebound name nor bring back a cached copy to free its
/// own-host requests. `Local` comes only from a top-level load, and only for a host never found
/// outside.
// bounded: MAX_REACH_HOSTS entries, enforced in `record_resolved`.
static REACH: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Reach>>> =
    std::sync::LazyLock::new(Default::default);

/// Record where a lookup of `host` resolved: `Public` when any address it answered is outside this
/// machine and the local network, whatever made the lookup; `Local` when all are inside it, only for
/// a top-level load's lookup. A `Public` host keeps its mark.
pub(crate) fn record_resolved(
    host: &str,
    addrs: impl IntoIterator<Item = std::net::IpAddr>,
    top_level: bool,
) {
    let mut any = false;
    let mut public = false;
    for ip in addrs {
        any = true;
        public |= !local_address(ip);
    }
    if !any || !(public || top_level) {
        return;
    }
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let mut reach = REACH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    mark_reach(&mut reach, host, public, MAX_REACH_HOSTS);
}

/// [`record_resolved`]'s rule on a map of its own, so a test can hold the cap without filling the
/// process-wide one.
fn mark_reach(
    reach: &mut std::collections::HashMap<String, Reach>,
    host: String,
    public: bool,
    cap: usize,
) {
    match (public, reach.get(&host).copied()) {
        (_, Some(Reach::Public)) | (false, Some(Reach::Local)) => {}
        (true, Some(Reach::Local)) => {
            reach.insert(host, Reach::Public);
        }
        (false, None) => {
            if reach.len() < cap {
                reach.insert(host, Reach::Local);
            }
        }
        (true, None) => {
            if reach.len() >= cap {
                let local = reach
                    .iter()
                    .find(|(_, r)| **r == Reach::Local)
                    .map(|(h, _)| h.clone());
                match local {
                    Some(evicted) => {
                        reach.remove(&evicted);
                    }
                    // Every entry is Public: an absent host is judged anyway, so the new one is
                    // treated just as a Public entry would be.
                    None => return,
                }
            }
            reach.insert(host, Reach::Public);
        }
    }
}

/// Whether a top-level load found `host` on this machine or the local network, and none ever found
/// it outside.
fn loaded_local(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    REACH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&host)
        .is_some_and(|r| *r == Reach::Local)
}

/// Whether the document at `doc_url` is a public page: an http(s) page whose host is not this machine
/// or the local network, by its spelling or by where its top-level load found it. A `file:` page, or
/// one with no host, is the user's own and is not public. The one copy of the rule: sockets
/// (`ws.rs`) and every other request ask it here.
pub(crate) fn public_document(doc_url: &str) -> bool {
    let Ok(url) = Url::parse(doc_url) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https")
        && url
            .host_str()
            .is_some_and(|h| !local_host(h) && !loaded_local(h))
}

/// Why a request from the page at `doc_url` to `url` may not leave, when it is a public page reaching
/// this machine or the local network: by the host as written, or by any address it resolves to (so a
/// name pointed at 127.0.0.1 is refused too). `None` when it may.
pub(crate) fn private_network_refusal(doc_url: &str, url: &str) -> Option<String> {
    use std::net::ToSocketAddrs;
    if !public_document(doc_url) {
        return None;
    }
    let target = Url::parse(url).ok()?;
    let host = target.host_str()?;
    let why = || Some("a public page may not reach this machine or the local network".to_owned());
    if local_host(host) {
        return why();
    }
    let port = target.port_or_known_default().unwrap_or(80);
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let local = (bare, port)
        .to_socket_addrs()
        .is_ok_and(|mut addrs| addrs.any(|a| local_address(a.ip())));
    if local { why() } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sub-resource's lookup marks a host public when it answered outside, and never marks one
    /// local: only a top-level load may say a host's pages are local.
    #[test]
    fn only_a_top_level_lookup_marks_a_host_local() {
        let local: std::net::IpAddr = "192.168.1.9".parse().unwrap();
        let public: std::net::IpAddr = "93.184.216.34".parse().unwrap();
        record_resolved("sub-local.reach.test", [local], false);
        assert!(
            !loaded_local("sub-local.reach.test"),
            "a sub-resource marked a host local"
        );
        record_resolved("top-local.reach.test", [local], true);
        assert!(loaded_local("top-local.reach.test"));
        record_resolved("top-local.reach.test", [public], false);
        assert!(
            !loaded_local("top-local.reach.test"),
            "a public sub-resource lookup did not win"
        );
    }

    /// A `Public` mark is never changed back or pushed out; at the cap a new `Local` host is
    /// not kept (so it is judged), and a new `Public` host takes a `Local` one's place.
    #[test]
    fn a_public_mark_stays_and_the_reach_map_keeps_its_cap() {
        let mut reach = std::collections::HashMap::new();
        mark_reach(&mut reach, "a.test".into(), true, 3);
        mark_reach(&mut reach, "a.test".into(), false, 3);
        assert_eq!(
            reach.get("a.test"),
            Some(&Reach::Public),
            "a Public mark went back"
        );
        mark_reach(&mut reach, "b.test".into(), false, 3);
        mark_reach(&mut reach, "b.test".into(), true, 3);
        assert_eq!(
            reach.get("b.test"),
            Some(&Reach::Public),
            "a public load did not win"
        );
        mark_reach(&mut reach, "c.test".into(), false, 3);
        mark_reach(&mut reach, "d.test".into(), false, 3);
        assert_eq!(reach.len(), 3);
        assert!(
            !reach.contains_key("d.test"),
            "a Local host was kept past the cap"
        );
        mark_reach(&mut reach, "e.test".into(), true, 3);
        assert_eq!(reach.len(), 3);
        assert_eq!(reach.get("e.test"), Some(&Reach::Public));
        assert!(
            !reach.contains_key("c.test"),
            "the new Public host did not take the Local's place"
        );
        mark_reach(&mut reach, "f.test".into(), true, 3);
        assert_eq!(reach.len(), 3, "a Public entry was pushed out");
        assert!(
            ["a.test", "b.test", "e.test"]
                .iter()
                .all(|h| reach.get(*h) == Some(&Reach::Public))
        );
    }

    #[test]
    fn only_the_scheme_mix_is_mixed_content() {
        // S5: https document + http sub-resource is the one refused combination.
        assert!(mixed_content(
            Some("https://example.test/page"),
            "http://example.test/app.js"
        ));
        assert!(!mixed_content(
            Some("https://example.test/page"),
            "https://example.test/app.js"
        ));
        assert!(!mixed_content(
            Some("http://example.test/page"),
            "http://example.test/app.js"
        ));
        // A document whose scheme we do not know refuses nothing, and neither does a data: sub-resource.
        assert!(!mixed_content(None, "http://example.test/app.js"));
        assert!(!mixed_content(
            Some("file:///tmp/page.html"),
            "http://example.test/a.png"
        ));
        assert!(!mixed_content(
            Some("https://example.test/p"),
            "data:image/png;base64,AA"
        ));
        assert!(!mixed_content(Some("https://example.test/p"), "not a url"));
    }

    #[test]
    fn origins_are_what_an_origin_header_carries() {
        // S4: the value the `Origin` header gets is scheme, host and port, with a default port left
        // out, and nothing at all for a URL that has no host to name.
        assert_eq!(
            origin("http://127.0.0.1:8080/form"),
            Some("http://127.0.0.1:8080".to_owned())
        );
        assert_eq!(
            origin("https://example.com/a/b"),
            Some("https://example.com".to_owned())
        );
        assert_eq!(
            origin("https://example.com:443/a"),
            Some("https://example.com".to_owned()),
            "the default port is not part of an origin"
        );
        assert_eq!(
            origin("http://[::1]:8080/"),
            Some("http://[::1]:8080".to_owned())
        );
        assert_eq!(origin("file:///tmp/page.html"), None);
        assert_eq!(origin("data:text/html,x"), None);
        assert_eq!(origin("not a url"), None);
        assert_eq!(origin(""), None);
    }

    #[test]
    fn site_keys_are_registrable_domains_from_the_psl() {
        assert_eq!(site_key("www.example.com"), "example.com");
        assert_eq!(site_key("a.b.example.co.uk"), "example.co.uk");
        assert_eq!(site_key("example.com."), "example.com");
        // Private suffixes are real suffixes: two pages under *.github.io are two sites (B4).
        assert_eq!(site_key("attacker.github.io"), "attacker.github.io");
        assert_eq!(site_key("victim.github.io"), "victim.github.io");
        assert_eq!(site_key("a.herokuapp.com"), "a.herokuapp.com");
        assert_eq!(site_key("localhost"), "localhost");
        assert_eq!(site_key("127.0.0.1"), "127.0.0.1");
        assert_eq!(site_key("[::1]"), "[::1]");
    }

    #[test]
    fn same_site_rules() {
        let doc = Some("https://www.example.com/page");
        assert!(same_site(doc, "https://static.example.com/a.css"));
        assert!(same_site(doc, "http://example.com:8080/x"));
        assert!(!same_site(doc, "https://example.org/a.css"));
        assert!(!same_site(doc, "https://evilexample.com/a.css"));
        assert!(!same_site(Some("https://a.co.uk/"), "https://b.co.uk/"));
        // B4/S4: private suffixes used to be one site under the two-label shortcut.
        assert!(!same_site(
            Some("https://attacker.github.io/page"),
            "https://victim.github.io/transfer"
        ));
        assert!(same_site(
            Some("https://a.github.io/page"),
            "https://a.github.io/transfer"
        ));
        assert!(!same_site(
            Some("file:///tmp/p.html"),
            "https://example.com/"
        ));
        assert!(!same_site(None, "https://example.com/"));
        assert!(!same_site(
            Some("http://localhost:1/"),
            "http://127.0.0.1:1/"
        ));
    }

    /// P2-14 follow-up (f8014c6 review): the hostless partition names were `file`, `data` and `none` —
    /// each also the site of a single-label intranet host, so `http://file/` shared a cache partition
    /// with every `file:` document and one could read the other's cached response. A name with a `:` in
    /// it is one no host can be: a host never contains a colon outside an IPv6 bracket pair, and such a
    /// host starts with `[`.
    #[test]
    fn a_hostless_partition_name_is_one_no_host_can_have() {
        assert_eq!(partition_of("file:///tmp/page.html"), "file:");
        assert_eq!(partition_of("data:text/html,x"), "data:");
        assert_eq!(partition_of("about:blank"), "none:");
        assert_eq!(partition_of(""), "none:");
        // The intranet hosts that carry those old names are sites of their own, in their own partitions.
        assert_eq!(partition_of("http://file/"), "file");
        assert_eq!(partition_of("http://data/"), "data");
        assert_eq!(partition_of("http://none/"), "none");
        // A real site is unchanged; a port is not part of it.
        assert_eq!(partition_of("https://a.example.com/x"), "example.com");
        assert_eq!(partition_of("http://127.0.0.1:8080/x"), "127.0.0.1");
    }

    #[test]
    fn local_hosts_and_addresses_are_this_machine_or_the_local_network() {
        for host in [
            "127.0.0.1",
            "localhost",
            "a.localhost",
            "10.0.0.2",
            "192.168.1.1",
            "[::1]",
            "169.254.0.1",
            "100.64.0.1",
        ] {
            assert!(local_host(host), "{host}");
        }
        for host in ["8.8.8.8", "example.com", "[2001:db8::1]"] {
            assert!(!local_host(host), "{host}");
        }
    }

    #[test]
    fn only_a_public_page_is_kept_off_the_local_network() {
        assert!(private_network_refusal("http://example.com/", "http://127.0.0.1:1/").is_some());
        assert!(private_network_refusal("http://example.com/", "http://localhost/").is_some());
        assert!(private_network_refusal("http://127.0.0.1:2/", "http://127.0.0.1:1/").is_none());
        assert!(private_network_refusal("file:///tmp/a.html", "http://127.0.0.1:1/").is_none());
    }
}
