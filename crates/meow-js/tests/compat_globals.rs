//! F011 failure 4 (compat survey): the prelude must expose `self` (an alias of the global object) and a
//! browser-shaped `navigator`. Bundler feature-detection reads both on its first line, so a missing one
//! turns a whole page's script into one error (10 of the survey's 34). This test asserts the shape
//! before the fix, where `self` and `navigator` are both undefined.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let url = "https://a.example/";
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(url));
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn self_is_the_global_and_navigator_has_a_browsers_shape() {
    let (doc, errs) = run(r#"<p id=o></p><script>
          document.getElementById('o').textContent = [
            typeof self,
            self === window,
            typeof navigator,
            navigator.userAgent,
            navigator.appName,
            navigator.appVersion,
            navigator.platform,
            navigator.language,
            navigator.languages.join(','),
            navigator.onLine,
            navigator.cookieEnabled,
            String(navigator.doNotTrack),
          ].join('|');
        </script>"#);
    assert!(errs.is_empty(), "script errors: {errs:?}");
    let got = text(&doc, "o");
    let fields: Vec<&str> = got.split('|').collect();
    assert_eq!(fields.len(), 12, "{got:?}");

    assert_eq!(fields[0], "object", "self is an object: {got:?}");
    assert_eq!(fields[1], "true", "self is the global (window): {got:?}");
    assert_eq!(fields[2], "object", "navigator is an object: {got:?}");
    assert_eq!(
        fields[3],
        meow_net::USER_AGENT,
        "navigator.userAgent is the string meow-net sends"
    );
    assert_eq!(fields[4], "Netscape");
    assert_eq!(
        fields[5],
        meow_net::USER_AGENT.trim_start_matches("Mozilla/")
    );
    assert_eq!(fields[6], "Linux x86_64");
    assert_eq!(fields[7], "en");
    assert_eq!(fields[8], "en");
    assert_eq!(fields[9], "true");
    assert_eq!(fields[10], "true");
    assert_eq!(fields[11], "null", "doNotTrack is unset");
}

/// man7.org's and w3.org's statcounter handler calls `window.focus()` before it listens for `blur`;
/// on this single-window shell the call does nothing, but it must exist and return undefined, or the
/// load handler dies with "not a function" and the rest of the script with it.
#[test]
fn window_focus_and_blur_exist_and_do_nothing() {
    let (doc, errs) = run(r#"<i id=out></i>
        <script>
          var log = [];
          addEventListener('load', function () {
            window.focus();
            log.push('focused');
          });
          dispatchEvent(new Event('load'));
          log.push(typeof window.blur);
          log.push(String(window.focus()));
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "focused,function,undefined",
        "window.focus threw or returned something a handler cannot use"
    );
}
