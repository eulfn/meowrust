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

use blitz_dom::{BaseDocument, DocumentConfig, LocalName};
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

/// A script throw no handler took still reaches the engine's own log, as one bounded line (D166).
#[test]
fn a_script_throw_with_no_handler_leaves_one_log_line() {
    let (_doc, errs, _) = run("<title>t</title><script>throw new Error('boom');</script>");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("boom"), "{errs:?}");
}

/// A spent node budget must refuse an `innerHTML` before it is parsed, and a call that goes over must
/// not leave the nodes it built: the charge is recorded before it fails (S8), so without a precheck
/// every later call rebuilt the same formatting reconstruction, and without the removal the tree kept
/// all of them. 900 `<b>`s closed by one `</div>` and reopened by each repeated `<div>x</div>` build
/// ~270 000 elements from a 13 KiB string; a bigger construction does not fit the 16 KiB
/// `MAX_HTML_BYTES` cap, and one that takes over the page budget would leave no script time for the
/// refusal below — so the run is given [`PROBE_PAGE_BUDGET`] rather than the 5 s default, which a
/// loaded machine can spend on the parse alone.
const PROBE_PAGE_BUDGET: Duration = Duration::from_secs(60);

#[test]
fn a_spent_node_budget_refuses_inner_html_before_the_parse() {
    let (doc, errs, took) = meow_js::with_page_budget(PROBE_PAGE_BUDGET, || {
        run(
            r#"<title>t</title><div id=d></div><div id=e><span id=keep></span></div><script>
          const s = (()=>{let h='<div>';for(let i=0;i<900;i++)h+='<b id='+i+'>';return h+'</div>'+'<div>x</div>'.repeat(300)})();
          for (let k=0;k<3;k++){ try{ document.getElementById('d').innerHTML = s; }catch(e){} }
        </script><script>
          const s2 = (()=>{let h='<div>';for(let i=0;i<900;i++)h+='<b id='+i+'>';return h+'</div>'+'<div>x</div>'.repeat(300)})();
          const before = document.querySelectorAll('*').length;
          let threw = false;
          try { document.getElementById('e').innerHTML = s2; } catch (e) { threw = e.message === 'DOM budget exceeded'; }
          const after = document.querySelectorAll('*').length;
          const kept = document.getElementById('keep') ? 'kept' : 'lost';
          document.getElementById('e').setAttribute('data-r', threw + ',' + (before === after) + ',' + kept);
        </script>"#,
        )
    });
    let nodes = doc.tree().len();
    let out = doc
        .get_element_by_id("e")
        .and_then(|id| doc.get_node(id))
        .and_then(|node| node.attr(LocalName::from("data-r")))
        .unwrap_or_default()
        .to_owned();
    assert!(
        nodes < meow_js::DOM_NODES,
        "the tree holds {nodes} nodes after the refused parses ({took:?}, result {out:?}, errors {errs:?})"
    );
    assert_eq!(
        out, "true,true,kept",
        "the fourth assignment (threw, same count, marker survived) took {took:?}, errors {errs:?}"
    );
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

/// The review's class probe: `c.getElementsByClassName('a '.repeat(8e6))` over matching children ran
/// for minutes inside one native call, which the script interrupt cannot stop. A class list past the
/// selector cap is refused before the walk, so the page gets a `RangeError` at once.
#[test]
fn a_class_list_past_the_selector_cap_is_refused_at_once() {
    let (doc, errs, took) = run(
        r#"<title>t</title><div id=d><i class=a></i><i class=a></i><i class=a></i><i class=a></i></div><script>
          try { document.getElementById('d').getElementsByClassName('a '.repeat(8e6)); }
          catch (e) { document.title = e.name; }
        </script>"#,
    );
    assert!(took < Duration::from_secs(3), "took {took:?}");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(caught(&doc), "RangeError");
}

/// The document version turns the same class string into one selector, so a class list past the cap
/// must not reach the selector parser either.
#[test]
fn a_document_class_list_past_the_selector_cap_is_refused_at_once() {
    let (doc, errs, took) = run(r#"<title>t</title><div class=a></div><script>
          try { document.getElementsByClassName('a '.repeat(3000)); }
          catch (e) { document.title = e.name; }
        </script>"#);
    assert!(took < Duration::from_secs(3), "took {took:?}");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(caught(&doc), "RangeError");
}

/// A timer callback gets the budget its call was given, not the 2 s default: `with_script_budget`
/// sets the override the call into JS reads, and every callback then resets its own deadline — that
/// reset read the default, so a callback under a 50 ms override ran to two seconds regardless.
#[test]
fn a_callback_is_cut_at_the_budget_the_call_was_given() {
    let mut doc = HtmlDocument::from_html(
        "<title>t</title><p id=o>no</p><script>\
         setTimeout(function () { var end = Date.now() + 400; while (Date.now() < end) {} \
         document.getElementById('o').textContent = 'ran'; }, 0);</script>",
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = meow_js::start(&mut doc, None);
    let js = js.expect("an engine");
    assert!(errors.is_empty(), "{errors:?}");
    meow_js::with_script_budget(Duration::from_millis(50), || {
        js.enter(&mut doc, |_| {
            js.tick(Instant::now() + Duration::from_millis(1))
        })
    });
    let out = doc
        .get_element_by_id("o")
        .and_then(|id| doc.get_node(id))
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert_eq!(
        out, "no",
        "the callback ran past the budget the call was given"
    );
}

/// A selector under the 4 KiB cap can still nest `:is(` 819 deep — the most the cap allows. The parse
/// and the match run inside one native call, which the script interrupt cannot cut, and the selector
/// parser recurses per level, so this must return or throw: a native stack overflow would abort the
/// process and take every tab with it. `:is` is the deepest form; `:not`, `:where` and `:has` reach the
/// same parser and are probed at their own depth under the cap.
#[test]
fn a_deeply_nested_selector_does_not_overflow_the_native_stack() {
    // State the stack, rather than inherit the harness's: a gate that raised RUST_MIN_STACK would
    // otherwise widen the test's stack and weaken this proof without a word.
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            for pseudo in [":is(", ":not(", ":where(", ":has("] {
                let depth = (meow_js::MAX_SELECTOR_BYTES - 1) / (pseudo.len() + 1);
                let nested = format!("{}a{}", pseudo.repeat(depth), ")".repeat(depth));
                assert!(
                    nested.len() <= meow_js::MAX_SELECTOR_BYTES,
                    "{pseudo} at {depth} is over the cap"
                );
                assert!(
                    nested.len() + pseudo.len() + 1 > meow_js::MAX_SELECTOR_BYTES,
                    "{pseudo} at {depth} is not the deepest the cap allows"
                );
                let (doc, errs, took) = run(&format!(
                    r#"<title>t</title><div id=d></div><script>
          try {{ document.getElementById('d').querySelector('{nested}');
                 document.title = 'returned'; }}
          catch (e) {{ document.title = 'threw:' + e.name; }}
        </script>"#
                ));
                assert!(took < Duration::from_secs(3), "{pseudo} took {took:?}");
                assert!(errs.is_empty(), "{pseudo}: {errs:?}");
                let out = caught(&doc);
                assert!(
                    out == "returned" || out.starts_with("threw:"),
                    "{pseudo}: the query neither returned nor threw: {out:?}"
                );
            }
        })
        .expect("the probe thread")
        .join()
        .expect("the probe thread");
}
