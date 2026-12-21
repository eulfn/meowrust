use meow_nav::{EntryError, History, LoadError, Reached, parse_entry};
use meow_net::NetError;
use std::path::Path;
use url::Url;

mod common;

use common::TmpDir;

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

#[test]
fn a_posted_entry_is_marked_and_an_entry_is_its_url_and_how_it_was_reached() {
    let mut h = History::new();
    assert_eq!(h.reached(), Reached::Get, "no entry is a plain GET");

    h.push(u("https://a.test/login"));
    assert_eq!(h.reached(), Reached::Get);
    // The same URL reached by a POST is a new entry, not a replacement of the GET one.
    h.push_post(u("https://a.test/login"));
    assert_eq!(h.reached(), Reached::Post);
    assert_eq!(h.back().unwrap().as_str(), "https://a.test/login");
    assert_eq!(h.reached(), Reached::Get, "the GET entry is still there");
    assert_eq!(h.forward().unwrap().as_str(), "https://a.test/login");
    assert_eq!(h.reached(), Reached::Post);
    assert_eq!(h.reload().unwrap().as_str(), "https://a.test/login");
    assert_eq!(h.reached(), Reached::Post);

    // Re-posting the same URL replaces the POST entry rather than growing the list.
    h.push_post(u("https://a.test/login"));
    assert!(h.forward().is_none());
    assert_eq!(h.back().unwrap().as_str(), "https://a.test/login");
    assert_eq!(h.reached(), Reached::Get);
    assert!(h.back().is_none());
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

/// A typed address with userinfo is not recorded with it. Nothing in this browser turns userinfo into
/// an `Authorization` header, so keeping it would only put a password into history, a session, a
/// bookmark, a crash report and the title bar. The same address without credentials is unchanged.
#[test]
fn a_recorded_url_never_keeps_userinfo() {
    let mut h = History::new();
    h.push(u("https://user:pass@host.test/p?q=1#f"));
    assert_eq!(
        h.current().unwrap().as_str(),
        "https://host.test/p?q=1#f",
        "the recorded URL must not carry the password"
    );

    h.push(u("https://host.test/p?q=1#f"));
    assert_eq!(h.current().unwrap().as_str(), "https://host.test/p?q=1#f");
    // Only the authority's userinfo goes; a credential-looking string in the path or query is data.
    h.push(u(
        "https://host.test/next?to=https://user:pass@elsewhere.test/p",
    ));
    assert_eq!(
        h.current().unwrap().as_str(),
        "https://host.test/next?to=https://user:pass@elsewhere.test/p"
    );
}

#[test]
fn entry_errors() {
    assert_eq!(entry(""), Err(EntryError::Empty));
    assert_eq!(entry("   "), Err(EntryError::Empty));
    assert!(matches!(entry("http://"), Err(EntryError::BadUrl(_))));
    assert!(matches!(entry("https://"), Err(EntryError::BadUrl(_))));
    // `a b c` used to be a BadUrl; text that is not a URL is a search now (see `entry_table`).
    assert!(matches!(
        entry("ftp://x.example/"),
        Err(EntryError::BadUrl(_))
    ));
}

/// The error page shows the refused entry, so a password in it must not be echoed back: a text that
/// parses as a URL is named without its userinfo, and one that does not is named by its scheme alone.
/// A text with no `@` has no userinfo to hide, so it keeps its exact form and the page still shows
/// the typo it asks the user to check.
#[test]
fn a_refused_entry_does_not_echo_its_password() {
    assert_eq!(
        entry("http://user:secret@127.0.0.1:99999/"),
        Err(EntryError::BadUrl("http:".to_owned()))
    );
    assert_eq!(
        entry("ftp://user:secret@h/"),
        Err(EntryError::BadUrl("ftp://h/".to_owned()))
    );
    for input in ["https://example.com:99999/", "http://exa mple.com/"] {
        assert_eq!(
            entry(input),
            Err(EntryError::BadUrl(input.to_owned())),
            "{input} has no userinfo, so the refusal names it exactly"
        );
    }
}

const DDG: &str = "https://html.duckduckgo.com/html/?q=";

/// Every rule of `parse_entry` as (input, expected URL), in one table.
#[test]
fn entry_table() {
    let table: &[(&str, &str)] = &[
        // hosts
        ("example.com", "https://example.com/"),
        ("  example.com/a/b?q=1 ", "https://example.com/a/b?q=1"),
        ("example.com:8080", "https://example.com:8080/"),
        ("münchen.de", "https://xn--mnchen-3ya.de/"),
        // explicit schemes
        ("http://example.com", "http://example.com/"),
        ("HTTPS://Example.com/x", "https://example.com/x"),
        ("file:///etc/hosts", "file:///etc/hosts"),
        // local servers are http
        ("localhost", "http://localhost/"),
        ("localhost:8000", "http://localhost:8000/"),
        ("127.0.0.1:8000/x", "http://127.0.0.1:8000/x"),
        ("[::1]:8000", "http://[::1]:8000/"),
        // about:blank
        ("about:blank", "about:blank"),
        ("  ABOUT:BLANK ", "about:blank"),
        // searches: whitespace, no dot, odd schemes, email-like
        ("rust lang", &format!("{DDG}rust+lang")),
        ("hello", &format!("{DDG}hello")),
        ("what is rust?", &format!("{DDG}what+is+rust%3F")),
        ("C++ tutorial", &format!("{DDG}C%2B%2B+tutorial")),
        ("café", &format!("{DDG}caf%C3%A9")),
        ("a b c", &format!("{DDG}a+b+c")),
        ("example.com/a b", &format!("{DDG}example.com%2Fa+b")),
        ("intranet", &format!("{DDG}intranet")),
        ("foo:80", &format!("{DDG}foo%3A80")),
        ("about:config", &format!("{DDG}about%3Aconfig")),
        ("mailto:a@b.com", &format!("{DDG}mailto%3Aa%40b.com")),
        (
            "javascript:alert(1)",
            &format!("{DDG}javascript%3Aalert%281%29"),
        ),
        ("user@example.com", &format!("{DDG}user%40example.com")),
        ("a&b=c d", &format!("{DDG}a%26b%3Dc+d")),
    ];
    for (input, want) in table {
        assert_eq!(entry(input).as_deref(), Ok(*want), "input {input:?}");
    }
}

#[test]
fn entry_rejections() {
    for input in [
        "http://",
        "https://",
        "ftp://x.example/",
        "gopher://x.example/",
    ] {
        assert!(
            matches!(entry(input), Err(EntryError::BadUrl(_))),
            "{input:?} -> {:?}",
            entry(input)
        );
    }
    assert_eq!(entry(""), Err(EntryError::Empty));
    assert_eq!(entry(" \t "), Err(EntryError::Empty));
}

#[test]
fn an_existing_path_beats_a_search() {
    let dir = TmpDir::new("meow-nav-search");
    for name in ["notes", "my notes.txt"] {
        std::fs::write(dir.join(name), "x").unwrap();
        let url = parse_entry(name, &dir).unwrap();
        assert_eq!(url, Url::from_file_path(dir.join(name)).unwrap(), "{name}");
    }
    // Without the file it is a search again.
    assert!(
        parse_entry("missing notes", &dir)
            .unwrap()
            .as_str()
            .starts_with(DDG)
    );
}

#[test]
fn a_cwd_file_named_like_a_host_does_not_shadow_the_host() {
    let dir = TmpDir::new("meow-nav-shadow");
    let f = dir.join("example.com");
    std::fs::write(&f, "<p>shadow</p>").unwrap();
    // A file whose name reads as a host does not win: an extracted archive or a download can be named
    // like a domain, so the entry is the host and the file needs an explicit path (D159).
    assert_eq!(
        parse_entry("example.com", &dir).unwrap(),
        u("https://example.com/")
    );
    assert_eq!(
        parse_entry("./example.com", &dir).unwrap(),
        Url::from_file_path(&f).unwrap()
    );
}

#[test]
fn entry_local_paths() {
    let dir = TmpDir::new("meow-nav");
    let f = dir.join("page.html");
    std::fs::write(&f, "x").unwrap();
    let rel = parse_entry("./page.html", &dir).unwrap();
    assert_eq!(rel, Url::from_file_path(&f).unwrap());
    let abs = parse_entry(f.to_str().unwrap(), Path::new("/")).unwrap();
    assert_eq!(abs.scheme(), "file");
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
fn the_back_forward_list_keeps_the_last_hundred_entries() {
    // F4: a page that sets `location.href` to a fresh URL each time it loads grew one tab's back/forward
    // list without bound. The list keeps the last hundred: the oldest is dropped, and Back still walks the
    // entries that are left, down to the oldest kept one.
    let mut h = History::new();
    for i in 0..150 {
        h.push(u(&format!("https://a.test/{i}")));
    }
    assert_eq!(h.current().unwrap().as_str(), "https://a.test/149");
    let mut steps = 0;
    while h.back().is_some() {
        steps += 1;
        assert!(steps < 200, "the list did not end");
    }
    assert_eq!(steps, 99, "a hundred entries is ninety-nine steps back");
    assert_eq!(
        h.current().unwrap().as_str(),
        "https://a.test/50",
        "the oldest kept entry is the hundredth from the end"
    );
    assert!(h.back().is_none(), "and there is nothing before it");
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

#[test]
fn peek_reads_without_moving_and_stops_at_the_ends() {
    let mut h = History::new();
    h.push(u("https://a.test/"));
    h.push(u("https://b.test/"));
    assert_eq!(
        h.peek(-1).map(|(url, _)| url.as_str()),
        Some("https://a.test/")
    );
    assert_eq!(
        h.peek(0).map(|(url, _)| url.as_str()),
        Some("https://b.test/")
    );
    assert_eq!(h.peek(1), None);
    // It did not move: Back still goes to a.test, and from there there is no earlier entry.
    assert_eq!(h.current().unwrap().as_str(), "https://b.test/");
    assert_eq!(h.back().unwrap().as_str(), "https://a.test/");
    assert_eq!(h.peek(-1), None);
    assert_eq!(h.peek(-2), None);
}

#[test]
fn an_entry_stores_and_returns_a_scroll_offset() {
    let mut h = History::new();
    assert_eq!(h.scroll(), 0.0, "no entry is the top");
    h.push(u("https://a.test/"));
    assert_eq!(h.scroll(), 0.0, "a new entry starts at the top");
    h.set_scroll(400.0);
    assert_eq!(h.scroll(), 400.0);
    assert_eq!(h.peek_scroll(0), 400.0);
    // A later entry starts at the top, and the first keeps its own offset.
    h.push(u("https://b.test/"));
    assert_eq!(h.scroll(), 0.0);
    assert_eq!(h.peek_scroll(-1), 400.0);
    // Moving does not change an offset: the entry keeps what it was left at.
    assert_eq!(h.back().unwrap().as_str(), "https://a.test/");
    assert_eq!(h.scroll(), 400.0);
    assert_eq!(h.peek_scroll(1), 0.0);
    // A negative offset (a viewport scrolled nowhere) is stored as the top.
    h.set_scroll(-5.0);
    assert_eq!(h.scroll(), 0.0);
    // Past either end there is no entry, so the offset is the top.
    assert_eq!(h.peek_scroll(-3), 0.0);
    assert_eq!(h.peek_scroll(3), 0.0);
}

#[test]
fn push_after_back_drops_forward_entries_together_with_their_offsets() {
    let mut h = History::new();
    h.push(u("https://a.test/"));
    h.push(u("https://b.test/"));
    h.push(u("https://c.test/"));
    h.set_scroll(400.0);
    assert_eq!(h.back().unwrap().as_str(), "https://b.test/");
    assert_eq!(
        h.peek_scroll(1),
        400.0,
        "the entry we left keeps its offset"
    );
    h.push(u("https://d.test/"));
    assert!(h.forward().is_none(), "the forward entry is gone");
    assert_eq!(h.peek_scroll(1), 0.0, "and so is its offset");
    assert_eq!(h.scroll(), 0.0, "the new entry starts at the top");
}

#[test]
fn an_entry_keeps_how_it_was_reached_across_moves_and_a_reload() {
    // RFC 6265bis 5.2: a reload counts as same-site only if the reloaded page was itself reached by a
    // same-site request, so the page a reload is judged by is the one its entry was reached with — a
    // move neither changes that entry nor how it got there.
    let mut h = History::new();
    assert_eq!(h.initiator(), None, "no entry was reached by any page");
    h.push(u("https://own.test/")); // typed: no initiator
    h.push_reached(
        u("https://b.test/"),
        Reached::Get,
        Some(u("https://a.test/").to_string()),
    );
    h.push(u("https://c.test/"));
    assert_eq!(h.initiator(), None);
    // Back to the entry first reached cross-site: a move keeps its value.
    assert_eq!(h.back().unwrap().as_str(), "https://b.test/");
    assert_eq!(h.initiator(), Some("https://a.test/"));
    assert_eq!(h.back().unwrap().as_str(), "https://own.test/");
    assert_eq!(h.initiator(), None);
    // Peeking reads an entry's value without moving, and no entry past either end.
    assert_eq!(h.peek_initiator(1), Some("https://a.test/"));
    assert_eq!(h.peek_initiator(-1), None);
    // Forward again: the entry carries its own value, not the one before it.
    assert_eq!(h.forward().unwrap().as_str(), "https://b.test/");
    assert_eq!(h.initiator(), Some("https://a.test/"));
    // A reload is the same entry, judged as the original load was.
    assert_eq!(h.reload().unwrap().as_str(), "https://b.test/");
    assert_eq!(h.initiator(), Some("https://a.test/"));
    // A push after Back truncates the forward entry together with its value.
    h.back();
    h.push_reached(u("https://d.test/"), Reached::Get, None);
    assert!(h.forward().is_none());
    assert_eq!(h.initiator(), None);
    assert_eq!(h.peek_initiator(1), None);
}

/// The initiator follows the entry's own URL rule: a stored value never keeps the authority's
/// userinfo. Only the same-site check reads it today, and a credential must not sit in a value that
/// could later be persisted or shown.
#[test]
fn a_stored_initiator_never_keeps_userinfo() {
    let mut h = History::new();
    h.push_reached(
        u("https://b.test/"),
        Reached::Get,
        Some("https://user:***@a.test/start?x=1".to_string()),
    );
    assert_eq!(h.initiator(), Some("https://a.test/start?x=1"));
    // `replace` stores it the same way.
    h.replace(
        u("https://b.test/next"),
        Some("https://u@c.test/".to_string()),
    );
    assert_eq!(h.initiator(), Some("https://c.test/"));
    // A value that is not a URL has no authority to strip: it is kept as it was.
    h.replace(u("https://b.test/again"), Some("typed".to_string()));
    assert_eq!(h.initiator(), Some("typed"));
}

#[test]
fn a_replaced_entry_takes_the_replacing_pages_initiator() {
    let mut h = History::new();
    h.push_reached(
        u("https://b.test/start"),
        Reached::Get,
        Some(u("https://a.test/").to_string()),
    );
    // `location.replace` puts the new page in the old entry's place, so the value goes with it: the
    // page it replaced is not a page any reload of the entry was reached from.
    h.replace(u("https://b.test/next"), None);
    assert_eq!(h.initiator(), None);
    assert_eq!(h.peek_initiator(-1), None, "no earlier entry");
    // With no entry yet, a replace is an ordinary push and keeps its value.
    let mut h = History::new();
    h.replace(
        u("https://b.test/first"),
        Some(u("https://a.test/").to_string()),
    );
    assert_eq!(h.initiator(), Some("https://a.test/"));
}
