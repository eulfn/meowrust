//! `history` (KNOWN_ISSUES M6): `pushState`/`replaceState` change what `location` reports with no
//! navigation, a cross-origin URL is a `SecurityError`, and `back` fires `popstate` with the earlier state.
//! A recording navigation provider proves that nothing reaches the shell.

use std::sync::{Arc, Mutex};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use meow_js::{Js, start};

#[derive(Default)]
struct Recorded(Mutex<Vec<String>>);

impl NavigationProvider for Recorded {
    fn navigate_to(&self, options: NavigationOptions) {
        self.0.lock().unwrap().push(options.url.to_string());
    }
}

const URL: &str = "http://127.0.0.1:9/dir/page.html";

/// The page's `#o` text once its scripts ran, and every navigation they asked the shell for.
fn run(script: &str) -> (String, Vec<String>, Option<Js>) {
    let mut doc: BaseDocument = HtmlDocument::from_html(
        &format!("<p id=o></p><script>var log = [];\n{script}\nout();</script>"),
        DocumentConfig {
            base_url: Some(URL.to_owned()),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let recorded = Arc::new(Recorded::default());
    doc.set_navigation_provider(recorded.clone());
    let (js, errors) = start(&mut doc, Some(URL));
    assert!(errors.is_empty(), "{errors:?}");
    let node = doc.get_element_by_id("o").expect("#o");
    let text = doc.get_node(node).unwrap().text_content();
    let navigations = recorded.0.lock().unwrap().clone();
    (text, navigations, js)
}

/// `out()` writes the log; a `popstate` handler calls it again, after the script.
const OUT: &str = "function out() { document.getElementById('o').textContent = log.join(','); }";

#[test]
fn push_state_changes_location_and_length_and_does_not_navigate() {
    let (text, navigations, _js) = run(&format!(
        "{OUT}\
        log.push(history.length, location.pathname);\
        history.pushState({{ n: 1 }}, '', '/a/b?q=1#h');\
        log.push(history.length, location.pathname, location.search);\
        log.push(location.hash, location.href);\
        log.push(history.state.n);\
        history.replaceState({{ n: 2 }}, '', 'c');\
        log.push(history.length, location.pathname, history.state.n);"
    ));
    assert_eq!(
        text,
        "1,/dir/page.html,2,/a/b,?q=1,#h,http://127.0.0.1:9/a/b?q=1#h,1,2,/a/c,2"
    );
    assert!(navigations.is_empty(), "{navigations:?}");
}

#[test]
fn a_cross_origin_url_is_a_security_error() {
    let (text, navigations, _js) = run(&format!(
        "{OUT}\
        try {{ history.pushState(null, '', 'http://evil.test/x'); log.push('pushed'); }}\
        catch (e) {{ log.push(e.name, e.code); }}\
        try {{ history.replaceState(null, '', 'https://127.0.0.1:9/x'); log.push('replaced'); }}\
        catch (e) {{ log.push(e.name); }}\
        log.push(history.length, location.href);"
    ));
    assert_eq!(text, format!("SecurityError,18,SecurityError,1,{URL}"));
    assert!(navigations.is_empty(), "{navigations:?}");
}

#[test]
fn back_fires_popstate_with_the_earlier_state_and_stays_in_the_document() {
    let (text, navigations, _js) = run(&format!(
        "{OUT}\
        window.onpopstate = function (e) {{\
          var where = location.pathname + ':' + history.length;\
          log.push('pop:' + JSON.stringify(e.state) + ':' + where);\
          out();\
        }};\
        history.back();\
        log.push('first-entry');\
        history.pushState({{ p: 1 }}, '', '/one');\
        history.pushState({{ p: 2 }}, '', '/two');\
        history.go(9);\
        history.back();"
    ));
    // Back from the first entry, and a `go` past the end, do nothing; the one real step fires once.
    assert_eq!(text, "first-entry,pop:{\"p\":1}:/one:3");
    assert!(navigations.is_empty(), "{navigations:?}");
}
