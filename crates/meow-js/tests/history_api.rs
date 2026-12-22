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
    run_at(URL, script)
}

/// The same, at `url`: a `file:` or `data:` document has no host, and its own rules depend on that.
fn run_at(url: &str, script: &str) -> (String, Vec<String>, Option<Js>) {
    let mut doc: BaseDocument = HtmlDocument::from_html(
        &format!("<p id=o></p><script>var log = [];\n{script}\nout();</script>"),
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let recorded = Arc::new(Recorded::default());
    doc.set_navigation_provider(recorded.clone());
    let (js, errors) = start(&mut doc, Some(url));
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

/// The document-local history is capped like a browser's session history: past 50 entries the oldest
/// is dropped, the retained window still moves by URL and state, and a step past either end does
/// nothing.
#[test]
fn push_state_keeps_at_most_fifty_entries() {
    let (text, navigations, _js) = run(&format!(
        "{OUT}\
        for (var i = 1; i <= 60; i++) history.pushState({{ n: i }}, '', '/x' + i);\
        log.push(history.length, location.pathname, history.state.n);\
        history.go(-49);\
        log.push(location.pathname, history.state.n);\
        history.go(-1);\
        log.push(location.pathname, history.state.n);\
        history.go(49);\
        log.push(location.pathname, history.state.n);\
        history.go(1);\
        log.push(location.pathname, history.state.n);"
    ));
    assert_eq!(
        text, "50,/x60,60,/x11,11,/x11,11,/x60,60,/x60,60",
        "60 pushes must leave 50 entries, with the oldest retained at /x11"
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
        log.push(history.length, location.href, document.URL);"
    ));
    assert_eq!(
        text,
        format!("SecurityError,18,SecurityError,1,{URL},{URL}")
    );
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

/// The 69af6e6 review's after-promotion 1: a `file:` or `data:` document's origin serialises as `"null"`
/// for every URL, so the origin check alone let it `pushState` a whole new path. The HTML spec refuses
/// anything but a change of query or fragment for a document whose scheme is not http(s).
#[test]
fn a_non_http_document_can_only_change_its_query_or_fragment() {
    let page = "file:///tmp/page.html";
    let (text, navigations, _js) = run_at(
        page,
        &format!(
            "{OUT}\
        log.push(location.href);\
        history.pushState(null, '', '?q=1#h');\
        log.push(location.href);\
        try {{ history.pushState(null, '', 'file:///tmp/other.html'); log.push('pushed'); }}\
        catch (e) {{ log.push(e.name); }}\
        try {{ history.replaceState(null, '', 'file:///tmp/other.html'); log.push('replaced'); }}\
        catch (e) {{ log.push(e.name); }}\
        log.push(history.length, location.href);"
        ),
    );
    assert_eq!(
        text,
        format!("{page},{page}?q=1#h,SecurityError,SecurityError,2,{page}?q=1#h"),
        "a file: page may change its query or fragment and nothing else"
    );
    assert!(navigations.is_empty(), "{navigations:?}");

    // A `data:` document is the same case: another `data:` URL is a different path to the same opaque
    // origin, which used to be allowed.
    let data = "data:text/html,<p>x</p>";
    let (text, navigations, _js) = run_at(
        data,
        &format!(
            "{OUT}\
        try {{ history.pushState(null, '', 'data:text/html,<p>y</p>'); log.push('pushed'); }}\
        catch (e) {{ log.push(e.name); }}\
        log.push(history.length);"
        ),
    );
    assert_eq!(text, "SecurityError,1");
    assert!(navigations.is_empty(), "{navigations:?}");
}

/// `document.URL` and `document.documentURI` follow the current history entry as `location.href`
/// does, while `document.baseURI` and a relative link keep resolving against the loaded address.
#[test]
fn a_pushed_entry_moves_document_url_and_document_uri() {
    let (text, navigations, _js) = run(&format!(
        "{OUT}\
        var a = document.createElement('a');\
        a.href = 'x';\
        log.push(document.URL, document.documentURI, document.baseURI, a.href);\
        history.pushState({{}}, '', '/a/b');\
        log.push(document.URL, document.documentURI, document.URL === location.href);\
        var b = document.createElement('a');\
        b.href = 'x';\
        log.push(document.baseURI, b.href);\
        window.onpopstate = function () {{\
          log.push('pop:' + document.URL + ':' + document.documentURI);\
          out();\
        }};\
        history.back();"
    ));
    assert_eq!(
        text,
        format!(
            "{URL},{URL},{URL},http://127.0.0.1:9/dir/x\
             ,http://127.0.0.1:9/a/b,http://127.0.0.1:9/a/b,true\
             ,{URL},http://127.0.0.1:9/dir/x\
             ,pop:{URL}:{URL}"
        )
    );
    assert!(navigations.is_empty(), "{navigations:?}");
}

/// N4 structure review: after `pushState`, the `location` components and `postMessage`'s own-origin
/// check read the pushed entry through the same cache (`partsNow`), and a message to `/` is still
/// delivered.
#[test]
fn a_pushed_entry_moves_location_and_post_message_still_arrives() {
    use std::time::{Duration, Instant};

    let mut doc: BaseDocument = HtmlDocument::from_html(
        "<p id=o></p><script>history.pushState(null, '', '/a/b?q=1');\
         document.getElementById('o').textContent = \
         location.pathname + '|' + location.search + '|' + location.href;\
         window.onmessage = function (e) {\
         document.getElementById('o').textContent += '|' + e.data + '|' + e.origin; };\
         window.postMessage('x', '/');</script>",
        DocumentConfig {
            base_url: Some(URL.to_owned()),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(URL));
    assert!(errors.is_empty(), "{errors:?}");
    let node = doc.get_element_by_id("o").expect("#o");
    let before = doc.get_node(node).unwrap().text_content();
    assert_eq!(
        before, "/a/b|?q=1|http://127.0.0.1:9/a/b?q=1",
        "a pushed entry moves every component"
    );
    let js = js.expect("engine");
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    let after = doc.get_node(node).unwrap().text_content();
    assert_eq!(
        after, "/a/b|?q=1|http://127.0.0.1:9/a/b?q=1|x|http://127.0.0.1:9",
        "a message to `/` after the push must still arrive"
    );
}
