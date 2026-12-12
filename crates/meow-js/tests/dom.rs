//! Window-free: scripts run against a blitz-dom document and the DOM shows what they did.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig, LocalName};
use blitz_html::HtmlDocument;

// The shell's `build_document` sets the same parser provider; without it `innerHTML` does nothing.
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

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn script_edits_the_dom() {
    let (doc, errs) = run(r#"<title>old</title><h1 id=h>hello</h1><div id=box></div>
        <script>
          var h = document.getElementById('h');
          h.textContent = 'changed';
          h.setAttribute('class', 'big');
          var s = document.createElement('span');
          s.textContent = 'kid';
          s.style.backgroundColor = 'red';
          document.getElementById('box').appendChild(s);
          document.title = 'new title';
          document.querySelector('#box').setAttribute('data-x', h.getAttribute('class'));
          console.log('hi', 1);
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "h"), "changed");
    assert_eq!(text(&doc, "box"), "kid");
    let b = doc.get_node(doc.get_element_by_id("box").unwrap()).unwrap();
    assert_eq!(b.attr(LocalName::from("data-x")), Some("big"));
    let span = doc.get_node(b.children[0]).unwrap();
    assert!(span.element_data().unwrap().style_attribute.is_some());
    assert_eq!(doc.find_title_node().unwrap().text_content(), "new title");
}

#[test]
fn inner_html_remove_child_and_microtasks() {
    let (doc, errs) = run(r#"<div id=a><p id=p>x</p></div><div id=b></div>
        <script>
          var a = document.getElementById('a');
          a.removeChild(document.getElementById('p'));
          document.getElementById('b').innerHTML = '<b id=n>bold</b>';
          Promise.resolve().then(function () { document.body.setAttribute('data-done', 'yes'); });
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "a"), "");
    assert_eq!(text(&doc, "n"), "bold");
    let body = doc.query_selector("body").unwrap().unwrap();
    let body = doc.get_node(body).unwrap();
    assert_eq!(body.attr(LocalName::from("data-done")), Some("yes"));
}

#[test]
fn exception_is_caught_and_later_scripts_still_run() {
    let (doc, errs) = run(r#"<p id=p>a</p>
        <script>
          var x = 1;
          throw new Error('boom');
        </script>
        <script>document.getElementById('p').textContent = 'ran';</script>"#);
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].starts_with("meow-js: inline #1:3: "), "{errs:?}");
    assert!(errs[0].contains("boom"));
    assert_eq!(text(&doc, "p"), "ran");
}

#[test]
fn infinite_loop_is_interrupted() {
    let t = Instant::now();
    let (doc, errs) = run("<p id=p>a</p><script>while(true){}</script>\
        <script>document.getElementById('p').textContent='after';</script>");
    assert!(
        t.elapsed() < Duration::from_secs(10),
        "took {:?}",
        t.elapsed()
    );
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("budget"), "{errs:?}");
    assert_eq!(text(&doc, "p"), "after");
}

#[test]
fn document_title_is_created_when_the_page_has_none() {
    let (doc, errs) = run("<head></head><body><script>document.title='made';</script></body>");
    assert!(errs.is_empty(), "{errs:?}");
    let title = doc.find_title_node().expect("a title node was created");
    assert_eq!(title.text_content(), "made");
    let head = doc.query_selector("head").unwrap().unwrap();
    assert_eq!(title.parent, Some(head), "the title is in <head>");
}

#[test]
fn a_page_gets_at_most_five_seconds_of_script_time_in_total() {
    let spin = "<script>while(true){}</script>";
    let html = [spin, spin, spin, spin].concat();
    let t = Instant::now();
    let (_, errs) = run(&html);
    let elapsed = t.elapsed();
    // Four scripts at 2 s each would take 8 s; the page's 5 s budget caps them.
    assert!(elapsed >= Duration::from_secs(4), "too quick: {elapsed:?}");
    assert!(elapsed < Duration::from_secs(7), "over budget: {elapsed:?}");
    assert_eq!(errs.len(), 4, "{errs:?}");
    assert!(errs.iter().all(|e| e.contains("budget")), "{errs:?}");
}

#[test]
fn memory_bomb_hits_the_limit() {
    let (_, errs) =
        run("<script>var a = []; for (;;) a.push('x'.repeat(1 << 20) + a.length);</script>");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(
        errs[0].contains("memory") || errs[0].contains("budget"),
        "{errs:?}"
    );
}

#[test]
fn stale_handle_throws() {
    let (doc, errs) = run(r#"<div id=a></div><title>t</title>
        <script>
          var a = document.getElementById('a');
          var s = document.createElement('span');
          a.appendChild(s);
          a.textContent = 'dropped the span';
          try { s.textContent; document.title = 'no throw'; } catch (e) { document.title = 'caught'; }
          s.setAttribute('x', 'y');
        </script>"#);
    assert_eq!(doc.find_title_node().unwrap().text_content(), "caught");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("stale"), "{errs:?}");
}

#[test]
fn src_script_runs_in_order_and_missing_src_is_an_error() {
    let dir = std::env::temp_dir().join(format!("meow-js-src-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.js"), "window.v = 'from-file';").unwrap();
    let base = url::Url::from_directory_path(&dir)
        .unwrap()
        .join("page.html")
        .unwrap();
    let mut doc = HtmlDocument::from_html(
        r#"<p id=p></p><script src="a.js"></script><script>document.getElementById('p').textContent = v;</script><script src="nope.js"></script>"#,
        DocumentConfig::default(),
    )
    .into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(base.as_str()));
    assert_eq!(text(&doc, "p"), "from-file");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].starts_with("meow-js: nope.js:0:"), "{errs:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// T8 (batch 6): `appendChild` accepts the root, so a page can move `<html>` under a detached element
/// and leave the document with no root at all. The engine survives that run — nothing panics, the
/// document is still there to read — and style/layout, which are the window's, are not exercised here.
#[test]
fn a_page_can_detach_its_root_and_the_engine_survives_it() {
    let (doc, errs) = run(r#"<title>t</title><p id=p>x</p>
        <script>
          var box = document.createElement('div');
          box.appendChild(document.documentElement);
          document.title = String(document.getElementById('p') === null);
        </script>"#);
    println!("after detaching the root: errors {errs:?}");
    assert!(errs.is_empty(), "{errs:?}");
    // With no root there is no `<body>` and no `id=p` to find: the page reads its own wreckage, not a
    // panic. The title write after the move is what proves the engine is still running.
    assert!(
        doc.query_selector_all("body")
            .map(|v| v.is_empty())
            .unwrap_or(true)
    );
}

/// J3: an attribute name becomes an atom in Blitz, outside the JS heap the text budget covers, so an
/// over-long name is refused rather than grown uncharged. 1 KiB is far past any real name.
#[test]
fn an_over_long_attribute_name_is_a_range_error() {
    let (doc, errs) = run(r#"<p id=p>x</p><script>
        try { document.getElementById('p').setAttribute('a'.repeat(2048), 'v'); }
        catch (e) { document.title = e.name + ': ' + e.message; }
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    let title = doc
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    assert!(title.contains("RangeError"), "{title:?}");
    assert!(title.contains("name is longer than 1 KiB"), "{title:?}");
}

/// J3: a custom property name is kept by stylo, outside the JS heap too.
#[test]
fn an_over_long_style_property_name_is_a_range_error() {
    let (doc, errs) = run(r#"<p id=p>x</p><script>
        try { document.getElementById('p').style.setProperty('--' + 'a'.repeat(2046), 'x'); }
        catch (e) { document.title = e.name + ': ' + e.message; }
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    let title = doc
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    assert!(title.contains("RangeError"), "{title:?}");
    assert!(title.contains("name is longer than 1 KiB"), "{title:?}");
}

/// J3: the tag name is an atom too, and `create` validated its characters but not its length.
#[test]
fn an_over_long_tag_name_is_a_range_error() {
    let (doc, errs) = run(r#"<p id=p>x</p><script>
        try { document.createElement('a'.repeat(2048)); }
        catch (e) { document.title = e.name + ': ' + e.message; }
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    let title = doc
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    assert!(title.contains("RangeError"), "{title:?}");
    assert!(title.contains("name is longer than 1 KiB"), "{title:?}");
}

/// J3: `removeAttribute` takes a name as well; an over-long one is refused like the setters, but it
/// charges nothing (it frees rather than copies).
#[test]
fn an_over_long_attribute_name_is_a_range_error_on_remove_too() {
    let (doc, errs) = run(r#"<p id=p>x</p><script>
        try { document.getElementById('p').removeAttribute('a'.repeat(2048)); }
        catch (e) { document.title = e.name + ': ' + e.message; }
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    let title = doc
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    assert!(title.contains("RangeError"), "{title:?}");
    assert!(title.contains("name is longer than 1 KiB"), "{title:?}");
}

/// J3: a name's bytes are charged to the same text budget the values are, so a loop of 1 KiB names
/// cannot grow native memory past the cap. The budget is spent with values first (1 MiB a call, so a
/// few dozen calls, not DOM_TEXT_BYTES/1000) and 1 KiB names then tip it. The catch re-throws: once
/// the budget is gone even `document.title = ...` is charged and would throw instead.
#[test]
fn dom_names_are_charged_to_the_text_budget() {
    let chunk = 1usize << 20;
    let chunks = meow_js::DOM_TEXT_BYTES / chunk - 1;
    let (_doc, errs) = run(&format!(
        r#"<p id=p>x</p><script>
          var el = document.getElementById('p');
          var big = 'x'.repeat({chunk});
          for (var i = 0; i < {chunks}; i++) el.setAttribute('data-big', big);
          var made = 0;
          try {{
            for (var j = 0; j < 5000; j++) {{ el.setAttribute('a'.repeat(1000), ''); made++; }}
          }} catch (e) {{ throw new Error('made=' + made + ' ' + e.name + ': ' + e.message); }}
        </script>"#
    ));
    assert_eq!(errs.len(), 1, "{errs:?}");
    let made: usize = errs[0]
        .split("made=")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    assert!(
        made >= 100,
        "100 one-KiB names succeed before the cap: {errs:?}"
    );
    assert!(
        errs[0].contains("DOM budget exceeded"),
        "the names are charged: {errs:?}"
    );
}
