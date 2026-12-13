use meow_nav::{Refresh, TITLE_MAX, Url, display_title, parse_refresh};
use std::time::Duration;

fn base() -> Url {
    Url::parse("https://example.org/a/b.html").unwrap()
}

#[test]
fn title_is_trimmed_and_collapsed() {
    assert_eq!(
        display_title("  Hello \n\t  world\u{7} !  ", "https://h.test/"),
        "Hello world !"
    );
}

#[test]
fn title_is_text_not_markup() {
    assert_eq!(
        display_title("<b>x</b> &amp;", "https://h.test/"),
        "<b>x</b> &amp;"
    );
}

#[test]
fn long_title_is_cut_with_ellipsis() {
    let t = display_title(&"a".repeat(500), "https://h.test/");
    assert_eq!(t.chars().count(), TITLE_MAX);
    assert!(t.ends_with('…'));
    let exact = "b".repeat(TITLE_MAX);
    assert_eq!(display_title(&exact, "https://h.test/"), exact);
    // multi-byte characters count as one each and are never split
    let wide = display_title(&"é".repeat(200), "https://h.test/");
    assert_eq!(wide.chars().count(), TITLE_MAX);
}

#[test]
fn empty_title_falls_back_to_host_then_url() {
    assert_eq!(
        display_title(" \n ", "https://www.example.org:8080/x?y"),
        "www.example.org"
    );
    assert_eq!(
        display_title("", "file:///tmp/a.html"),
        "file:///tmp/a.html"
    );
    assert_eq!(display_title("", "not a url"), "not a url");
    let long = format!("file:///{}", "z".repeat(300));
    assert_eq!(display_title("", &long).chars().count(), TITLE_MAX);
}

fn r(secs: u64, url: &str) -> Option<Refresh> {
    Some(Refresh {
        delay: Duration::from_secs(secs),
        url: Url::parse(url).unwrap(),
    })
}

#[test]
fn refresh_forms() {
    let b = base();
    assert_eq!(
        parse_refresh("5; url=/next", &b),
        r(5, "https://example.org/next")
    );
    assert_eq!(
        parse_refresh("0;URL=next.html", &b),
        r(0, "https://example.org/a/next.html")
    );
    assert_eq!(
        parse_refresh(" 3 , url = 'http://o.test/x' ", &b),
        r(3, "http://o.test/x")
    );
    assert_eq!(
        parse_refresh(" 3 , url='http://o.test/x' ", &b),
        r(3, "http://o.test/x")
    );
    assert_eq!(
        parse_refresh("2; url=\"https://o.test/\"", &b),
        r(2, "https://o.test/")
    );
}

#[test]
fn refresh_delay_is_capped() {
    let b = base();
    assert_eq!(
        parse_refresh("99999; url=/x", &b),
        r(3600, "https://example.org/x")
    );
    assert_eq!(
        parse_refresh("99999999999999999999999; url=/x", &b),
        r(3600, "https://example.org/x")
    );
    assert_eq!(
        parse_refresh("3600; url=/x", &b),
        r(3600, "https://example.org/x")
    );
}

#[test]
fn a_refresh_without_the_url_name_still_names_a_target() {
    let b = base();
    assert_eq!(
        parse_refresh("5; https://o.test/x", &b),
        r(5, "https://o.test/x")
    );
    assert_eq!(parse_refresh("5; /x", &b), r(5, "https://example.org/x"));
}

#[test]
fn spaces_around_the_url_equals_are_the_url_form() {
    let b = base();
    assert_eq!(
        parse_refresh("3; url = 'http://o.test/x'", &b),
        r(3, "http://o.test/x")
    );
}

#[test]
fn a_fractional_delay_is_kept() {
    let b = base();
    assert_eq!(
        parse_refresh("0.5; url=/x", &b),
        Some(Refresh {
            delay: Duration::from_millis(500),
            url: Url::parse("https://example.org/x").unwrap(),
        })
    );
}

#[test]
fn refresh_rejects_bad_content() {
    let b = base();
    for bad in [
        "",
        "5",
        "5;",
        "5; url=",
        "5; url=''",
        "-1; url=/x",
        "x; url=/x",
        "; url=/x",
        "5; url=http://",
    ] {
        assert_eq!(parse_refresh(bad, &b), None, "{bad:?}");
    }
}
