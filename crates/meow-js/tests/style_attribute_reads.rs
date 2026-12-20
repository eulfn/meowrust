//! `el.style` reads follow a later write to the `style` attribute. The style object remembered the
//! declarations it first parsed, so after `setAttribute('style', …)`, `removeAttribute('style')` or
//! `toggleAttribute('style')` it kept answering with the old values, while the page itself showed the
//! new ones.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(script: &str) -> (BaseDocument, Vec<String>) {
    let html = format!(
        r#"<!doctype html><body><div id=box style="color: red"></div><p id=out></p><script>
        var box = document.getElementById('box');
        var out = [];
        {script}
        document.getElementById('out').textContent = out.join('|');
        </script></body>"#
    );
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(&html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn out(doc: &BaseDocument) -> String {
    let n = doc.get_element_by_id("out").expect("out");
    doc.get_node(n).unwrap().text_content()
}

/// [`run`] under a `Content-Security-Policy`, with a `#box` that authored no `style` attribute.
fn run_policed(script: &str, policy: &str) -> (BaseDocument, Vec<String>) {
    let html = format!(
        r#"<!doctype html><body><div id=box></div><p id=out></p><script>
        var box = document.getElementById('box');
        var out = [];
        {script}
        document.getElementById('out').textContent = out.join('|');
        </script></body>"#
    );
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(&html, config).into_inner();
    let policy = meow_net::ScriptPolicy::parse(policy);
    let (_js, errs) = meow_js::start_with_policy(&mut doc, None, Some(&policy));
    (doc, errs)
}

/// A fragment a page inserts is inline CSS like the parse path's markup, so the engine drops a
/// `style=` attribute inside it at the write — the attribute never exists, not even for the rest of
/// the same task — and the rest of the markup still lands. `innerHTML`, the `outerHTML` setter,
/// `insertAdjacentHTML` and `document.write` all insert through that one fragment parse.
#[test]
fn an_inserted_fragment_drops_its_style_attribute_under_a_refusing_policy() {
    for (policy, style) in [
        ("style-src 'none'", "null"),
        ("style-src 'unsafe-inline'", "width:123px"),
    ] {
        let (doc, errs) = run_policed(
            "box.innerHTML = '<div id=k style=\"width:123px\" data-x=\"1\">x</div>';\
             var k = document.getElementById('k');\
             out.push(String(k.getAttribute('style')), k.getAttribute('data-x'), box.children.length);",
            policy,
        );
        assert!(errs.is_empty(), "{policy}: {errs:?}");
        assert_eq!(out(&doc), format!("{style}|1|1"), "{policy}");
    }
}

/// The same rule for the other three routes into that parse: `insertAdjacentHTML`, the `outerHTML`
/// setter and `document.write`. Each leaves its `style=` attribute out under a refusing policy and
/// keeps its `data-` attribute.
#[test]
fn every_markup_route_drops_its_style_attribute_under_a_refusing_policy() {
    let (doc, errs) = run_policed(
        "box.insertAdjacentHTML('afterend', '<p id=a style=\"width:1px\" data-x=\"1\">a</p>');\
         var t = document.createElement('p');\
         t.id = 'b'; t.setAttribute('data-x', '2');\
         box.appendChild(t);\
         t.outerHTML = '<p id=c style=\"width:1px\" data-x=\"3\">c</p>';\
         document.write('<p id=w style=\"width:1px\" data-x=\"4\">w</p>');\
         for (var id of ['a', 'c', 'w']) {\
           var n = document.getElementById(id);\
           out.push(String(n.getAttribute('style')), n.getAttribute('data-x'));\
         }",
        "style-src 'none'",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "null|1|null|3|null|4");
}

#[test]
fn a_style_attribute_write_replaces_what_style_reads() {
    let (doc, errs) = run("out.push(box.style.color);
         box.setAttribute('style', 'width: 10px');
         out.push(box.style.color, box.style.width, box.style.cssText);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red||10px|width: 10px");
}

#[test]
fn removing_the_style_attribute_empties_what_style_reads() {
    let (doc, errs) = run("out.push(box.style.color);
         box.removeAttribute('style');
         out.push(box.style.color, box.style.cssText);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red||");
}

#[test]
fn toggling_the_style_attribute_off_empties_what_style_reads() {
    let (doc, errs) = run("out.push(box.style.color);
         box.toggleAttribute('style');
         out.push(box.style.color);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red|");
}

/// A property written through the style object is still read back after the attribute write that
/// came before it: the reset only drops what the attribute replaced.
#[test]
fn a_style_property_written_after_the_attribute_reads_back() {
    let (doc, errs) = run("out.push(box.style.color);
         box.setAttribute('style', 'width: 10px');
         box.style.height = '5px';
         out.push(box.style.width, box.style.height);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red|10px|5px");
}

/// A whole `style` block written after load — the attribute, or `style.cssText` — is inline CSS, so
/// `style-src-attr` (falling back to `style-src`, then `default-src`) drops it the way the parser
/// drops an authored `style=` at load.
#[test]
fn a_whole_style_write_under_a_policy_that_refuses_it_changes_nothing() {
    let script = "box.setAttribute('style', 'width: 10px');
        box.setAttribute('title', 't');
        out.push(box.style.width, box.style.cssText, box.getAttribute('title'));
        box.style.cssText = 'height: 4px';
        out.push(box.style.height, box.style.cssText);";
    let (doc, errs) = run_policed(script, "style-src-attr 'none'");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "||t||");

    let (doc, errs) = run_policed(script, "style-src-attr 'unsafe-inline'");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "10px|width: 10px|t|4px|height: 4px");
}

/// One property written through the style object is CSSOM, not the declaration block: a browser does
/// not police it, and neither does this build — only a whole-block write is judged.
#[test]
fn a_style_property_write_is_not_held_to_the_attribute_policy() {
    let (doc, errs) = run_policed(
        "box.style.width = '7px'; out.push(box.style.width);",
        "style-src-attr 'none'",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "7px");
}
