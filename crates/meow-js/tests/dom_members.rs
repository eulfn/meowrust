//! D101: the ParentNode/ChildNode members and `matches`/`closest` that pages call (F013's "not a function").

use std::time::Duration;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

/// What a hostile page costs in wall time is a machine-speed bet against the shipped 2 s script and
/// 5 s page budgets, and on a loaded laptop it loses: the interrupt cuts the page before it can
/// assert. The budgets themselves are proven where they live (`budgets.rs`); the tests below prove
/// the tree cannot grow, so the heavy page runs under both test seams.
const PROBE_BUDGET: Duration = Duration::from_secs(60);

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

/// `outerHTML` reads the node's own markup: an element's attributes in the serializer's order and its
/// children, which parses back to the same tree, and a text node's escaped text.
#[test]
fn outer_html_reads_the_markup_and_escapes_a_text_node() {
    let (doc, errs) = run(
        r#"<div id=src class="a" data-x="1"><p>x</p></div><p id=t>a &amp; b</p><p id=out></p>
        <script>
          var src = document.getElementById('src');
          var markup = src.outerHTML;
          var host = document.createElement('div');
          host.innerHTML = markup;
          var copy = host.firstChild;
          var r = [
            markup,
            copy !== null && copy.outerHTML === markup,
            copy.innerHTML === src.innerHTML,
            copy.getAttribute('class'),
            document.getElementById('t').firstChild.outerHTML,
          ];
          document.getElementById('out').textContent = r.join('|');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "<div id=\"src\" class=\"a\" data-x=\"1\"><p>x</p></div>|true|true|a|a &amp; b",
        "outerHTML's own markup (and its reparse) or a text node's escaped text"
    );
}

/// Setting `outerHTML` parses the markup through the detached `innerHTML` path: its children take the
/// element's place in order, a `<script>` in it never runs, and a detached element is left alone.
#[test]
fn setting_outer_html_replaces_the_element_and_never_runs_a_script() {
    let (doc, errs) = run(
        r#"<div id=host><i id=x>old</i><u id=after>a</u></div><p id=out></p>
        <script>
          var host = document.getElementById('host');
          document.getElementById('x').outerHTML =
            '<b id=y>y</b><script>window.ran = 1;<\/script>';
          var detached = document.createElement('div');
          detached.outerHTML = '<b>z</b>';
          var r = [
            document.getElementById('x') === null,
            host.childNodes.map(function (n) { return n.id || n.tagName; }).join(','),
            document.getElementById('y').textContent,
            String(window.ran),
            detached.tagName, detached.parentNode === null, detached.childNodes.length,
          ];
          document.getElementById('out').textContent = r.join('|');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "true|y,SCRIPT,after|y|undefined|DIV|true|0",
        "outerHTML must swap the element for the parsed children, run no script, and no-op without a parent"
    );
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

/// `document.createElementNS`: an SVG subtree built from script is found by a selector, keeps its
/// attributes and children through `innerHTML`, a foreign namespace or an empty name is refused exactly
/// as `createElement('')` is, and `createElement` still builds the HTML element with its lowercased name.
#[test]
fn create_element_ns_builds_an_svg_subtree_and_refuses_another_namespace() {
    let (doc, errs) = run(r#"<div id=out></div><p id=report></p><script>
          var ns = 'http://www.w3.org/2000/svg';
          var svg = document.createElementNS(ns, 'svg');
          var first = document.createElementNS(ns, 'path');
          var second = document.createElementNS(ns, 'path');
          first.setAttribute('d', 'M0 0');
          second.setAttribute('d', 'M1 1');
          svg.appendChild(first);
          svg.appendChild(second);
          document.getElementById('out').appendChild(svg);
          var r = [
            document.querySelectorAll('svg path').length,
            document.querySelector('svg path').getAttribute('d'),
          ];
          // The refusal has to be the one `createElement('')` already raises: whatever that is, the two
          // namespace refusals are compared against it rather than restated here.
          function refusal(f) {
            try { f(); return 'no throw'; } catch (e) { return (e && e.name) + ': ' + (e && e.message); }
          }
          r.push(refusal(function () { document.createElement(''); }));
          r.push(refusal(function () { document.createElementNS('urn:other', 'x'); }));
          r.push(refusal(function () { document.createElementNS(ns, ''); }));
          var div = document.createElement('DIV');
          r.push(div.tagName);
          var html = document.getElementById('out').innerHTML;
          r.push(String(html.indexOf('d="M0 0"') >= 0), String(html.indexOf('d="M1 1"') >= 0));
          document.getElementById('report').textContent = r.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    let report = text(&doc, "report");
    let parts: Vec<&str> = report.split('|').collect();
    assert_eq!(parts.len(), 8, "the report: {report}");
    assert_eq!(&parts[..2], ["2", "M0 0"], "the SVG subtree: {report}");
    assert_ne!(
        parts[2], "no throw",
        "createElement('') stopped refusing: {report}"
    );
    assert_eq!(
        parts[3], parts[2],
        "a foreign namespace is refused differently from a bad tag name: {report}"
    );
    assert_eq!(
        parts[4], parts[2],
        "an empty name in the SVG namespace is refused differently: {report}"
    );
    assert_eq!(&parts[5..], ["DIV", "true", "true"], "the report: {report}");
    assert!(
        doc.query_selector("#out svg path").unwrap().is_some(),
        "the built subtree is not in the tree"
    );
}

/// Older widgets read a container's collections, not only the document's. Both are scoped to the
/// element's subtree, in tree order, never the element itself, `'*'` is every descendant element,
/// and a read after a script's change sees the new tree.
#[test]
fn element_collections_are_scoped_in_tree_order() {
    let (doc, errs) = run(r#"<!doctype html><title>collections</title><body>
        <div id=c><a id=a1 class=x>1</a><a id=a2 class="x y">2</a>
          <div id=d><a id=a3>3</a></div></div>
        <p id=out></p>
        <script>
          var c = document.getElementById('c');
          var ids = function (list) {
            var out = [];
            for (var i = 0; i < list.length; i += 1) out.push(list[i].id);
            return out.join(',');
          };
          var first = [
            ids(c.getElementsByTagName('a')),
            ids(c.getElementsByClassName('x')),
            ids(c.getElementsByTagName('*')),
            ids(c.getElementsByTagName('div')),
            c.getElementsByTagName('table').length,
            c.getElementsByClassName('none').length,
            c.getElementsByTagName('a').item(1).id,
          ].join('|');
          var added = document.createElement('a');
          added.id = 'a4';
          added.className = 'x';
          c.appendChild(added);
          var after = ids(c.getElementsByTagName('a'));
          added.remove();
          document.getElementById('out').textContent =
            first + '|' + after + '|' + ids(c.getElementsByTagName('a'));
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "a1,a2,a3|a1,a2|a1,a2,d,a3|d|0|0|a2|a1,a2,a3,a4|a1,a2,a3"
    );
}

/// `hasAttributes` is `getAttributeNames()` non-empty, and it follows a script's own writes.
#[test]
fn has_attributes_answers_whether_any_attribute_is_set() {
    let (doc, errs) = run(r#"<!doctype html><title>attrs</title><body>
        <div></div><div class=x></div><p id=out></p>
        <script>
          var divs = document.querySelectorAll('div');
          var bare = divs[0];
          var seen = [bare.hasAttributes(), divs[1].hasAttributes()];
          bare.setAttribute('data-a', '1');
          seen.push(bare.hasAttributes(), bare.getAttributeNames().length);
          bare.removeAttribute('data-a');
          seen.push(bare.hasAttributes());
          document.getElementById('out').textContent = seen.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "false,true,true,1,false");
}

/// A page cannot grow the tree through a collection or read one past its own nodes: the walk gives
/// back exactly what the page built, in order, and repeated reads leave the document the same size.
#[test]
fn a_page_cannot_make_a_collection_build_nodes() {
    let (doc, errs) = meow_js::with_page_budget(PROBE_BUDGET, || {
        meow_js::with_script_budget(PROBE_BUDGET, || {
            run(r#"<!doctype html><title>many</title><body>
        <div id=c></div><p id=out></p>
        <script>
          var c = document.getElementById('c');
          for (var i = 0; i < 5000; i += 1) {
            var s = document.createElement('span');
            s.id = 's' + i;
            c.appendChild(s);
          }
          var all = document.getElementsByTagName('*').length;
          var seen = 0;
          for (var k = 0; k < 100; k += 1) seen += c.getElementsByTagName('*').length;
          document.getElementById('out').textContent = [
            c.getElementsByTagName('span').length,
            seen / 100,
            all === document.getElementsByTagName('*').length,
          ].join(',');
        </script>"#)
        })
    });
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "5000,5000,true");
}

/// `Node.isSameNode` is node identity, not equality: a handle read twice is the same node, while a
/// clone, an ancestor, a child, a text node and a detached twin from `DOMParser` are not — the twin
/// is an `isEqualNode` match all the same. A null, undefined or other non-node argument answers
/// false, as `isEqualNode` does, and the call never throws. `document` is a plain object rather than
/// a `Node` wrapper, so it answers the same comparison for itself, and a `querySelectorAll` entry is
/// the same wrapper as the element it names.
#[test]
fn is_same_node_is_identity_not_equality() {
    let (doc, errs) = run(r#"<div id=twin class=x><b id=kid>k</b>t</div><p id=out></p>
        <script>
          var twin = document.getElementById('twin');
          var again = document.getElementById('twin');
          var clone = twin.cloneNode(true);
          var parsed = new DOMParser().parseFromString(
            '<div id="twin" class="x"><b id="kid">k</b>t</div>', 'text/html');
          var other = parsed.getElementById('twin');
          var quiet = true;
          try {
            [twin.isSameNode(null), twin.isSameNode(undefined), twin.isSameNode({}),
              twin.isSameNode(7), twin.isSameNode('twin'), twin.isSameNode(document),
              document.isSameNode(document), document.isSameNode(twin),
              document.isSameNode(other), document.isSameNode(null),
              document.isSameNode({})];
          } catch (e) {
            quiet = false;
          }
          var r = [
            twin.isSameNode(twin), twin.isSameNode(again), twin.isSameNode(clone),
            twin.isSameNode(twin.parentNode), twin.isSameNode(document.getElementById('kid')),
            twin.isSameNode(twin.lastChild),
            twin.isSameNode(null), twin.isSameNode(undefined), twin.isSameNode({}),
            twin.isSameNode(document),
            twin.isSameNode(other), other.isEqualNode(twin), quiet,
            document.isSameNode(document), document.isSameNode(twin),
            document.isSameNode(other), document.isSameNode(null),
            document.isSameNode({}),
            twin.isSameNode(document.querySelectorAll('#twin')[0]),
          ];
          document.getElementById('out').textContent = r.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "true,true,false,false,false,false,false,false,false,false,false,true,true,true,false,false,false,false,true",
        "isSameNode must be identity: a re-read or list entry is same, a clone/ancestor/child/text node/DOMParser twin is not, the document answers for itself, and no argument throws"
    );
}
