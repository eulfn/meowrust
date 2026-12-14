//! Alpha item 7, script side: the form IDL attributes a page branches on — an `input`'s `type`,
//! the constraint members, and a `form`'s submission fields — reflected from their attributes with
//! the HTML defaults, and `undefined` on another tag, where a browser has no such property. A write
//! on such a tag stores an ordinary own property, as a browser does, so a custom element can keep
//! state it assigns in `connectedCallback`.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const URL: &str = "http://example.com/dir/";

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        base_url: Some(URL.to_owned()),
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(URL));
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn form_and_input_idl_attributes_reflect_their_attributes() {
    let (doc, errs) = run(r#"<!doctype html><title>reflect</title><body>
        <input id=cb type=checkbox name=n placeholder=p required>
        <input id=plain>
        <form id=f method=POST enctype=text/plain action=/go novalidate></form>
        <form id=bare></form>
        <div id=d action=/no></div>
        <button id=btn>go</button><x-y id=xy></x-y>
        <p id=in></p><p id=def></p><p id=form></p><p id=bare></p><p id=other></p><p id=set></p>
        <p id=exp></p>
        <script>
          var out = function (id) { return document.getElementById(id); };
          var cb = document.getElementById('cb');
          var plain = document.getElementById('plain');
          var f = document.getElementById('f');
          var bare = document.getElementById('bare');
          var d = document.getElementById('d');
          out('in').textContent = [cb.type, cb.name, cb.placeholder, cb.required, cb.multiple,
            cb.min, cb.max, cb.step, cb.pattern].join(',');
          out('def').textContent = plain.type;
          out('form').textContent = [f.method, f.enctype, f.action, f.noValidate].join(',');
          out('bare').textContent = [bare.method, bare.enctype, bare.action, bare.target].join(',');
          out('other').textContent = [String(d.action), String(d.type), String(d.method),
            String(d.required)].join(',');
          cb.required = false;
          cb.name = 'renamed';
          d.action = '/set';
          out('set').textContent = [cb.required, cb.hasAttribute('required'), cb.name,
            d.getAttribute('action'), String(d.action)].join(',');
          document.getElementById('btn').name = 'b';
          customElements.define('x-y', class extends HTMLElement {
            connectedCallback() { this.type = 'k'; }
          });
          out('exp').textContent = [String(document.getElementById('btn').name),
            String(document.getElementById('xy').type)].join(',');
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "in"),
        "checkbox,n,p,true,false,,,,",
        "an input's type, name, placeholder, required, multiple and constraint strings"
    );
    assert_eq!(
        text(&doc, "def"),
        "text",
        "a typeless input reads type=text"
    );
    assert_eq!(
        text(&doc, "form"),
        "post,text/plain,http://example.com/go,true",
        "a form's method, enctype, resolved action and noValidate"
    );
    assert_eq!(
        text(&doc, "bare"),
        "get,application/x-www-form-urlencoded,,",
        "a bare form's method, enctype, action and target defaults"
    );
    assert_eq!(
        text(&doc, "other"),
        "undefined,undefined,undefined,undefined",
        "another tag has no form or input property"
    );
    assert_eq!(
        text(&doc, "set"),
        "false,false,renamed,/no,/set",
        "a boolean setter removes its attribute, a string setter sets it, and a div keeps its write"
    );
    assert_eq!(
        text(&doc, "exp"),
        "b,k",
        "a button and a custom element keep the writes their unused IDL interfaces do not cover"
    );
}
