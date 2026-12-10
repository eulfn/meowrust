//! J2/J3 (M6 code review): a native call cannot outrun the budget, and page text handed to Blitz has
//! a per-document budget of its own. The review's hostile probes finish at once with a caught error
//! instead of running for minutes at GBs. Each test catches in JS and asserts on the error's
//! `name`/`message` (rquickjs prints every caught exception as "Error: ...") and on the elapsed time.
//!
//! The node half of the budget is unit-tested in `src/lib.rs`: creating 200 000 nodes through the
//! bindings cannot be done inside the 2 s script budget in a debug build, and blitz's `innerHTML`
//! parse is superlinear (16 000 elements took 12.7 s), so an end-to-end node probe would not be a
//! 3 s test.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

/// Run `html`'s inline scripts and report the document, the errors that escaped and how long it took.
fn run(html: &str) -> (BaseDocument, Vec<String>, Duration) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let t = Instant::now();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    let took = t.elapsed();
    (doc, errs, took)
}

/// What the script caught, written to `<title>`; a run that threw nothing leaves `t` behind.
fn caught(doc: &BaseDocument) -> String {
    doc.find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default()
}

#[test]
fn a_16_mib_inner_html_is_refused_at_once() {
    // J2's probe: `d.innerHTML = '<b>x</b>'.repeat(2e6)` ran >120 s at 1.6 GB RSS before the cap.
    // The input is refused before the copy, and the page sees a real RangeError.
    let (doc, errs, took) = run(r#"<title>t</title><div id=d></div><script>
          try { document.getElementById('d').innerHTML = '<b>x</b>'.repeat(2e6); }
          catch (e) { document.title = e.name; }
        </script>"#);
    assert!(took < Duration::from_secs(3), "took {took:?}");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(caught(&doc), "RangeError");
}

#[test]
fn text_nodes_past_the_document_budget_throw() {
    // J3's probe: 29 x 16 MB text nodes (464 MB) with no error before the budget. Once the byte
    // budget is gone even the catch block cannot write to the DOM, so it re-throws instead.
    let (doc, errs, took) = run(r#"<title>t</title><script>
          var t = 'x'.repeat(16 * 1024 * 1024);
          try { for (var i = 0; i < 29; i++) document.body.appendChild(document.createTextNode(t)); }
          catch (e) { throw new Error('caught: ' + e.name + ': ' + e.message); }
        </script>"#);
    assert!(took < Duration::from_secs(3), "took {took:?}");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(
        errs[0].contains("caught: Error: DOM budget exceeded"),
        "{errs:?}"
    );
    assert_eq!(caught(&doc), "t", "the DOM is untouched after the throw");
}

#[test]
fn one_inner_html_call_is_capped_far_below_what_blitz_parses_slowly() {
    // S7: `'<i></i>'.repeat(n)` took 5.3 s at 28 KB and 22.9 s at 56 KB in a debug build, and no
    // interrupt can cut a native call, so the cap on one `innerHTML` input is 16 KiB, not 1 MiB.
    let (doc, errs, took) = run(r#"<title>t</title><div id=d></div><script>
          try { document.getElementById('d').innerHTML = '<i></i>'.repeat(5000); }
          catch (e) { document.title = e.name; }
        </script>"#);
    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(caught(&doc), "RangeError");
}

/// T10 (batch 6): the missing half of P8. An `innerHTML` just *under* the 16 KiB cap must finish inside
/// the 2 s script budget in a debug build too — the cap bounds one call, and this is the size it allows
/// (2 340 × `<i></i>` = 16 380 bytes).
#[test]
fn a_16_kib_inner_html_stays_inside_the_script_budget() {
    let (doc, errs, took) = run(r#"<title>t</title><div id=d></div><script>
          document.getElementById('d').innerHTML = '<i></i>'.repeat(2340);
          document.title = String(document.getElementById('d').querySelectorAll('i').length);
        </script>"#);
    println!("one 16 KiB innerHTML: {took:?}, errors {errs:?}");
    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(caught(&doc), "2340");
}
