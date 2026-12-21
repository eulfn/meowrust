use meow_nav::{Refresh, TITLE_MAX, Url, display_title, parse_refresh, site_of};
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
fn empty_title_falls_back_to_the_site_then_url() {
    assert_eq!(
        display_title(" \n ", "https://www.example.org:8080/x?y"),
        "www.example.org"
    );
    assert_eq!(
        display_title("", "file:///tmp/a.html"),
        "a.html",
        "a local page has no host; its file name names it"
    );
    assert_eq!(display_title("", "not a url"), "not a url");
    let long = format!("file:///{}", "z".repeat(300));
    assert_eq!(display_title("", &long).chars().count(), TITLE_MAX);
}

/// The Unicode bidirectional controls are invisible and can reverse how the text after them is
/// shown; a title is one line of text in the window, so they are dropped rather than shown.
#[test]
fn invisible_controls_are_not_shown_in_a_title() {
    let mut controls = vec!['\u{00AD}', '\u{061C}', '\u{FEFF}', '\u{200B}'];
    controls.extend('\u{200E}'..='\u{200F}');
    controls.extend('\u{2060}'..='\u{2064}');
    controls.extend('\u{202A}'..='\u{202E}');
    controls.extend('\u{2066}'..='\u{2069}');
    for control in controls {
        let shown = display_title(&format!("a{control}b"), "https://h.test/");
        assert_eq!(shown, "ab", "U+{:04X} survived", control as u32);
    }
    assert_eq!(
        display_title("👩\u{200D}💻", "https://h.test/"),
        "👩\u{200D}💻"
    );
    assert_eq!(
        display_title("\u{202E} \u{2066}", "https://h.test/"),
        "h.test",
        "a title of nothing but controls falls back to the site"
    );
}

/// The zero-width non-joiner is a letter's own spelling, not a control: a Persian or Indic title
/// that loses it reads as a different word. Only U+200B out of that range is stripped.
#[test]
fn a_zero_width_non_joiner_is_part_of_the_title() {
    let title = "می\u{200C}خواهم";
    let shown = display_title(title, "https://h.test/");
    assert_eq!(
        shown.as_bytes(),
        title.as_bytes(),
        "U+200C survives byte for byte"
    );
    assert_eq!(display_title("a\u{200C}b", "https://h.test/"), "a\u{200C}b");
    // U+200D stays for joined emoji; U+200B, a bidi override and U+FEFF are not part of a title.
    assert_eq!(
        display_title("👩\u{200D}💻", "https://h.test/"),
        "👩\u{200D}💻"
    );
    assert_eq!(display_title("a\u{200B}b", "https://h.test/"), "ab");
    assert_eq!(display_title("a\u{202E}b", "https://h.test/"), "ab");
    assert_eq!(display_title("a\u{FEFF}b", "https://h.test/"), "ab");
}

/// The site is what the window title can end with: a web page's host, a local page's file name,
/// and nothing when the URL has neither.
#[test]
fn a_site_is_the_host_or_the_file_name() {
    assert_eq!(
        site_of("https://www.example.org:8080/x?y"),
        Some("www.example.org".to_owned())
    );
    assert_eq!(site_of("file:///tmp/a.html"), Some("a.html".to_owned()));
    assert_eq!(site_of("meow://start"), Some("start".to_owned()));
    assert_eq!(site_of("data:text/html,x"), None);
    assert_eq!(site_of("not a url"), None);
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
