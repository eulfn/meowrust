//! D100: `customElements` (F013: "customElements is not defined" killed `example.com`'s inline script).

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn define_upgrades_existing_and_later_elements_and_resolves_when_defined() {
    let (doc, errs) = run(r#"<x-a id=a></x-a><i id=out></i>
        <script>
          var log = [];
          customElements.whenDefined('x-a').then(function (c) { log.push('when:' + (c === XA)); });
          class XA extends HTMLElement {
            connectedCallback() { this.setAttribute('data-up', 'yes'); }
            hello() { return 'hi'; }
          }
          log.push(String(customElements.get('x-a')));
          customElements.define('x-a', XA);
          log.push(customElements.get('x-a') === XA);
          var a = document.getElementById('a');
          log.push(a.getAttribute('data-up') + ':' + a.hello());
          var made = document.createElement('x-a');
          log.push(made.hello());
          var bad = [];
          try { customElements.define('x-a', XA); } catch (e) { bad.push('dup'); }
          try { customElements.define('nodash', XA); } catch (e) { bad.push('name'); }
          log.push(bad.join('+'));
          Promise.resolve().then(function () {
            document.getElementById('out').textContent = log.join(',');
          });
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "undefined,true,yes:hi,hi,dup+name,when:true"
    );
}

#[test]
fn a_name_with_a_dot_upgrades_only_its_own_elements() {
    // C1: the name went into querySelectorAll as written, so `x-a.b` meant "x-a with class b" and upgraded
    // the wrong element (or none).
    let (doc, errs) = run(
        r#"<x-a id=a></x-a><x-b id=b></x-b><x-a.b id=ab></x-a.b><x-a id=c class=b></x-a>
        <i id=out></i>
        <script>
          class Dotted extends HTMLElement { who() { return 'dotted'; } }
          customElements.define('x-a.b', Dotted);
          var seen = ['a', 'b', 'ab', 'c'].map(function (id) {
            return typeof document.getElementById(id).who === 'function' ? id : '-';
          });
          document.getElementById('out').textContent = seen.join('');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "--ab-");
}

#[test]
fn invalid_names_still_throw_a_syntax_error() {
    let (doc, errs) = run(r#"<i id=out></i>
        <script>
          class C extends HTMLElement {}
          var names = ['nodash', 'X-upper', 'x-a:b', 'x-a b', 'x-a[b]', '1-a', ''];
          var kinds = names.map(function (n) {
            try { customElements.define(n, C); return 'ok'; } catch (e) { return e.name; }
          });
          document.getElementById('out').textContent = kinds.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "SyntaxError,SyntaxError,SyntaxError,SyntaxError,SyntaxError,SyntaxError,SyntaxError"
    );
}
