//! `getComputedStyle` (M6): inline style first, then the document's resolved style from the pass before
//! the scripts, the initial `display` and `visibility` for a detached node, "" for an unknown property,
//! and a TypeError for anything that is not an element.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    // as after the first frame (timers, events): the shell's first frame resolves style before the
    // page's scripts run.
    doc.resolve_at_time_origin();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn out(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("out").expect("#out");
    doc.get_node(id).unwrap().text_content()
}

fn report(script: &str) -> String {
    let (doc, errs) = run(&format!(
        "<body><div id=h style='display:none'>x</div><div id=d>y</div><span id=s>z</span>\
         <i id=out></i><script>{script}</script>"
    ));
    assert!(errs.is_empty(), "{errs:?}");
    out(&doc)
}

/// The same page with a `<style>` block ahead of the body.
fn report_styled(style: &str, body: &str, script: &str) -> String {
    let (doc, errs) = run(&format!(
        "<!doctype html><style>{style}</style><body>{body}<i id=out></i><script>{script}</script>"
    ));
    assert!(errs.is_empty(), "{errs:?}");
    out(&doc)
}

#[test]
fn inline_display_none_is_reported() {
    let got = report(
        "var c = getComputedStyle(document.getElementById('h'));\
         document.getElementById('out').textContent = c.display + '|' + c.getPropertyValue('display');",
    );
    assert_eq!(got, "none|none");
}

#[test]
fn an_unstyled_div_is_block_a_span_inline_and_visibility_is_visible() {
    let got = report(
        "var d = getComputedStyle(document.getElementById('d')), s = getComputedStyle(document.getElementById('s'));\
         document.getElementById('out').textContent = d.display + '|' + s.display + '|' + d.visibility;",
    );
    assert_eq!(got, "block|inline|visible");
}

#[test]
fn camel_case_reads_the_kebab_property_and_an_unknown_one_is_empty() {
    let got = report(
        "document.getElementById('d').setAttribute('style', 'background-color: red !important; margin-top:2px');\
         var c = getComputedStyle(document.getElementById('d'));\
         document.getElementById('out').textContent = c.backgroundColor + '|' + c.marginTop + '|' + \
           c.getPropertyValue('no-such-property') + '|' + c.noSuchThing + '|';",
    );
    assert_eq!(got, "red|2px|||");
}

#[test]
fn a_non_element_throws_a_type_error() {
    let got = report(
        "var r = [];\
         for (var bad of [null, undefined, 5, 'x', document, document.createTextNode('t')]) {\
           try { getComputedStyle(bad); r.push('no'); } catch (e) { r.push(e instanceof TypeError ? 'T' : 'other'); }\
         }\
         document.getElementById('out').textContent = r.join('');",
    );
    assert_eq!(got, "TTTTTT");
}

#[test]
fn a_stylesheet_rule_gives_the_resolved_display_and_color() {
    let got = report_styled(
        "#x { display: flex; color: rgb(1, 2, 3) }",
        "<div id=x>x</div><div id=u>y</div>",
        "var c = getComputedStyle(document.getElementById('x'));\
         var u = getComputedStyle(document.getElementById('u'));\
         document.getElementById('out').textContent = c.display + '|' + c.color + '|' + u.color;",
    );
    let parts: Vec<&str> = got.split('|').collect();
    assert_eq!(parts[0], "flex", "{got:?}");
    assert!(!parts[1].is_empty(), "no resolved color: {got:?}");
    assert_ne!(
        parts[1], parts[2],
        "unstyled sibling reads the same color: {got:?}"
    );
}

#[test]
fn a_child_inherits_color_from_its_parent() {
    let got = report_styled(
        "#p { color: rgb(4, 5, 6) }",
        "<div id=p><span id=c>x</span></div>",
        "var p = getComputedStyle(document.getElementById('p'));\
         var c = getComputedStyle(document.getElementById('c'));\
         document.getElementById('out').textContent = p.color + '|' + c.color;",
    );
    let parts: Vec<&str> = got.split('|').collect();
    assert!(!parts[0].is_empty(), "parent has no color: {got:?}");
    assert_eq!(
        parts[0], parts[1],
        "child does not inherit the parent's color: {got:?}"
    );
}

#[test]
fn a_node_inside_display_none_resolves_its_own_display_and_color() {
    let got = report_styled(
        "#h { display: none; color: rgb(7, 8, 9) } #h span { display: inline-block; color: rgb(10, 11, 12) }",
        "<div id=h><span id=k>t</span></div>",
        "var h = getComputedStyle(document.getElementById('h'));\
         var k = getComputedStyle(document.getElementById('k'));\
         document.getElementById('out').textContent = h.display + '|' + h.color + '|' + k.display + '|' + k.color;",
    );
    let parts: Vec<&str> = got.split('|').collect();
    assert_eq!(parts[0], "none", "{got:?}");
    assert!(!parts[1].is_empty(), "hidden node has no color: {got:?}");
    assert_eq!(parts[2], "inline-block", "{got:?}");
    assert!(
        !parts[3].is_empty(),
        "node inside the hidden subtree has no color: {got:?}"
    );
    assert_ne!(
        parts[1], parts[3],
        "the hidden child reads its parent's color: {got:?}"
    );
}

#[test]
fn an_unknown_property_on_a_resolved_element_is_empty() {
    let got = report_styled(
        "#x { color: rgb(1, 2, 3) }",
        "<div id=x>x</div>",
        "var c = getComputedStyle(document.getElementById('x'));\
         document.getElementById('out').textContent = '[' + c.getPropertyValue('no-such-property') + '][' + c.noSuchThing + ']';",
    );
    assert_eq!(got, "[][]");
}

#[test]
fn inline_style_still_wins_over_a_stylesheet_rule() {
    let got = report_styled(
        "#i { color: rgb(1, 2, 3); margin-top: 9px }",
        "<div id=i style='color: red; margin-top: 2px'>x</div>",
        "var c = getComputedStyle(document.getElementById('i'));\
         document.getElementById('out').textContent = c.color + '|' + c.marginTop;",
    );
    assert_eq!(got, "red|2px");
}

#[test]
fn a_detached_element_keeps_the_initial_display() {
    let got = report(
        "var d = getComputedStyle(document.createElement('div')), s = getComputedStyle(document.createElement('span'));\
         document.getElementById('out').textContent = d.display + '|' + s.display + '|' + s.visibility;",
    );
    assert_eq!(got, "block|inline|visible");
}

/// The shell's real order: `build_page` parses the page and starts its scripts without a style pass,
/// so the stylist is still unflushed and only the inline style and the initial display/visibility
/// answer.
fn run_unresolved(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn report_unresolved(body: &str, script: &str) -> String {
    let (doc, errs) = run_unresolved(&format!(
        "<!doctype html><style>#x {{ color: rgb(1, 2, 3) }}</style><body>{body}<i id=out></i><script>{script}</script>"
    ));
    assert!(errs.is_empty(), "{errs:?}");
    out(&doc)
}

#[test]
fn first_run_without_a_style_pass_keeps_the_initial_display() {
    let got = report_unresolved(
        "<div id=x>x</div><span id=s>y</span>",
        "var x = getComputedStyle(document.getElementById('x')), s = getComputedStyle(document.getElementById('s'));\
         document.getElementById('out').textContent = x.display + '|' + s.display;",
    );
    assert_eq!(got, "block|inline");
}
