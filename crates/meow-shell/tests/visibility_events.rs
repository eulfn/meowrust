//! A tab that is hidden or shown fires `visibilitychange` at the document (bubbling to the window),
//! `document.hidden`/`visibilityState` follow the tab, and the page lifecycle adds `pageshow` after
//! `load` and `pagehide` before `unload`. Window-free: the shell's tab switch calls
//! `PageDoc::set_visible`, which these tests call directly.

use blitz_traits::time::Timestamp;
use meow_shell::page::PageDoc;

const PAGE: &str = r#"<!doctype html><body><p id="log"></p><script>
  const log = (s) => { document.getElementById('log').textContent += s + ';'; };
  log('start:' + document.visibilityState + ':' + document.hidden);
  document.addEventListener('visibilitychange', () => log('vis:' + document.visibilityState + ':' + document.hidden));
  window.addEventListener('visibilitychange', (e) => log('win-vis:' + (e.target === document)));
  window.addEventListener('pageshow', (e) => log('pageshow:' + e.persisted + ':' + (e.target === document)));
  window.addEventListener('pagehide', (e) => log('pagehide:' + e.persisted));
  window.addEventListener('unload', () => log('unload:' + document.visibilityState));
  window.addEventListener('beforeunload', () => log('beforeunload'));
  window.addEventListener('load', () => log('load'));
</script>"#;

fn page() -> PageDoc {
    let mut doc = meow_shell::build_page(PAGE, "http://example.com/v.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

fn log(doc: &PageDoc) -> Vec<String> {
    let id = doc.get_element_by_id("log").unwrap();
    let text = doc.get_node(id).unwrap().text_content();
    text.split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_page_starts_visible_and_shows_after_load() {
    let doc = page();
    let log = log(&doc);
    assert_eq!(
        log.first().map(String::as_str),
        Some("start:visible:false"),
        "{log:?}"
    );
    let load = log.iter().position(|s| s == "load");
    let show = log.iter().position(|s| s == "pageshow:false:true");
    assert!(load.is_some() && show > load, "{log:?}");
}

#[test]
fn hiding_and_showing_the_tab_fires_visibilitychange() {
    let mut doc = page();
    let seen = log(&doc).len();
    doc.set_visible(false);
    doc.set_visible(false);
    doc.set_visible(true);
    let got = log(&doc).split_off(seen);
    assert_eq!(
        got,
        [
            "vis:hidden:true",
            "win-vis:true",
            "vis:visible:false",
            "win-vis:true"
        ]
    );
}

#[test]
fn leaving_a_visible_page_hides_it_between_pagehide_and_unload() {
    let mut doc = page();
    let seen = log(&doc).len();
    doc.unload();
    let got = log(&doc).split_off(seen);
    assert_eq!(
        got,
        [
            "beforeunload",
            "pagehide:false",
            "vis:hidden:true",
            "win-vis:true",
            "unload:hidden"
        ]
    );
}

#[test]
fn leaving_a_hidden_page_fires_no_second_visibilitychange() {
    let mut doc = page();
    doc.set_visible(false);
    let seen = log(&doc).len();
    doc.unload();
    let got = log(&doc).split_off(seen);
    assert_eq!(got, ["beforeunload", "pagehide:false", "unload:hidden"]);
}

/// The text cap (2 MiB) is past after this listener, as in `js_entry_points.rs`: the refusal page
/// shows the shell's checks ran after a `visibilitychange` listener.
#[test]
fn a_visibilitychange_listener_is_checked_after() {
    let mut doc = meow_shell::build_page(
        "<body><p>t</p><script>document.addEventListener('visibilitychange', function () { \
         let t = 'x'.repeat(1024 * 1024); for (let i = 0; i < 3; i++) { \
         const p = document.createElement('p'); p.textContent = t; document.body.appendChild(p); } \
         });</script></body>",
        "https://deep.test/",
        None,
    );
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc.set_visible(false);
    assert!(
        doc.query_selector("#reason").unwrap().is_some(),
        "the page is not the refusal page after the listener put it over the text limit"
    );
}
