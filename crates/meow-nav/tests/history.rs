use meow_nav::{EntryError, History, LoadError, parse_entry};
use meow_net::NetError;
use std::path::Path;
use url::Url;

fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn empty_history_has_nothing() {
    let mut h = History::new();
    assert!(h.current().is_none() && h.back().is_none() && h.forward().is_none());
    assert!(h.reload().is_none());
}

#[test]
fn back_forward_reload_and_ends() {
    let mut h = History::new();
    h.push(u("https://a.test/"));
    assert!(h.back().is_none());
    assert!(h.forward().is_none());
    h.push(u("https://b.test/"));
    h.push(u("https://c.test/"));
    assert_eq!(h.back().unwrap().as_str(), "https://b.test/");
    assert_eq!(h.back().unwrap().as_str(), "https://a.test/");
    assert!(h.back().is_none());
    assert_eq!(h.current().unwrap().as_str(), "https://a.test/");
    assert_eq!(h.forward().unwrap().as_str(), "https://b.test/");
    assert_eq!(h.reload().unwrap().as_str(), "https://b.test/");
    assert_eq!(h.forward().unwrap().as_str(), "https://c.test/");
    assert!(h.forward().is_none());
    assert_eq!(h.current().unwrap().as_str(), "https://c.test/");
}

#[test]
fn push_after_back_truncates_forward() {
    let mut h = History::new();
    for s in ["https://a.test/", "https://b.test/", "https://c.test/"] {
        h.push(u(s));
    }
    h.back();
    h.back();
    h.push(u("https://d.test/"));
    assert!(h.forward().is_none());
    assert_eq!(h.back().unwrap().as_str(), "https://a.test/");
    assert_eq!(h.forward().unwrap().as_str(), "https://d.test/");
}

fn entry(s: &str) -> Result<String, EntryError> {
    parse_entry(s, Path::new("/tmp")).map(|u| u.to_string())
}

#[test]
fn entry_hosts_and_schemes() {
    assert_eq!(entry("  example.com ").unwrap(), "https://example.com/");
    assert_eq!(
        entry("example.com/a/b?q=1").unwrap(),
        "https://example.com/a/b?q=1"
    );
    assert_eq!(entry("http://example.com").unwrap(), "http://example.com/");
    assert_eq!(
        entry("https://example.com/x").unwrap(),
        "https://example.com/x"
    );
    assert_eq!(entry("file:///etc/hosts").unwrap(), "file:///etc/hosts");
    assert_eq!(entry("localhost:8080").unwrap(), "http://localhost:8080/");
    assert_eq!(
        entry("127.0.0.1:3000/x").unwrap(),
        "http://127.0.0.1:3000/x"
    );
}

#[test]
fn entry_errors() {
    assert_eq!(entry(""), Err(EntryError::Empty));
    assert_eq!(entry("   "), Err(EntryError::Empty));
    assert!(matches!(entry("http://"), Err(EntryError::BadUrl(_))));
    assert!(matches!(entry("https://"), Err(EntryError::BadUrl(_))));
    assert!(matches!(entry("a b c"), Err(EntryError::BadUrl(_))));
}

#[test]
fn entry_local_paths() {
    let dir = std::env::temp_dir().join(format!("meow-nav-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("page.html");
    std::fs::write(&f, "x").unwrap();
    let rel = parse_entry("page.html", &dir).unwrap();
    assert_eq!(rel, Url::from_file_path(&f).unwrap());
    let abs = parse_entry(f.to_str().unwrap(), Path::new("/")).unwrap();
    assert_eq!(abs.scheme(), "file");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn net_error_mapping() {
    let l = LoadError::from;
    assert_eq!(
        l(NetError::Status {
            url: "u".into(),
            status: 404
        }),
        LoadError::Status {
            url: "u".into(),
            code: 404
        }
    );
    assert_eq!(
        l(NetError::BodyTooLarge {
            url: "u".into(),
            limit: 5
        }),
        LoadError::TooLarge {
            url: "u".into(),
            limit: 5
        }
    );
    let io = std::io::Error::from(std::io::ErrorKind::NotFound);
    assert!(matches!(
        l(NetError::Io {
            path: "/nope".into(),
            source: io
        }),
        LoadError::FileUnreadable { .. }
    ));
    let t = |source| {
        l(NetError::Transport {
            url: "http://x/".into(),
            source,
        })
    };
    assert_eq!(
        t(ureq::Error::HostNotFound),
        LoadError::Dns {
            url: "http://x/".into()
        }
    );
    assert!(matches!(
        t(ureq::Error::Timeout(ureq::Timeout::Global)),
        LoadError::Timeout { .. }
    ));
    assert!(matches!(
        t(ureq::Error::ConnectionFailed),
        LoadError::Connect { .. }
    ));
    for e in [
        t(ureq::Error::HostNotFound),
        LoadError::Status {
            url: "http://x/".into(),
            code: 500,
        },
    ] {
        assert!(e.to_string().contains("http://x/"));
    }
}

#[test]
fn pushing_the_current_url_replaces_instead_of_duplicating() {
    let mut h = History::new();
    h.push(u("http://a/"));
    h.push(u("http://a/"));
    assert!(h.back().is_none());
    h.push(u("http://b/"));
    h.push(u("http://b/"));
    assert_eq!(h.back(), Some(&u("http://a/")));
    assert!(h.back().is_none());
}
