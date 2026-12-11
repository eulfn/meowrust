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

/// The cache partition for a request made for the document or URL `url`: its site, or for a URL with no
/// host a fixed name per scheme (`file`, `data`), and `none` for anything else. Without the names, every
/// hostless document shared the empty partition, so a `file:` page's cached response could be served to a
/// `data:` page or a request with no document (P2-14 follow-up).
pub fn partition_of(url: &str) -> String {
    let site = site_of(url);
    if !site.is_empty() {
        return site;
    }
    match Url::parse(url).ok().as_ref().map(Url::scheme) {
        Some("file") => "file".to_owned(),
        Some("data") => "data".to_owned(),
        _ => "none".to_owned(),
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
