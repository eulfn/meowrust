//! J2 residue: one `innerHTML` reconstruction must be refused before Blitz parses it. `setHtml` used
//! to charge the nodes only after the parse, so a 900-open-formatting reconstruction could build
//! hundreds of thousands of elements in a native call the script budget cannot interrupt
//! (KNOWN_ISSUES J2). `set_inner_html_calls` is the test seam that proves the parse never started.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn caught(doc: &BaseDocument) -> String {
    doc.find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default()
}

/// The nightly 25e5ce6 shape: 900 open formatting elements reopened by every `<div>`; three hundred
/// of those (about 12 KiB, under the 16 KiB cap) ask for about 270 000 built nodes, and the open
/// formatting elements alone put the estimate over `DOM_NODES` before the parse.
#[test]
fn a_reconstruction_past_the_node_budget_is_refused_before_the_parse() {
    let before = meow_js::set_inner_html_calls();
    let (doc, errs) = run(
        r#"<title>t</title><div id=d><b id=keep>old</b></div><script>
          const s = (()=>{let h='<div>';for(let i=0;i<900;i++)h+='<b id='+i+'>';return h+'</div>'+'<div>x</div>'.repeat(300)})();
          try { document.getElementById('d').innerHTML = s; }
          catch (e) { document.title = e.message; }
        </script>"#,
    );
    assert_eq!(
        meow_js::set_inner_html_calls(),
        before,
        "the parse ran before the estimate refused it"
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(caught(&doc), "DOM budget exceeded");
    assert!(
        doc.get_element_by_id("keep").is_some(),
        "the refusal cost the element its old children"
    );
}

/// The estimate must not refuse real markup: 420 ordinary units are 15 960 bytes, just under the
/// 16 KiB cap, and 1 680 built nodes are far under the budget.
#[test]
fn an_ordinary_16_kib_fragment_still_inserts() {
    let before = meow_js::set_inner_html_calls();
    let (doc, errs) = run(
        r#"<title>t</title><div id=d><b id=keep>old</b></div><script>
          const s = '<div class="row"><span>x</span></div>'.repeat(420);
          document.getElementById('d').innerHTML = s;
          document.title = document.getElementById('d').querySelectorAll('span').length;
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        meow_js::set_inner_html_calls() - before,
        1,
        "the ordinary fragment did not reach Blitz"
    );
    assert_eq!(caught(&doc), "420");
    assert!(doc.get_element_by_id("keep").is_none());
}
