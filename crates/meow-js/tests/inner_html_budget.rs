//! An innerHTML call stops at the budget (J2): one `innerHTML` parse that is still running at the script
//! deadline is cut, the call throws, and the element keeps exactly the children it had — the half-built
//! fragment is dropped, not left in the tree. A call inside the budget replaces the children as before.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use blitz_traits::shell::ShellProvider;
use meow_js::Js;

const URL: &str = "http://inner.test/";

#[derive(Default)]
struct Titles(Mutex<Vec<String>>);

impl ShellProvider for Titles {
    fn set_window_title(&self, title: String) {
        self.0.lock().unwrap().push(title);
    }
}

/// Markup the node budget admits that still makes the parser work: three paragraphs leave fourteen
/// formatting elements each in the active list, and every later paragraph's text reopens them — 16 KiB
/// that builds about 78 000 nodes, some 400 ms in a debug build.
fn heavy() -> String {
    format!(
        "{}{}",
        "<p><a><b><big><code><em><font><i><nobr><s><small><strike><strong><tt><u>x</p>".repeat(3),
        "<p>x</p>".repeat(1950)
    )
}

fn page() -> (BaseDocument, Js) {
    page_of(&heavy(), None)
}

fn page_of(markup: &str, shell_provider: Option<Arc<dyn ShellProvider>>) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        "<body><div id=t><span id=keep>old</span></div><script>window.ready = 1;</script></body>",
        DocumentConfig {
            base_url: Some(URL.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            shell_provider,
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = meow_js::start(&mut doc, Some(URL));
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("engine");
    let src = format!("window.s = {:?};", markup);
    js.enter(&mut doc, |_| js.eval("markup", &src))
        .expect("the markup string");
    (doc, js)
}

/// Heavy markup that opens with a title, a style and a form control, so the first piece a cut parse
/// feeds has already recorded those nodes in the mutator.
fn recorded_heavy() -> String {
    format!(
        "<title>t</title><style>p{{}}</style><input><select></select>{}{}",
        "<p><a><b><big><code><em><font><i><nobr><s><small><strike><strong><tt><u>x</p>".repeat(3),
        "<p>x</p>".repeat(1900)
    )
}

/// The call that sets the markup, timed.
fn set(doc: &mut BaseDocument, js: &Js) -> (Result<(), String>, Duration) {
    let started = Instant::now();
    let result = js.enter(doc, |_| {
        js.eval("set", "document.getElementById('t').innerHTML = window.s;")
    });
    (result, started.elapsed())
}

#[test]
fn a_call_past_the_budget_stops_and_leaves_the_element_untouched() {
    // What the whole parse costs here, with a budget it fits in.
    let (mut whole_doc, whole_js) = page();
    let (whole, took) = set(&mut whole_doc, &whole_js);
    assert!(whole.is_ok(), "{whole:?}");
    assert!(
        whole_doc.get_element_by_id("keep").is_none(),
        "a call inside the budget kept the old children"
    );

    let (mut doc, js) = page();
    let before = doc.tree().len();
    let budget = took / 10;
    let (cut, cut_took) =
        meow_js::with_script_budget(budget.max(Duration::from_millis(5)), || set(&mut doc, &js));
    assert!(cut.is_err(), "a call ten times over its budget finished");
    assert!(
        cut_took < took / 2,
        "the cut call took {cut_took:?}, the whole parse {took:?}"
    );
    let keep = doc
        .get_element_by_id("keep")
        .expect("the element lost its old child");
    assert_eq!(doc.get_node(keep).unwrap().text_content(), "old");
    assert_eq!(doc.tree().len(), before, "the cut parse left nodes behind");

    // The page goes on with a fresh budget, and a small write still lands.
    js.enter(&mut doc, |_| {
        js.eval(
            "after",
            "document.getElementById('t').innerHTML = '<i id=new>new</i>';",
        )
    })
    .expect("a small write after the cut");
    assert!(doc.get_element_by_id("new").is_some());
    assert!(doc.get_element_by_id("keep").is_none());
}

#[test]
fn a_cut_parse_with_recorded_nodes_leaves_nothing_stale() {
    let markup = recorded_heavy();
    let whole_titles = Arc::new(Titles::default());
    let (mut whole_doc, whole_js) = page_of(&markup, Some(whole_titles.clone()));
    let (whole, took) = set(&mut whole_doc, &whole_js);
    assert!(whole.is_ok(), "{whole:?}");
    assert_eq!(
        whole_doc.author_stylesheets().count(),
        1,
        "the whole parse applied the style element"
    );
    assert_eq!(
        whole_titles.0.lock().unwrap().as_slice(),
        ["t".to_owned()],
        "the whole parse set the window title"
    );

    let titles = Arc::new(Titles::default());
    let (mut doc, js) = page_of(&markup, Some(titles.clone()));
    let before = doc.tree().len();
    let styles = doc.author_stylesheets().count();
    let budget = took / 10;
    let (cut, cut_took) =
        meow_js::with_script_budget(budget.max(Duration::from_millis(5)), || set(&mut doc, &js));
    assert!(cut.is_err(), "a call ten times over its budget finished");
    assert!(
        cut_took < took / 2,
        "the cut call took {cut_took:?}, the whole parse {took:?}"
    );
    let keep = doc
        .get_element_by_id("keep")
        .expect("the element lost its old child");
    assert_eq!(doc.get_node(keep).unwrap().text_content(), "old");
    assert_eq!(doc.tree().len(), before, "the cut parse left nodes behind");
    assert_eq!(
        doc.author_stylesheets().count(),
        styles,
        "the cut parse applied a stylesheet"
    );
    assert!(
        titles.0.lock().unwrap().is_empty(),
        "the cut parse changed the window title"
    );
}
