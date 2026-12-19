//! `document.elementFromPoint`/`elementsFromPoint` and an element's own scroll offset
//! (`scrollTop`, `scrollLeft`, `scrollTo`, `scrollBy`), read from and applied to the last layout. The
//! page's scripts run after the window's first frame here, as timers and event handlers do.

use meow_shell::{build_page, build_page_unscripted};

/// A scroll box at the top left, its tall content, and an absolutely placed square.
const PAGE: &str = r#"<!doctype html><style>
  body { margin: 0 }
  #box { width: 100px; height: 100px; overflow: auto }
  #inner { width: 300px; height: 500px }
  #t { position: absolute; left: 200px; top: 200px; width: 50px; height: 50px }
</style><body>
  <div id=box><div id=inner></div></div>
  <div id=t></div>
  <i id=out></i>
  <script>
    var box = document.getElementById('box');
    var t = document.getElementById('t');
    var at = (x, y) => { var e = document.elementFromPoint(x, y); return e ? e.id || e.tagName : 'null'; };
    var all = document.elementsFromPoint(225, 225).map(e => e.id || e.tagName).join(',');
    var log = [at(225, 225), at(50, 50), at(-1, -1), at(5000, 5), all];
    box.scrollTop = 150; log.push(box.scrollTop);
    box.scrollTop = 10000; log.push(box.scrollTop);
    box.scrollLeft = 50; log.push(box.scrollLeft);
    box.scrollTo({ top: 20 }); log.push(box.scrollTop + ':' + box.scrollLeft);
    box.scrollBy(0, 5); log.push(box.scrollTop);
    box.scrollTo(0, 0); log.push(box.scrollTop + ':' + box.scrollLeft);
    var d = document.createElement('div');
    d.scrollTop = 30; log.push(d.scrollTop);
    log.push(document.documentElement.scrollTop + ':' + (document.scrollingElement === document.documentElement));
    log.push(t.scrollTop + ':' + t.scrollLeft);
    document.getElementById('out').textContent = log.join('|');
  </script></body>"#;

fn out(page: &meow_shell::page::PageDoc) -> Vec<String> {
    let id = page.get_element_by_id("out").expect("#out");
    let got = page.get_node(id).unwrap().text_content();
    got.split('|').map(str::to_owned).collect()
}

/// Build the page unscripted in an 800×600 window, run the first frame's style and layout pass, then
/// the scripts, and return what they wrote into `#out`, split on `|`.
fn run() -> Vec<String> {
    let mut page = build_page_unscripted(PAGE, "http://127.0.0.1/", None);
    let mut viewport = page.viewport().clone();
    viewport.window_size = (800, 600);
    page.set_viewport(viewport);
    page.resolve_at_time_origin();
    page.run_scripts();
    out(&page)
}

#[test]
fn element_from_point_finds_the_topmost_element() {
    let p = run();
    assert_eq!(p.len(), 14, "{p:?}");
    assert_eq!(&p[0..4], ["t", "inner", "null", "null"], "{p:?}");
}

#[test]
fn elements_from_point_lists_topmost_first_down_to_the_root() {
    let p = run();
    let all: Vec<&str> = p[4].split(',').collect();
    assert_eq!(all.first(), Some(&"t"), "{p:?}");
    assert_eq!(all.last(), Some(&"HTML"), "{p:?}");
}

#[test]
fn an_element_scrolls_within_its_range() {
    let p = run();
    assert_eq!(&p[5..10], ["150", "400", "50", "20:50", "25"], "{p:?}");
    assert_eq!(p[10], "0:0", "{p:?}");
}

#[test]
fn an_element_with_nothing_to_scroll_stays_at_zero() {
    let p = run();
    assert_eq!(p[11], "0", "a detached element scrolled: {p:?}");
    assert_eq!(p[12], "0:true", "{p:?}");
    assert_eq!(p[13], "0:0", "{p:?}");
}

#[test]
fn before_the_first_frame_there_is_nothing_to_hit_or_scroll() {
    let page = build_page(PAGE, "http://127.0.0.1/", None);
    let p = out(&page);
    assert_eq!(p.len(), 14, "{p:?}");
    assert_eq!(&p[0..2], ["null", "null"], "{p:?}");
    assert_eq!(p[5], "0", "{p:?}");
}
