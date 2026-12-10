//! F013 (D90): the members mozilla.org's bundles asked for and did not find — `URL`, `URLSearchParams`
//! and `window.matchMedia`. The values a browser answers are checked against the WHATWG URL behaviour
//! (`new URL(...)` in node prints the same strings).

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn config() -> DocumentConfig {
    DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    }
}

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = HtmlDocument::from_html(html, config()).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

#[test]
fn a_url_and_its_search_params_answer_what_a_browser_answers() {
    let (doc, errs) = run(r#"<p id=p>x</p>
        <script>
          var ok = [];
          var u = new URL('https://example.com/a/b?x=1&y=2#h');
          ok.push(u.protocol, u.hostname, u.pathname, u.search, u.hash, u.origin);
          ok.push(new URL('/c', 'https://example.com/a/b?x=1').href);
          ok.push(new URL('?q=2', 'https://example.com/a/b').href);
          var q = new URLSearchParams(u.search);
          ok.push(q.get('x'), q.get('y'), q.has('x'), q.toString());
          q.append('z', '3'); q.set('x', '9'); q.delete('y');
          ok.push(q.toString());
          ok.push(new URLSearchParams('a=1&b=2&a=3').getAll('a').join(','));
          // A query written through `searchParams` is the URL's query, as in a browser.
          var s = new URL('https://example.com/a');
          s.searchParams.set('k', 'v v');
          ok.push(s.href, s.search);
          // ... and a component setter reparses.
          var p = new URL('https://example.com/a/b');
          p.pathname = '/z';
          p.hash = 'frag';
          ok.push(p.href);
          // `location.search` is what a page feeds to URLSearchParams; `get` answering null is
          // joined as an empty field (join renders null as "").
          ok.push(typeof location.search, new URLSearchParams(location.search).get('x'));
          document.title = ok.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "https:|example.com|/a/b|?x=1&y=2|#h|https://example.com|\
         https://example.com/c|https://example.com/a/b?q=2|1|2|true|x=1&y=2|x=9&z=3|1,3|\
         https://example.com/a?k=v+v|?k=v+v|https://example.com/z#frag|string|"
    );
}

#[test]
fn match_media_answers_the_two_queries_mozilla_org_asks() {
    // Whatever the desktop says, `light` is its complement, and motion is allowed (no preference).
    // The suite does not depend on the desktop's answer: another test sets it both ways.
    let (doc, errs) = run(r#"<p id=p>x</p>
        <script>
          var mq = matchMedia('(prefers-reduced-motion: reduce)');
          var allowsMotion = !mq.matches;
          var dark = matchMedia('(prefers-color-scheme: dark)');
          var light = matchMedia('(prefers-color-scheme: light)');
          var ok = [
            typeof matchMedia, mq.media, typeof mq.addEventListener, typeof mq.addListener,
            allowsMotion, dark.media, dark.matches !== light.matches,
            matchMedia('all').matches, matchMedia('print').matches,
            matchMedia('(prefers-reduced-motion: no-preference)').matches,
            matchMedia('(min-width: 100px)').matches,
          ];
          document.title = ok.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "function|(prefers-reduced-motion: reduce)|function|function|true|(prefers-color-scheme: dark)|\
         true|true|false|true|false"
    );
}

#[test]
fn prefers_color_scheme_follows_what_the_shell_told_the_prelude() {
    // D90: the shell calls `set_prefers_dark` with the scheme it renders with (D67). This is the
    // prelude's half of that contract; the window's own call site is not covered here.
    meow_js::set_prefers_dark(true);
    let (doc, errs) = run(r#"<script>
          document.title = [matchMedia('(prefers-color-scheme: dark)').matches,
                             matchMedia('(prefers-color-scheme: light)').matches].join('|');
        </script>"#);
    meow_js::set_prefers_dark(false);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(doc.find_title_node().unwrap().text_content(), "true|false");
}
