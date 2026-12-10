//! Which requests are first-party (D30): a sub-resource is first-party when its host shares the
//! document's registrable domain, and only first-party requests use the cookie jar.

use blitz_traits::net::Url;

/// Second-level labels that act as part of a public suffix under a two-letter country code
/// (`example.co.uk`, `example.com.au`).
// shortcut: this stands in for the Public Suffix List (the `publicsuffix` crate is not a dependency):
// it misjudges suffixes outside the pattern (`*.github.io` pages count as one site, `co.jp`-style
// names under a 3-letter TLD are missed); replace it when a finding approves the crate.
const CC_SECOND_LEVEL: [&str; 8] = ["co", "com", "org", "net", "gov", "edu", "ac", "ne"];

/// The part of `host` that identifies the site: the host itself for an IP address, `localhost` or any
/// single label, else the last two labels (three under a country code such as `co.uk`).
fn registrable_domain(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    // IPv6 hosts arrive in brackets and contain colons; IPv4 are all digits and dots.
    let is_ip = host.contains(':') || host.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let labels: Vec<&str> = host.split('.').collect();
    if is_ip || labels.len() <= 2 {
        return host;
    }
    let keep = match labels[labels.len() - 1].len() == 2
        && CC_SECOND_LEVEL.contains(&labels[labels.len() - 2])
    {
        true => 3,
        false => 2,
    };
    labels[labels.len() - keep..].join(".")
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
    let host = |s: &str| {
        Url::parse(s)
            .ok()
            .and_then(|u| u.host_str().map(registrable_domain))
    };
    match (doc_url.and_then(host), host(url)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn registrable_domains() {
        assert_eq!(registrable_domain("www.example.com"), "example.com");
        assert_eq!(registrable_domain("a.b.example.co.uk"), "example.co.uk");
        assert_eq!(registrable_domain("example.com."), "example.com");
        assert_eq!(registrable_domain("localhost"), "localhost");
        assert_eq!(registrable_domain("127.0.0.1"), "127.0.0.1");
        assert_eq!(registrable_domain("[::1]"), "[::1]");
    }

    #[test]
    fn same_site_rules() {
        let doc = Some("https://www.example.com/page");
        assert!(same_site(doc, "https://static.example.com/a.css"));
        assert!(same_site(doc, "http://example.com:8080/x"));
        assert!(!same_site(doc, "https://example.org/a.css"));
        assert!(!same_site(doc, "https://evilexample.com/a.css"));
        assert!(!same_site(Some("https://a.co.uk/"), "https://b.co.uk/"));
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
