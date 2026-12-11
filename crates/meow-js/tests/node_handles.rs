//! Node ids reach JS as handles that stay exact (P2-11): a raw `NodeId` is `version << 32 | slot`, and
//! an f64 rounds anything of 2^53 or more, so a slot reused past version 2^21 named the wrong node.

use blitz_traits::node_id::NodeId;
use meow_js::{fid, unfid};

#[test]
fn ids_that_an_f64_could_not_tell_apart_get_different_handles_and_come_back() {
    // Same version, slots one apart, far past 2^53: as raw f64s these two are the same number.
    let a = NodeId::from_u64((3_000_000_000u64 << 32) | 5);
    let b = NodeId::from_u64((3_000_000_000u64 << 32) | 6);
    assert_eq!(
        a.as_u64() as f64,
        b.as_u64() as f64,
        "premise: f64 loses it"
    );
    let (ha, hb) = (fid(a), fid(b));
    assert_ne!(ha, hb);
    assert_eq!(unfid(ha), a);
    assert_eq!(unfid(hb), b);
    assert_eq!(fid(a), ha, "the same node keeps its handle");
}

#[test]
fn a_number_that_is_not_a_handle_never_resolves() {
    for bad in [-1.0, 0.5, f64::NAN, 1e300, f64::INFINITY] {
        let id = unfid(bad);
        assert_eq!(id, NodeId::default(), "{bad}");
    }
}

/// What `document.createElement('i')._id` is in a fresh document after `before` ran in it (B1 of the
/// fef01ea review): the page throws the handle so it comes back in the error list.
fn next_handle(before: &str) -> f64 {
    use blitz_dom::DocumentConfig;
    use blitz_html::HtmlDocument;
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let html = format!(
        "<body><script>{before} throw new Error('id:' + document.createElement('i')._id);</script>"
    );
    let mut doc = HtmlDocument::from_html(&html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    let message = errs.first().expect("the script throws its handle");
    let (_, id) = message
        .rsplit_once("id:")
        .expect("the handle is in the message");
    id.trim().parse().unwrap_or_else(|_| panic!("{message}"))
}

#[test]
fn a_documents_handles_start_over_and_do_not_pile_up_across_documents() {
    // One document hands out hundreds of handles ...
    let busy = next_handle("for (var i = 0; i < 500; i++) document.createElement('i');");
    assert!(busy >= 500.0, "premise: {busy}");
    // ... and the next document's table is its own, so it starts near zero and leaks nothing to the page.
    let fresh = next_handle("");
    assert!(fresh < 100.0, "a new document inherited handles: {fresh}");
}
