//! A module `<script>` whose `src` is a `data:` URL runs, as the same URL does as an import; a
//! classic one stays refused, and the page's `script-src` still judges it.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

/// Run a page at `url` under `policy` and return what its scripts wrote into `#o`, and the errors.
fn run(html: &str, policy: Option<&str>) -> (String, Vec<String>) {
    let url = "http://a.test/page.html";
    let html = format!(
        "<p id=o></p><script>function L(s) {{ var o = document.getElementById('o'); o.textContent += (o.textContent ? '|' : '') + s; }}</script>{html}"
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

/// The shape a bundler writes: the module's body in its own `src`.
#[test]
fn a_module_script_with_a_data_src_runs() {
    let (got, errors) = run(
        r#"<script type="module" src="data:text/javascript,L('module')"></script>"#,
        None,
    );
    assert_eq!(got, "module", "{errors:?}");
}

/// Its own imports resolve as any module's do, and it still runs after the parser's scripts.
#[test]
fn a_data_module_script_imports_and_runs_deferred() {
    let (got, errors) = run(
        r#"<script type="module" src="data:text/javascript,import%20%7B%20v%20%7D%20from%20'data:text/javascript,export%20const%20v%20%3D%201';L('mod'%2Bv)"></script><script>L('classic')</script>"#,
        None,
    );
    assert_eq!(got, "classic|mod1", "{errors:?}");
}

/// A `script-src` without `data:` refuses it, and one that lists `data:` lets it run.
#[test]
fn the_page_policy_judges_a_data_module_script() {
    let (got, _) = run(
        r#"<script type="module" src="data:text/javascript,L('module')"></script>"#,
        Some("script-src 'self' 'unsafe-inline'"),
    );
    assert_eq!(got, "", "a policy without data: let it run");
    let (got, errors) = run(
        r#"<script type="module" src="data:text/javascript,L('module')"></script>"#,
        Some("script-src 'unsafe-inline' data:"),
    );
    assert_eq!(got, "module", "{errors:?}");
}

/// A classic `<script src="data:…">` is still not loaded.
#[test]
fn a_classic_script_with_a_data_src_stays_refused() {
    let (got, errors) = run(
        r#"<script src="data:text/javascript,L('classic')"></script>"#,
        None,
    );
    assert_eq!(got, "", "a classic data: script ran");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("data scripts are not loaded")),
        "{errors:?}"
    );
}

/// A body that is not JavaScript is refused the way a `data:` import is.
#[test]
fn a_data_module_script_that_is_not_javascript_is_refused() {
    let (got, errors) = run(
        r#"<script type="module" src="data:text/plain,L('module')"></script>"#,
        None,
    );
    assert_eq!(got, "", "a text/plain module ran");
    assert!(
        errors.iter().any(|e| e.contains("not JavaScript")),
        "{errors:?}"
    );
}
