//! `document.write`/`document.writeln` (M7): the markup goes where the parser would put it — after
//! the running script element, or at the end of `body` outside one — parsed through the detached
//! `innerHTML` path, with a `<script>` rebuilt and run like an appended one.

use std::time::Instant;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::Js;

fn start_logged(html: &str) -> (BaseDocument, Js, Vec<String>) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, None);
    (doc, js.expect("engine"), errs)
}

fn start(html: &str) -> (BaseDocument, Js) {
    let (doc, js, errs) = start_logged(html);
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js)
}

/// One turn of the event loop, as the shell gives the page one per frame: timers, then the scripts
/// the page added.
fn tick(doc: &mut BaseDocument, js: &Js) {
    js.enter(doc, |_| js.tick(Instant::now()));
}

/// Runs `src` in the page and returns what it put in `#out`.
fn eval(doc: &mut BaseDocument, js: &Js, src: &str) -> String {
    js.enter(doc, |_| js.eval("check", src))
        .unwrap_or_else(|e| panic!("{e}"));
    let id = doc.get_element_by_id("out").expect("#out");
    doc.get_node(id).unwrap().text_content()
}

fn out(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("out").expect("#out");
    doc.get_node(id).unwrap().text_content()
}

#[test]
fn a_write_after_the_running_script_leaves_the_markup_after_it() {
    let (doc, _js) = start(
        "<i id=out></i>\
         <script>var first = document.currentScript;\
         document.write('<p id=w>hi</p>');</script>\
         <script>document.getElementById('out').textContent =\
           document.getElementById('w').textContent + '|' +\
           (document.getElementById('w').previousSibling === first);</script>",
    );
    assert_eq!(out(&doc), "hi|true");
}

#[test]
fn writeln_adds_the_newline_after_the_markup() {
    let (doc, _js) = start(
        "<i id=out></i>\
         <script>document.writeln('<p id=w>hi</p>');</script>\
         <script>var w = document.getElementById('w');\
           document.getElementById('out').textContent = w.textContent + '|' +\
             (w.nextSibling && w.nextSibling.nodeType === 3 && w.nextSibling.data === '\\n');</script>",
    );
    assert_eq!(out(&doc), "hi|true");
}

#[test]
fn a_timer_write_lands_in_body() {
    let (mut doc, js) = start(
        "<div id=after></div>\
         <script>setTimeout(function () { document.write('<p id=t>timer</p>'); }, 0);</script>\
         <i id=out></i>",
    );
    tick(&mut doc, &js);
    let got = eval(
        &mut doc,
        &js,
        "var t = document.getElementById('t');\
         document.getElementById('out').textContent =\
           (t.parentNode === document.body) + '|' + t.textContent;",
    );
    assert_eq!(got, "true|timer");
}

#[test]
fn a_written_script_sets_a_global_on_a_tick() {
    let (mut doc, js) = start(
        r#"<script>document.write('<script>globalThis.written = 42;<\/script>');</script>
           <i id=out></i>"#,
    );
    tick(&mut doc, &js);
    let got = eval(
        &mut doc,
        &js,
        "document.getElementById('out').textContent = String(globalThis.written);",
    );
    assert_eq!(got, "42");
}

#[test]
fn a_write_over_the_cap_throws_a_range_error_and_the_page_continues() {
    let (doc, _js) = start(
        "<i id=out></i>\
         <script>\
           var name = '';\
           try { document.write('a'.repeat(16385)); } catch (e) { name = e.name; }\
           document.write('<p id=ok>x</p>');\
         </script>\
         <script>document.getElementById('out').textContent = name + '|' + document.getElementById('ok').textContent;</script>",
    );
    assert_eq!(out(&doc), "RangeError|x");
}

#[test]
fn written_scripts_past_the_added_cap_stop_at_the_cap_and_the_page_continues() {
    let (mut doc, js, errs) = start_logged(
        r#"<script>
           var c = 0;
           var m = '';
           for (var i = 0; i < 300; i += 1) m += '<script>c=(c|0)+1<\/script>';
           document.write(m);
           globalThis.done = true;
         </script>
         <i id=out></i>"#,
    );
    tick(&mut doc, &js);
    let got = eval(
        &mut doc,
        &js,
        "document.getElementById('out').textContent = String(globalThis.c) + '|' + globalThis.done;",
    );
    let ran: u32 = got.split('|').next().unwrap().parse().unwrap();
    assert!(
        ran > 0 && ran <= 256,
        "only MAX_ADDED_SCRIPTS written scripts may run, got {ran}"
    );
    assert!(
        got.ends_with("|true"),
        "the page stopped after the write: {got}"
    );
    assert!(
        errs.iter().any(|e| e.contains("too many scripts added")),
        "the cap refusal is not reported: {errs:?}"
    );
}
