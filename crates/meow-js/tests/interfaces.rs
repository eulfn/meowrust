//! The interface globals a site feature-detects: mozilla.org's bundle dies on its first line with
//! `Element is not defined`, and every wrapper's prototype chain is already built on
//! `Node`/`Element`/`HTMLElement` — the classes were simply never exported. Window-free.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::Js;

fn page(html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some("http://example.test/".to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, Some("http://example.test/"));
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn the_interface_globals_are_the_prototypes_the_wrappers_use() {
    let (doc, _js) = page(
        r#"<div id=box><span id=it>hi</span></div><p id=o></p><script>
          var out = [];
          var div = document.getElementById('box');
          var t = document.getElementById('it').firstChild;
          out.push(typeof Node, typeof Element, typeof HTMLElement, typeof Text);
          out.push(div instanceof Element, div instanceof Node, div instanceof HTMLElement);
          out.push(t instanceof Node, t instanceof Element, t instanceof Text);
          out.push(document.body instanceof Element, document.documentElement instanceof Node);
          out.push(Object.getPrototypeOf(div) === HTMLElement.prototype);
          out.push(Object.getPrototypeOf(HTMLElement.prototype) === Element.prototype);
          out.push(Object.getPrototypeOf(Element.prototype) === Node.prototype);
          Element.prototype.marker = 7;
          out.push(div.marker, document.createElement('b').marker);
          out.push(new Event('x') instanceof Event);
          document.getElementById('o').textContent = out.join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "function|function|function|function|true|true|true|true|false|true|true|true|true|true|true|7|7|true"
    );
}

/// A page cannot forge a handle: the exported constructors refuse even a valid node id, so a wrapper
/// never bypasses the cache (identity and listener maps stay one per node).
#[test]
fn a_page_cannot_forge_a_valid_node_handle() {
    let (doc, _js) = page(
        r#"<p id=o></p><script>
          var seen = [];
          try { new Element(document.body._id); } catch (e) { seen.push(e.name); }
          try { new Node(1); } catch (e) { seen.push(e.name); }
          try { new Text(document.body.firstChild); } catch (e) { seen.push(e.name); }
          try { new HTMLElement(document.body._id); } catch (e) { seen.push(e.name); }
          document.getElementById('o').textContent = seen.join(',');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "TypeError,TypeError,TypeError,TypeError",
        "a forged valid node id must be refused, not wrapped"
    );
}

/// The exported constructors take an internal node handle, which a page cannot forge: a made-up one is
/// a catchable error, never a crash, and the page goes on to finish its script.
#[test]
fn a_page_made_wrapper_fails_catchably() {
    let (doc, _js) = page(
        r#"<p id=o></p><script>
          var seen = [];
          try { new Element().tagName; } catch (e) { seen.push(e.name); }
          try { new Node().textContent; } catch (e) { seen.push(e.name); }
          try { new Text(999999).data = 'x'; } catch (e) { seen.push(e.name); }
          document.getElementById('o').textContent = 'alive:' + seen.length;
        </script>"#,
    );
    assert_eq!(text(&doc, "o"), "alive:3");
}
