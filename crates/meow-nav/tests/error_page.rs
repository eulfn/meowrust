//! The error page (D44): one renderer, every `LoadError` kind, nothing page-controlled unescaped.

use meow_nav::{LoadError, error_page_html};

/// One row per `LoadError` variant: the error, text its page must contain, the "Try again" target
/// (or `None` when there is nothing to retry) and whether the typo hint is expected.
struct Row {
    error: LoadError,
    contains: &'static [&'static str],
    retry: Option<&'static str>,
    typo_hint: bool,
}

fn table() -> Vec<Row> {
    vec![
        Row {
            error: LoadError::Dns {
                url: "https://exmaple.com/".into(),
            },
            contains: &[
                "server for this address could not be found",
                "https://exmaple.com/",
            ],
            retry: Some("https://exmaple.com/"),
            typo_hint: true,
        },
        Row {
            error: LoadError::Connect {
                url: "http://localhost:9/".into(),
                detail: "connection refused".into(),
            },
            contains: &[
                "did not accept the connection",
                "Details: connection refused",
            ],
            retry: Some("http://localhost:9/"),
            typo_hint: false,
        },
        Row {
            error: LoadError::Timeout {
                url: "https://slow.example/".into(),
            },
            contains: &["took too long to answer", "https://slow.example/"],
            retry: Some("https://slow.example/"),
            typo_hint: false,
        },
        Row {
            error: LoadError::Status {
                url: "https://example.com/missing".into(),
                code: 404,
            },
            contains: &["HTTP status 404 (not found)."],
            retry: Some("https://example.com/missing"),
            typo_hint: false,
        },
        Row {
            error: LoadError::Status {
                url: "https://example.com/odd".into(),
                code: 418,
            },
            contains: &["HTTP status 418."],
            retry: Some("https://example.com/odd"),
            typo_hint: false,
        },
        Row {
            error: LoadError::TooLarge {
                url: "https://example.com/huge".into(),
                limit: 33_554_432,
            },
            contains: &["larger than the 33554432 byte limit"],
            retry: Some("https://example.com/huge"),
            typo_hint: false,
        },
        Row {
            error: LoadError::Download {
                path: "/tmp/downloads/report.pdf".into(),
                detail: "Permission denied (os error 13)".into(),
            },
            contains: &[
                "The download could not be saved.",
                "/tmp/downloads/report.pdf",
                "os error 13",
            ],
            retry: None,
            typo_hint: false,
        },
        Row {
            error: LoadError::FileUnreadable {
                path: "/tmp/no such file.html".into(),
                detail: "No such file or directory (os error 2)".into(),
            },
            contains: &[
                "The file could not be read.",
                "/tmp/no such file.html",
                "os error 2",
            ],
            retry: Some("file:///tmp/no%20such%20file.html"),
            typo_hint: false,
        },
        Row {
            error: LoadError::BadUrl {
                input: "http://".into(),
            },
            contains: &["not an address meowrust can open", "http://"],
            retry: None,
            typo_hint: true,
        },
        Row {
            error: LoadError::Refused {
                url: "javascript:alert(1)".into(),
                reason: "unsupported link scheme javascript".into(),
            },
            contains: &[
                "did not open this link",
                "unsupported link scheme javascript",
            ],
            retry: None,
            typo_hint: false,
        },
    ]
}

fn links(html: &str) -> Vec<&str> {
    html.split("<a href=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect()
}

#[test]
fn every_load_error_renders_the_same_page() {
    for row in table() {
        let html = error_page_html(&row.error);
        let what = format!("{:?}", row.error);
        // The shared skeleton: title, heading, hint line.
        assert!(html.starts_with("<!doctype html>"), "{what}");
        assert!(html.contains("<title>Cannot load page</title>"), "{what}");
        assert!(html.contains("<h1>Cannot load this page</h1>"), "{what}");
        assert!(html.contains("Alt+Left back"), "{what}");
        for text in row.contains {
            assert!(html.contains(text), "{what}: missing {text:?} in {html}");
        }
        // "Try again" is a link to the same address, or absent.
        match row.retry {
            Some(target) => {
                assert_eq!(links(&html), [target], "{what}");
                assert!(html.contains(">Try again</a>"), "{what}");
            }
            None => assert!(
                links(&html).is_empty() && !html.contains("Try again"),
                "{what}"
            ),
        }
        assert_eq!(
            html.contains("Check the address for typos.") || html.contains("Check it for typos"),
            row.typo_hint,
            "{what}"
        );
    }
}

#[test]
fn only_dns_says_check_the_address_for_typos() {
    for row in table() {
        let html = error_page_html(&row.error);
        let dns = matches!(row.error, LoadError::Dns { .. });
        assert_eq!(
            html.contains("Check the address for typos."),
            dns,
            "{:?}",
            row.error
        );
    }
}

#[test]
fn page_controlled_text_is_escaped_in_every_position() {
    let nasty = "http://x/\"><script>alert(1)</script>?q='a'&b=<i>";
    let errors = [
        LoadError::Dns { url: nasty.into() },
        LoadError::Connect {
            url: nasty.into(),
            detail: "<b>bold</b> & \"quoted\"".into(),
        },
        LoadError::Timeout { url: nasty.into() },
        LoadError::Status {
            url: nasty.into(),
            code: 500,
        },
        LoadError::TooLarge {
            url: nasty.into(),
            limit: 1,
        },
        LoadError::FileUnreadable {
            path: "/tmp/<script>x</script>\".html".into(),
            detail: "<b>detail</b>".into(),
        },
        LoadError::BadUrl {
            input: nasty.into(),
        },
        LoadError::Refused {
            url: nasty.into(),
            reason: "<script>why</script>".into(),
        },
    ];
    for error in &errors {
        let html = error_page_html(error);
        for raw in ["<script>", "</script>", "<i>", "<b>"] {
            assert!(!html.contains(raw), "{error:?} leaked {raw:?}: {html}");
        }
        // Any link's href is one quoted value with no raw quote inside it.
        for href in links(&html) {
            assert!(
                !href.contains('<') && !href.contains('\''),
                "{error:?}: {href}"
            );
        }
        assert!(html.contains("&lt;") || html.contains("&amp;"), "{error:?}");
    }
    // A quote in the URL stays inside the attribute: the escaped form is what the link carries.
    let html = error_page_html(&LoadError::Dns { url: nasty.into() });
    assert_eq!(
        links(&html),
        ["http://x/&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;?q=&#39;a&#39;&amp;b=&lt;i&gt;"]
    );
}

#[test]
fn try_again_is_only_offered_for_addresses_the_browser_opens() {
    for url in [
        "javascript:alert(1)",
        "data:text/html,x",
        "mailto:a@b.com",
        "ftp://x/",
    ] {
        let html = error_page_html(&LoadError::Connect {
            url: url.into(),
            detail: "x".into(),
        });
        assert!(links(&html).is_empty(), "{url}");
    }
    for url in ["HTTP://X/", "https://x/", "file:///etc/hosts"] {
        let html = error_page_html(&LoadError::Timeout { url: url.into() });
        assert_eq!(links(&html).len(), 1, "{url}");
    }
}

#[test]
fn a_relative_file_path_has_nothing_to_retry() {
    let html = error_page_html(&LoadError::FileUnreadable {
        path: "relative.html".into(),
        detail: "x".into(),
    });
    assert!(links(&html).is_empty());
}

/// f0dc329 review item 2: the over-long-URL refusal is built with the whole URL in `<code>`. That page
/// would itself be refused by the text cap, so the user would see the wrong reason. Clip the text, keep
/// the reason and the beginning of the address.
#[test]
fn an_over_long_url_error_page_stays_under_the_text_cap() {
    let huge = "a".repeat(3 << 20);
    let html = error_page_html(&LoadError::Refused {
        url: huge.clone(),
        reason: "the URL is over 2097152 bytes".into(),
    });
    assert!(
        html.len() < 8 << 10,
        "the refusal page itself stays small: {} bytes",
        html.len()
    );
    assert!(
        html.contains("did not open this link"),
        "the reason survives"
    );
    assert!(html.contains("over 2097152 bytes"), "the detail survives");
    assert!(!html.contains(&huge), "the whole address is not repeated");

    let html = error_page_html(&LoadError::Connect {
        url: "http://x/".into(),
        detail: huge.clone(),
    });
    assert!(
        html.len() < 8 << 10,
        "a long detail stays small too: {} bytes",
        html.len()
    );
    assert!(!html.contains(&huge), "the whole detail is not repeated");
}
