//! `data:` modules: a module whose body is in the import itself — the shape an old reddit page's
//! classic script imports. Nothing is fetched and no server is needed.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

/// Run a page at `url`, under `policy` when one is given, and return what its scripts wrote into
/// `#o` and the errors the run logged. `L` adds a line to `#o`; an error's own message may hold a
/// comma, so a line, not a comma, is the unit the tests read.
fn run(html: &str, url: &str, policy: Option<&str>) -> (String, Vec<String>) {
    let html = format!(
        "<p id=o></p><script>function L(s) {{ var o = document.getElementById('o'); o.textContent += (o.textContent ? '\\n' : '') + s; }}</script>{html}"
    );
    let mut doc: BaseDocument = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let policy = policy.map(meow_net::ScriptPolicy::parse);
    let (_js, errors) = meow_js::start_with_policy(&mut doc, Some(url), policy.as_ref());
    let n = doc.get_element_by_id("o").unwrap();
    (doc.get_node(n).unwrap().text_content(), errors)
}

fn sorted(got: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = got.split('\n').filter(|part| !part.is_empty()).collect();
    parts.sort_unstable();
    parts
}

/// The old-reddit shape: a classic script's `import()` of a percent-encoded JavaScript body.
#[test]
fn a_dynamic_import_of_a_data_module_runs_and_its_export_reads() {
    let (got, errors) = run(
        r#"<script>import('data:text/javascript,%65xport%20const%20v%20%3D%20%22percent%22%3B')
             .then(m => L(m.v), e => L('refused: ' + e.message));</script>"#,
        "http://a.test/page.html",
        None,
    );
    assert_eq!(got, "percent", "{errors:?}");
}

/// A static import of a `data:` module: the prefetch scan can spell the specifier, and the loader
/// finds it ahead.
#[test]
fn a_static_import_of_a_data_module_loads_it() {
    let (got, errors) = run(
        r#"<script type="module">import { v } from 'data:text/javascript,export const v = "static"'; L(v);</script>"#,
        "http://a.test/page.html",
        None,
    );
    assert_eq!(got, "static", "{errors:?}");
}

/// The page's `script-src` judges a `data:` module as it judges a classic `<script src="data:…">`:
/// `'self'` leaves it out, a listed `data:` source admits it. The importer is inline, so the policy
/// admits it with `'unsafe-inline'` while still naming no `data:` source.
#[test]
fn a_data_module_is_refused_under_a_script_src_that_does_not_name_data() {
    let importer = r#"<script>import('data:text/javascript,export const v = "x"')
        .then(m => L(m.v), e => L('refused'));</script>"#;
    assert_eq!(
        run(
            importer,
            "http://a.test/page.html",
            Some("script-src 'self' 'unsafe-inline'")
        )
        .0,
        "refused"
    );
    assert_eq!(
        run(
            importer,
            "http://a.test/page.html",
            Some("script-src data: 'unsafe-inline'")
        )
        .0,
        "x"
    );
}

/// Only a JavaScript type runs: a plain text body, a type this build does not run scripts from, and
/// an HTML body are refused before the body is decoded, and the page goes on.
#[test]
fn a_data_module_that_is_not_javascript_is_refused() {
    let (got, errors) = run(
        r#"<script>import('data:text/plain,export const v = "x"')
             .then(m => L('ran'), e => L('refused: ' + e.message));
           import('data:application/x-javascript,export const v = "x"')
             .then(m => L('ran'), e => L('refused: ' + e.message));
           import('data:text/html,<p>x</p>')
             .then(m => L('ran'), e => L('refused: ' + e.message));</script>
           <script>L('page goes on');</script>"#,
        "http://a.test/page.html",
        None,
    );
    let parts = sorted(&got);
    assert_eq!(parts.len(), 4, "{got} {errors:?}");
    assert_eq!(parts[0], "page goes on", "{got}");
    for part in &parts[1..] {
        assert!(part.starts_with("refused: "), "{got}");
        assert!(part.contains("not JavaScript"), "{part}");
    }
}

/// The body cap a fetched module is read under applies to a `data:` module too: over it, the import
/// fails and the page goes on.
#[test]
fn an_over_cap_data_module_is_refused_and_the_page_goes_on() {
    let (got, errors) = meow_js::with_data_module_cap(8, || {
        run(
            r#"<script>import('data:text/javascript,export const v = "over"')
                 .then(m => L('ran'), e => L('refused: ' + e.message));</script>
               <script>L('page goes on');</script>"#,
            "http://a.test/page.html",
            None,
        )
    });
    let parts = sorted(&got);
    assert_eq!(parts.len(), 2, "{got} {errors:?}");
    assert_eq!(parts[0], "page goes on", "{got}");
    assert!(parts[1].starts_with("refused: "), "{got}");
    assert!(parts[1].contains("byte limit"), "{got}");
}

/// A base64 body loads, and a URL that names no type at all is still a module.
#[test]
fn a_base64_body_and_an_untyped_url_load() {
    let (got, errors) = run(
        r#"<script>import('data:text/javascript;base64,ZXhwb3J0IGNvbnN0IHYgPSAnYjY0Jw==')
             .then(m => L(m.v), e => L('refused: ' + e.message));</script>
           <script>import("data:,export const v = 'bare'")
             .then(m => L(m.v), e => L('refused: ' + e.message));</script>"#,
        "http://a.test/page.html",
        None,
    );
    assert_eq!(sorted(&got), ["b64", "bare"], "{errors:?}");
}

/// A charset parameter before `;base64` is not the type and does not stop the encoding flag: the
/// essence is still JavaScript, the shape a page's inline module URL carries.
#[test]
fn a_charset_parameter_before_base64_loads() {
    let (got, errors) = run(
        r#"<script>import('data:text/javascript;charset=utf-8;base64,ZXhwb3J0IGNvbnN0IHYgPSAnY2hhcnNldCc7')
             .then(m => L(m.v), e => L('refused: ' + e.message));</script>"#,
        "http://a.test/page.html",
        None,
    );
    assert_eq!(got, "charset", "{errors:?}");
}
