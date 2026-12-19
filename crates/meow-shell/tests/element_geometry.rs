//! Element geometry against the shell's own page: `getBoundingClientRect`, `getClientRects` and the
//! `offset*`/`client*`/`scroll*` sizes read the box the last layout gave the element. The page's
//! scripts run after the window's first frame here, as timers and event handlers do.

use meow_shell::{build_page, build_page_unscripted};

/// An absolutely placed box with padding and a border, a block in the normal flow below it, and a
/// detached element.
const PAGE: &str = r#"<!doctype html><style>
  body { margin: 0 }
  #a { position: absolute; left: 30px; top: 40px; width: 100px; height: 50px;
       padding: 5px; border: 2px solid black }
  #b { width: 60px; height: 20px; margin-top: 200px }
</style><body>
  <div id=a></div>
  <div id=b></div>
  <i id=out></i>
  <script>
    var a = document.getElementById('a');
    var b = document.getElementById('b');
    var r = a.getBoundingClientRect();
    var rb = b.getBoundingClientRect();
    var d = document.createElement('div');
    var rd = d.getBoundingClientRect();
    document.getElementById('out').textContent = [
      r.x, r.y, r.width, r.height, r.left, r.top, r.right, r.bottom,
      a.offsetWidth, a.offsetHeight, a.clientWidth, a.clientHeight,
      a.offsetLeft, a.offsetTop, a.offsetParent === document.body,
      rb.y, rb.width, rb.height, b.offsetTop,
      a.getClientRects().length, d.getClientRects().length,
      rd.width, rd.height, d.offsetWidth, String(d.offsetParent),
      JSON.stringify(r.toJSON()) === JSON.stringify({x: r.x, y: r.y, width: r.width, height: r.height,
        top: r.top, right: r.right, bottom: r.bottom, left: r.left}),
    ].join('|');
  </script></body>"#;

/// Build the page unscripted in an 800×600 window, run the first frame's style and layout pass, then
/// the scripts, and return what they wrote into `#out`, split on `|`.
fn run(page_html: &str) -> Vec<String> {
    let mut page = build_page_unscripted(page_html, "http://127.0.0.1/", None);
    let mut viewport = page.viewport().clone();
    viewport.window_size = (800, 600);
    page.set_viewport(viewport);
    page.resolve_at_time_origin();
    page.run_scripts();
    let id = page.get_element_by_id("out").expect("#out");
    let got = page.get_node(id).unwrap().text_content();
    got.split('|').map(str::to_owned).collect()
}

#[test]
fn a_laid_out_box_reports_its_border_box() {
    let p = run(PAGE);
    assert_eq!(p.len(), 26, "{p:?}");
    assert_eq!(
        &p[0..8],
        ["30", "40", "114", "64", "30", "40", "144", "104"],
        "{p:?}"
    );
    assert_eq!(
        p[25], "true",
        "toJSON does not carry the rect's fields: {p:?}"
    );
}

#[test]
fn offset_and_client_sizes_follow_the_box_model() {
    let p = run(PAGE);
    assert_eq!(&p[8..12], ["114", "64", "110", "60"], "{p:?}");
    assert_eq!(&p[12..15], ["30", "40", "true"], "{p:?}");
}

#[test]
fn a_block_in_the_flow_sits_below_its_margin() {
    let p = run(PAGE);
    assert_eq!(&p[15..19], ["200", "60", "20", "200"], "{p:?}");
}

#[test]
fn a_detached_element_has_no_box() {
    let p = run(PAGE);
    assert_eq!(&p[19..21], ["1", "0"], "{p:?}");
    assert_eq!(&p[21..25], ["0", "0", "0", "null"], "{p:?}");
}

#[test]
fn before_the_first_frame_the_box_is_zero() {
    let page = build_page(PAGE, "http://127.0.0.1/", None);
    let id = page.get_element_by_id("out").expect("#out");
    let got = page.get_node(id).unwrap().text_content();
    let p: Vec<&str> = got.split('|').collect();
    assert_eq!(p.len(), 26, "{got:?}");
    assert_eq!(&p[0..4], ["0", "0", "0", "0"], "{got:?}");
    assert_eq!(p[8], "0", "{got:?}");
}

/// A positioned parent with padding and a border, an inline run of text, and a hidden element.
const NESTED: &str = r#"<!doctype html><style>
  body { margin: 0 }
  #p { position: relative; left: 10px; top: 10px; padding: 3px; border: 4px solid black }
  #c { width: 20px; height: 20px; margin-left: 5px }
</style><body>
  <div id=p><div id=c></div></div>
  <p style="margin: 0">ab <span id=s>cd</span></p>
  <div style="display: none"><div id=h style="width: 50px; height: 50px"></div></div>
  <i id=out></i>
  <script>
    var c = document.getElementById('c');
    var s = document.getElementById('s').getBoundingClientRect();
    var h = document.getElementById('h');
    document.getElementById('out').textContent = [
      c.offsetParent === document.getElementById('p'), c.offsetLeft, c.offsetTop,
      c.getBoundingClientRect().x, c.getBoundingClientRect().y,
      s.width > 0, s.x > 0, s.height > 0,
      document.documentElement.clientWidth === innerWidth,
      h.offsetWidth, h.getClientRects().length, String(h.offsetParent),
      document.documentElement.clientWidth,
    ].join('|');
  </script></body>"#;

#[test]
fn a_positioned_parent_is_the_offset_parent() {
    let p = run(NESTED);
    assert_eq!(p.len(), 13, "{p:?}");
    assert_eq!(&p[0..5], ["true", "8", "3", "22", "17"], "{p:?}");
}

#[test]
fn an_inline_element_reports_its_line_fragments() {
    let p = run(NESTED);
    assert_eq!(&p[5..8], ["true", "true", "true"], "{p:?}");
}

#[test]
fn the_root_client_size_is_the_viewport_and_a_hidden_element_has_no_box() {
    let p = run(NESTED);
    assert_eq!(p[8], "true", "{p:?}");
    assert_eq!(p[12], "800", "{p:?}");
    assert_eq!(&p[9..12], ["0", "0", "null"], "{p:?}");
}
