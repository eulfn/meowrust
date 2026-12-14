//! Observer constructors (F: pages that build one at load abort the rest of their script).
//! MutationObserver reports the mutations the prelude's native-backed methods already make; the
//! IntersectionObserver and ResizeObserver stubs answer the API without reading layout.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(body: &str) -> (BaseDocument, Vec<String>) {
    let html = format!("<div id=host></div><i id=out></i><script>{body}</script>");
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(&html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn an_appended_child_is_one_childlist_record_with_its_target_and_added_nodes() {
    let (doc, errs) = run(r#"
        var host = document.getElementById('host');
        var obs = new MutationObserver(function (records) {
            var r = records[0];
            document.getElementById('out').textContent = [
                records.length, r.type, r.target === host,
                r.addedNodes.length, r.addedNodes[0].tagName, r.removedNodes.length,
            ].join(',');
        });
        obs.observe(host, { childList: true });
        host.appendChild(document.createElement('b'));
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "1,childList,true,1,B,0");
}

#[test]
fn a_disconnected_observer_sees_no_later_mutation() {
    let (doc, errs) = run(r#"
        var host = document.getElementById('host');
        var seen = 0;
        var obs = new MutationObserver(function (records) { seen += records.length; });
        obs.observe(host, { childList: true });
        host.appendChild(document.createElement('b'));
        obs.disconnect();
        host.appendChild(document.createElement('i'));
        Promise.resolve().then(function () {
            document.getElementById('out').textContent = String(seen);
        });
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "1");
}

#[test]
fn an_attribute_change_is_only_reported_when_attributes_is_requested() {
    let (doc, errs) = run(r#"
        var host = document.getElementById('host');
        var seen = [];
        var off = new MutationObserver(function (rs) {
            for (var r of rs) seen.push('off:' + r.attributeName);
        });
        off.observe(host, { childList: true });
        var on = new MutationObserver(function (rs) {
            for (var r of rs) {
                seen.push('on:' + r.attributeName + ':' + r.target.getAttribute(r.attributeName));
            }
        });
        on.observe(host, { attributes: true });
        host.setAttribute('data-x', '1');
        Promise.resolve().then(function () {
            document.getElementById('out').textContent = seen.join(',');
        });
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "on:data-x:1");
}

#[test]
fn a_removed_attribute_is_one_attributes_record_and_is_gone() {
    let (doc, errs) = run(r#"
        var host = document.getElementById('host');
        host.setAttribute('title', 'old');
        var obs = new MutationObserver(function (rs) {
            var r = rs[0];
            document.getElementById('out').textContent = [
                rs.length, r.type, r.attributeName, r.target === host,
                String(host.getAttribute('title')),
            ].join(',');
        });
        obs.observe(host, { attributes: true });
        host.removeAttribute('title');
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "1,attributes,title,true,null");
}

#[test]
fn the_intersection_and_resize_stubs_construct_and_observe_without_throwing() {
    let (doc, errs) = run(r#"
        var ok = [], host = document.getElementById('host');
        try {
            var io = new IntersectionObserver(function () {});
            io.observe(host); ok.push('io');
        } catch (e) { ok.push('io:' + e); }
        try {
            var ro = new ResizeObserver(function () {});
            ro.observe(host); ok.push('ro');
        } catch (e) { ok.push('ro:' + e); }
        document.getElementById('out').textContent = ok.join(',');
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "io,ro");
}

#[test]
fn take_records_drains_pending_records_without_waiting_for_the_microtask() {
    let (doc, errs) = run(r#"
        var host = document.getElementById('host');
        var obs = new MutationObserver(function (rs) {
            document.getElementById('out').textContent = 'late:' + rs.length;
        });
        obs.observe(host, { childList: true, attributes: true, characterData: true });
        host.appendChild(document.createElement('b'));
        host.setAttribute('data-y', '2');
        host.textContent = 'hi';
        document.getElementById('out').textContent = [
            obs.takeRecords().map(function (r) { return r.type; }).join('+'),
            host.textContent,
        ].join(',');
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "childList+attributes+characterData,hi");
}

#[test]
fn the_intersection_stub_reports_one_initial_visible_record() {
    let (doc, errs) = run(r#"
        var got = '';
        var io = new IntersectionObserver(function (rs) {
            got = rs.length + ':' + rs[0].isIntersecting + ':' + rs[0].intersectionRatio;
        });
        io.observe(document.getElementById('host'));
        Promise.resolve().then(function () {
            document.getElementById('out').textContent = got;
        });
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "1:true:1");
}

/// A `DocumentFragment` moved into the page reports its children arriving (one record per child), not
/// the now-empty fragment itself, and `replaceChild` also reports the old child removed.
#[test]
fn a_fragments_move_reports_its_children_not_the_fragment() {
    let (doc, errs) = run(r#"
        var host = document.getElementById('host');
        var seen = [];
        var obs = new MutationObserver(function (records) {
            for (var i = 0; i < records.length; i++) {
                var r = records[i];
                seen.push(r.addedNodes.map(function (n) { return n.id; }).join('') + '/' +
                          r.removedNodes.map(function (n) { return n.id; }).join(''));
            }
            document.getElementById('out').textContent = seen.join('|');
        });
        obs.observe(host, { childList: true });
        var f = document.createDocumentFragment();
        var a = document.createElement('i'); a.id = 'a'; f.appendChild(a);
        var b = document.createElement('i'); b.id = 'b'; f.appendChild(b);
        host.appendChild(f);
        var g = document.createDocumentFragment();
        var c = document.createElement('i'); c.id = 'c'; g.appendChild(c);
        host.replaceChild(g, a);
    "#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "a/|b/|c/|/a",
        "the moved children are reported, not the fragment, and replaceChild reports the old child"
    );
}
