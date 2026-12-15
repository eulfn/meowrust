//! `document.importNode`: the turbo/htmx pattern — parse fetched markup with `DOMParser`, import one
//! node into this document, then insert it. Window-free.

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
fn an_imported_fragment_copies_its_children() {
    let (doc, _js) = page(
        r#"<p id=o></p><script>
          var frag = document.createDocumentFragment();
          frag.appendChild(document.createComment('x'));
          var p = document.createElement('p');
          p.textContent = 'a';
          frag.appendChild(p);
          var copy = document.importNode(frag, true);
          document.getElementById('o').textContent = [
            copy === null ? 'null' : copy.nodeType,
            String(copy.childNodes.length),
            String(copy.childNodes[0].nodeType),
            copy.childNodes[1].textContent,
          ].join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "11|2|8|a",
        "a fragment imported as null or without its children"
    );
}

#[test]
fn an_imported_fragment_is_a_detached_copy_in_this_document() {
    let (doc, _js) = page(
        r#"<p id=o></p><div id=host></div><script>
          var out = [];
          var parsed = new DOMParser().parseFromString(
            '<div id=card class=c><p id=title>hello</p></div>', 'text/html');
          var source = parsed.body.firstElementChild;
          var copy = document.importNode(source, true);
          out.push(copy !== source, copy.tagName, copy.id, copy.className,
                   copy.ownerDocument === document, copy.parentNode === null,
                   source.parentNode === parsed.body, source.parentNode.tagName,
                   source.childNodes.length, copy.textContent,
                   copy.querySelector('#title').textContent);
          var flat = document.importNode(source, false);
          out.push(flat.childNodes.length, flat.tagName);
          var t = document.importNode(document.createTextNode('word'), true);
          out.push(t.nodeType, t.data, t.ownerDocument === document);
          try { document.importNode(document); out.push('ran'); } catch (e) { out.push(e.name); }
          document.getElementById('host').appendChild(copy);
          out.push(document.getElementById('title').textContent, copy.parentNode.id);
          // A hostile import: markup with a script, imported and inserted, must not run.
          var armed = new DOMParser().parseFromString(
            '<div id=s><script>window.ran = 1<\/script></div>', 'text/html');
          var risky = document.importNode(armed.body.firstElementChild, true);
          document.getElementById('host').appendChild(risky);
          out.push(typeof window.ran, risky.querySelector('script') !== null);
          document.getElementById('o').textContent = out.join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "true|DIV|card|c|true|true|true|DIV|1|hello|hello|0|DIV|3|word|true|TypeError|hello|host|undefined|true"
    );
}
