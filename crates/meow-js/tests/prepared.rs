//! F019 step 1: the engine can be prepared without running the document's scripts, and
//! `start_with_policy_and_name` still prepares and runs them in one call.

use std::rc::Rc;
use std::time::Duration;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, WindowName, prepare, start_with_policy_and_name, with_idle_scale};

const URL: &str = "http://example.com/prepared";

const PAGE: &str = r#"<!doctype html><title>markup</title><body><p id=log></p>
    <script>
      document.title = "scripted";
      document.getElementById("log").textContent = "scripted";
    </script></body>"#;

fn page() -> BaseDocument {
    HtmlDocument::from_html(
        PAGE,
        DocumentConfig {
            base_url: Some(URL.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner()
}

fn prepare_js(doc: &BaseDocument) -> Js {
    prepare(
        doc,
        Some(URL),
        None,
        Rc::new(WindowName::default()),
        "",
        "UTF-8",
        "text/html",
        "",
    )
    .expect("the page has a script")
}

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().expect("title").text_content()
}

fn log(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("log").expect("the log");
    doc.get_node(id).expect("node").text_content()
}

#[test]
fn prepare_leaves_the_page_unscripted_until_run_scripts() {
    let mut doc = page();
    let mut js = prepare_js(&doc);
    assert_eq!(title(&doc), "markup", "prepare ran the page's script");
    assert_eq!(log(&doc), "", "prepare ran the page's script");

    let errors = js.run_scripts(&mut doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(title(&doc), "scripted");
    assert_eq!(log(&doc), "scripted");
}

#[test]
fn start_with_policy_and_name_still_runs_the_scripts() {
    let mut doc = page();
    let (js, errors) = start_with_policy_and_name(
        &mut doc,
        Some(URL),
        None,
        Rc::new(WindowName::default()),
        "",
        "UTF-8",
        "text/html",
        "",
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert!(js.is_some(), "the page has a script");
    assert_eq!(title(&doc), "scripted");
    assert_eq!(log(&doc), "scripted");
}

#[test]
fn a_run_after_prepare_cannot_spend_more_than_the_page_budget() {
    // The page budget starts when the engine is made (F019 section 3): spending it before the
    // scripts run must cut them, not hand `run_scripts` a fresh burst. Idle time between the spin
    // ending and `run_scripts` starting earns a little of the budget back (FR4), and under CPU load
    // that gap is long enough to run the page's tiny script: switch the refill off so the spent
    // budget is what decides the test.
    let mut doc = page();
    with_idle_scale(0.0, || {
        meow_js::with_page_budget(Duration::from_millis(300), || {
            let mut js = prepare_js(&doc);
            assert!(
                js.eval("spin", "while(true){}").is_err(),
                "the page budget was not spent"
            );

            let errors = js.run_scripts(&mut doc);
            assert!(
                !errors.is_empty(),
                "the script ran after the page budget was spent"
            );
            assert_eq!(title(&doc), "markup", "the script ran after the budget");
            assert_eq!(log(&doc), "", "the script ran after the budget");
        });
    });
}
