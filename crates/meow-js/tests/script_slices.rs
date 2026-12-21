//! Heavy pages run their scripts in slices: `Js::begin_scripts` collects the document's scripts and
//! `Js::run_script_slice` runs them, in document order, until a slice of time is spent, so the window can
//! paint and take input between slices. The order, `document.readyState` and the `DOMContentLoaded` and
//! `load` timing are those of one `run_scripts` call: nothing else of the page's runs between two slices,
//! no timer and no landed fetch, and the two events fire after the last script.

use std::rc::Rc;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, WindowName, prepare};

const URL: &str = "http://example.com/slices";

/// Three parser scripts that each keep the engine busy for about 40 ms and log what they saw, a timer
/// the first one sets, and the two lifecycle events.
const PAGE: &str = r#"<!doctype html><title>t</title><body><p id=log></p>
    <script>
      function busy() { var end = Date.now() + 40; while (Date.now() < end) {} }
      function note(s) { var p = document.getElementById("log"); p.textContent += s + ";"; }
      setTimeout(function () { note("timer:" + document.readyState); }, 0);
      document.addEventListener("DOMContentLoaded", function () { note("dcl:" + document.readyState); });
      window.addEventListener("load", function () { note("load:" + document.readyState); });
      busy(); note("1:" + document.readyState);
    </script>
    <script>busy(); note("2:" + document.readyState);</script>
    <script>busy(); note("3:" + document.readyState);</script>
    </body>"#;

fn page() -> BaseDocument {
    document(PAGE)
}

fn document(html: &str) -> BaseDocument {
    HtmlDocument::from_html(
        html,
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
    .expect("the page has scripts")
}

fn log(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("log").expect("the log");
    doc.get_node(id).expect("node").text_content()
}

/// A slice shorter than one script runs one script per call; the timer the first script set does not
/// fire between slices even when the page is ticked there, and the events come after the last script,
/// exactly as a single `run_scripts` call orders them.
#[test]
fn a_short_slice_runs_one_script_at_a_time_and_keeps_the_page_order() {
    let mut doc = page();
    let mut js = prepare_js(&doc);
    assert!(!js.scripts_running());
    js.begin_scripts(&mut doc);
    assert!(js.scripts_running());

    let (done, errors) = js.run_script_slice(&mut doc, Duration::from_millis(1));
    assert!(errors.is_empty(), "{errors:?}");
    assert!(!done, "three 40 ms scripts finished inside a 1 ms slice");
    assert_eq!(log(&doc), "1:loading;");

    // The window ticks the page between slices: the timer must still wait for `load`.
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_secs(1))
    });
    assert_eq!(
        log(&doc),
        "1:loading;",
        "a timer ran between two parser scripts"
    );

    let (done, _) = js.run_script_slice(&mut doc, Duration::from_millis(1));
    assert!(!done);
    assert_eq!(log(&doc), "1:loading;2:loading;");

    let (done, _) = js.run_script_slice(&mut doc, Duration::from_millis(1));
    assert!(done, "the last script's slice did not finish the page");
    assert!(!js.scripts_running());
    assert_eq!(
        log(&doc),
        "1:loading;2:loading;3:loading;dcl:interactive;load:complete;"
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_secs(1))
    });
    assert_eq!(
        log(&doc),
        "1:loading;2:loading;3:loading;dcl:interactive;load:complete;timer:complete;"
    );
}

/// A slice long enough for every script runs them all and the events in one call; `run_scripts` is the
/// same thing with no limit, and a slice after the page finished does nothing.
#[test]
fn a_long_slice_runs_everything_and_run_scripts_is_unchanged() {
    let mut doc = page();
    let mut js = prepare_js(&doc);
    js.begin_scripts(&mut doc);
    let (done, errors) = js.run_script_slice(&mut doc, Duration::from_secs(30));
    assert!(errors.is_empty(), "{errors:?}");
    assert!(done);
    assert_eq!(
        log(&doc),
        "1:loading;2:loading;3:loading;dcl:interactive;load:complete;"
    );
    let (done, _) = js.run_script_slice(&mut doc, Duration::from_secs(30));
    assert!(done);
    assert_eq!(
        log(&doc),
        "1:loading;2:loading;3:loading;dcl:interactive;load:complete;"
    );

    let mut doc = page();
    let mut js = prepare_js(&doc);
    let errors = js.run_scripts(&mut doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        log(&doc),
        "1:loading;2:loading;3:loading;dcl:interactive;load:complete;"
    );
}

#[test]
fn parser_scripts_and_load_events_finish_past_the_page_budget() {
    let mut doc = document(&PAGE.replace("+ 40", "+ 120"));
    meow_js::with_page_budget(Duration::from_millis(300), || {
        let mut js = prepare_js(&doc);
        js.begin_scripts(&mut doc);
        for expected in [
            "1:loading;",
            "1:loading;2:loading;",
            "1:loading;2:loading;3:loading;dcl:interactive;load:complete;",
        ] {
            let (done, errors) = js.run_script_slice(&mut doc, Duration::from_millis(1));
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(log(&doc), expected);
            assert_eq!(done, expected.ends_with("load:complete;"));
        }
    });
}

/// A hidden tab's sliced load still draws on the load allowance: the shell slices a parked tab's
/// scripts on purpose so the tab is ready before the user switches to it, and the 30 s total is spread
/// over slices like a visible tab's, never spent on one turn.
#[test]
fn a_hidden_tabs_sliced_load_finishes_past_the_page_budget() {
    let mut doc = document(&PAGE.replace("+ 40", "+ 120"));
    meow_js::with_page_budget(Duration::from_millis(300), || {
        let mut js = prepare_js(&doc);
        js.set_visible(false);
        js.begin_scripts(&mut doc);
        let mut errors = Vec::new();
        let mut done = false;
        for _ in 0..50 {
            let (d, e) = js.run_script_slice(&mut doc, Duration::from_millis(1));
            errors.extend(e);
            if d {
                done = true;
                break;
            }
        }
        assert!(done, "the slices did not finish the load: {:?}", log(&doc));
        assert!(
            log(&doc).contains("3:"),
            "script 3 never ran: {:?}",
            log(&doc)
        );
        assert!(
            !errors.iter().any(|e| e.contains("script budget exceeded")),
            "{errors:?}"
        );
    });
}

#[test]
fn a_sliced_load_interrupts_one_runaway_script_and_continues() {
    let mut doc = document(&PAGE.replace(
        r#"busy(); note("1:" + document.readyState);"#,
        "while (true) {}",
    ));
    let mut js = prepare_js(&doc);
    js.begin_scripts(&mut doc);

    let (done, errors) = meow_js::with_script_budget(Duration::from_millis(100), || {
        js.run_script_slice(&mut doc, Duration::from_millis(1))
    });
    assert!(!done);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("script budget exceeded"), "{errors:?}");

    let (done, errors) = js.run_script_slice(&mut doc, Duration::from_secs(1));
    assert!(done);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        log(&doc),
        "2:loading;3:loading;dcl:interactive;load:complete;"
    );
}
