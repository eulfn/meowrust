//! D101: the ParentNode/ChildNode members and `matches`/`closest` that pages call (F013's "not a function").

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
fn prepend_append_before_after_replace_and_remove() {
    let (doc, errs) = run(
        r#"<div id=a><i id=m>m</i></div><p id=gone>x</p><b id=old>o</b>
        <script>
          var a = document.getElementById('a');
          var m = document.getElementById('m');
          a.prepend('1', document.createElement('u'));
          a.append('9');
          m.before('<');
          m.after('>');
          document.getElementById('old').replaceWith('new', '!');
          document.getElementById('gone').remove();
          document.getElementById('detached');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "a"), "1<m>9");
    assert!(doc.get_element_by_id("gone").is_none());
    assert!(doc.get_element_by_id("old").is_none());
    assert!(doc.query_selector("body").unwrap().is_some());
}

#[test]
fn matches_and_closest() {
    let (doc, errs) = run(
        r#"<div id=o class=x><p id=p><span id=s>t</span></p></div><i id=out></i>
        <script>
          var s = document.getElementById('s');
          var r = [
            s.matches('span'), s.matches('#o span'), s.matches('p'),
            s.closest('p').id, s.closest('.x').id, s.closest('table') === null,
          ];
          document.getElementById('out').textContent = r.join(',');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "true,true,false,p,o,true");
}

/// `Node.cloneNode`: a shallow element clone is the tag and every attribute on a detached node, a deep
/// one adds the children in document order and reads back the same `innerHTML`, a text clone copies
/// its data, and appending the clone moves only the clone.
#[test]
fn clone_node_copies_markup_attributes_and_stays_detached() {
    let (doc, errs) = run(
        r#"<div id=row class="k" data-n="1" style="color:red"><b id=one>one</b><i>two</i></div>
        <p id=t>hello</p><p id=out></p>
        <script>
          var row = document.getElementById('row');
          var deep = row.cloneNode(true);
          var shallow = row.cloneNode(false);
          var textNode = document.getElementById('t').firstChild;
          var text = textNode.cloneNode(true);
          var r = [
            deep !== row, deep.parentNode === null, deep.innerHTML === row.innerHTML,
            deep.className, deep.dataset.n, deep.style.color,
            shallow.childNodes.length, text.data,
            text !== textNode,
            document.cloneNode(true) === null,
          ];
          var host = document.createElement('section');
          host.appendChild(deep);
          deep.firstChild.textContent = 'changed';
          r.push(row.children.length, row.textContent, host.childNodes.length);
          document.getElementById('out').textContent = r.join(',');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "true,true,true,k,1,red,0,hello,true,true,2,onetwo,1"
    );
    assert_eq!(text(&doc, "row"), "onetwo");
}

/// A `<script>` a page makes by cloning never runs, as one parsed from `innerHTML` never runs: the
/// page's own parsed script is the only one that did.
#[test]
fn a_cloned_script_never_runs() {
    let (doc, errs) = run(
        r#"<script id=s>window.ran = (window.ran || 0) + 1;</script><p id=out></p>
        <script>
          var s = document.getElementById('s');
          var c = s.cloneNode(true);
          document.body.appendChild(c);
          document.getElementById('out').textContent =
            String(window.ran) + ',' + String(c.textContent);
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "1,window.ran = (window.ran || 0) + 1;");
}

/// D220: `document.forms` and a form's `elements` are the lists a library walks to find its forms and
/// controls; without them the page threw on the first read and lost the rest of its script.
#[test]
fn document_forms_and_a_forms_elements() {
    let (doc, errs) = run(r#"<form id=f name=f action="/a">
          <input name=q id=qi value=1>
          <select name=s><option>o</option></select>
          <textarea name=t></textarea>
          <button name=b>go</button>
        </form>
        <form name=second><input name=z></form>
        <input name=outside>
        <p id=out></p>
        <script>
          var r = [];
          var forms = document.forms;
          r.push(forms.length, forms[0].id);
          r.push(forms.namedItem("second") === forms[1]);
          r.push(forms.namedItem("f") === forms[0]);
          r.push(String(forms.namedItem("nope")));
          var f = forms[0];
          r.push(f.elements.length);
          r.push(f.elements[1].tagName);
          r.push(f.elements.namedItem("q").value);
          r.push(String(f.elements.namedItem("outside")));
          r.push([...document.forms].length);
          var late = document.createElement("form");
          late.setAttribute("name", "late");
          document.body.insertBefore(late, document.getElementById("out"));
          r.push(document.forms.length);
          document.getElementById("out").textContent = r.join(",");
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "2,f,true,true,null,4,SELECT,1,null,2,3");
}
