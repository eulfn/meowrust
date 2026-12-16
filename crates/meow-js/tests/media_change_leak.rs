//! A `MediaQueryList` joins the scheme walk only once it can hear `change`, so the `matchMedia()`
//! call a responsive page makes in every frame — and drops — stays collectable. Before the fix the
//! constructor kept every list for the document's life: the 64 MiB runtime died at 250 000
//! listenerless lists, so 8 turns of 50 000 (400 000 objects, about 100 MB if kept) prove the
//! retention while staying well inside the page's 5 s script budget.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::Js;

fn start(html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, None);
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

fn tick_at(doc: &mut BaseDocument, js: &Js, at: Instant) {
    js.enter(doc, |_| js.tick(at));
}

fn shown(doc: &BaseDocument) -> String {
    let n = doc.get_element_by_id("o").expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// 8 timer turns of 50 000 dropped lists are 400 000 objects: about 100 MB if the walk keeps them,
/// past the 64 MiB `MEMORY_LIMIT` (the old code died at 250 000, which proves the retention). With
/// the constructor registering every list this never reaches `done`; with only listening lists
/// registered the dead ones are collected and the page finishes.
#[test]
fn a_listenerless_media_query_list_is_not_kept() {
    let (mut doc, js) = start(
        r#"<p id=o></p><script>
          var made = 0;
          var id = setInterval(function () {
            for (var i = 0; i < 50000; i++) matchMedia('(prefers-color-scheme: dark)');
            made += 50000;
            document.getElementById('o').textContent = made === 400000 ? 'done' : String(made);
            if (made === 400000) clearInterval(id);
          }, 0);
        </script>"#,
    );
    // A future clock far ahead of the wall: each 500 ms turn is past the interval's 4 ms minimum,
    // and stays past the `max(real, simulated) + 4` due time however slowly a loaded machine runs.
    let base = Instant::now() + Duration::from_secs(1);
    let mut errors = Vec::new();
    let mut ran = 0;
    for turn in 1..=10 {
        ran += js.enter(&mut doc, |_| {
            js.tick(base + Duration::from_millis(500 * turn))
        });
        errors.extend(js.take_errors());
    }
    let got = shown(&doc);
    assert_eq!(
        got, "done",
        "the page stopped after {got} lists, {ran} callbacks: {errors:?}"
    );
    assert!(
        !errors.iter().any(|e| e.contains("out of memory")),
        "listenerless lists filled the runtime: {errors:?}"
    );
    assert!(errors.is_empty(), "{errors:?}");
}

/// The list is kept by the listener it holds, and `onchange =` is one: a page that never calls
/// `addEventListener` still hears the flip through the accessor's setter.
#[test]
fn an_onchange_only_list_hears_the_flip() {
    meow_js::set_prefers_dark(false);
    let (mut doc, js) = start(
        r#"<p id=o></p><script>
          var log = [];
          var show = function () { document.getElementById('o').textContent = log.join(','); };
          var mq = matchMedia('(prefers-color-scheme: dark)');
          mq.onchange = function (ev) { log.push('on:' + ev.matches); show(); };
        </script>"#,
    );
    tick_at(&mut doc, &js, Instant::now());
    assert_eq!(
        shown(&doc),
        "",
        "nothing fired while the scheme stood still"
    );
    meow_js::set_prefers_dark(true);
    tick_at(&mut doc, &js, Instant::now());
    assert_eq!(
        shown(&doc),
        "on:true",
        "the onchange-only list missed the flip"
    );
    meow_js::set_prefers_dark(false);
}
