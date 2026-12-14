//! DOM mutators (alpha item 8): `toggleAttribute`, `replaceChildren`, `insertAdjacentElement`,
//! `insertAdjacentText`, `contains`, `hasChildNodes`, `getRootNode` and `isConnected` were missing,
//! so a re-render or a delegated event handler threw on the first call.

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

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().unwrap().text_content()
}

#[test]
fn toggle_attribute_sets_clears_and_obeys_force() {
    let (doc, errs) = run(r#"<title>t</title><div id=host><b>m</b></div><script>
        var host = document.getElementById('host'), out = [];
        out.push(host.toggleAttribute('hidden'), host.hasAttribute('hidden'));
        out.push(host.toggleAttribute('hidden'), host.hasAttribute('hidden'));
        out.push(host.toggleAttribute('hidden', true), host.hasAttribute('hidden'));
        out.push(host.toggleAttribute('hidden', true), host.hasAttribute('hidden'));
        document.title = out.join('|');
      </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "true|true|false|false|true|true|true|true");
}

#[test]
fn replace_children_leaves_exactly_the_new_nodes() {
    let (doc, errs) = run(
        r#"<title>t</title><div id=parent><i id=old>old</i></div><script>
        var parent = document.getElementById('parent');
        parent.replaceChildren(document.createElement('b'), 'mid', document.createElement('i'));
        var out = [String(parent.childNodes.length)];
        out.push(parent.childNodes.map(function (k) { return String(k.nodeType); }).join(','));
        out.push(parent.childNodes.map(function (k) { return k.textContent; }).join(','));
        out.push(String(document.getElementById('old')));
        document.title = out.join('|');
      </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "3|1,3,1|,mid,|null");
}

#[test]
fn insert_adjacent_element_and_text_follow_the_position_table() {
    let (doc, errs) = run(
        r#"<title>t</title><div id=texts><b>x</b></div><div id=box><b id=m>m</b></div><script>
        var box = document.getElementById('box'), out = [];
        var u = document.createElement('u'), f = document.createElement('s');
        var l = document.createElement('em'), t = document.createElement('q');
        out.push(box.insertAdjacentElement('beforebegin', u) === u, box.previousSibling === u);
        out.push(box.insertAdjacentElement('afterbegin', f) === f, box.firstChild === f);
        out.push(box.insertAdjacentElement('beforeend', l) === l, box.lastChild === l);
        out.push(box.insertAdjacentElement('afterend', t) === t, box.nextSibling === t);
        var lonely = document.createElement('div');
        out.push(String(lonely.insertAdjacentElement('beforebegin', document.createElement('p'))));
        out.push(String(lonely.insertAdjacentElement('afterend', document.createElement('p'))));
        out.push(String(lonely.parentNode), String(lonely.childNodes.length));
        var texts = document.getElementById('texts');
        texts.insertAdjacentText('afterbegin', 'A');
        texts.insertAdjacentText('beforeend', 'Z');
        texts.insertAdjacentText('beforebegin', 'B');
        texts.insertAdjacentText('afterend', 'E');
        out.push(texts.textContent, texts.previousSibling.textContent, texts.nextSibling.textContent);
        out.push(texts.firstChild.textContent, texts.lastChild.textContent);
        document.title = out.join('|');
      </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "true|true|true|true|true|true|true|true|null|null|null|0|AxZ|B|E|A|Z"
    );
}

#[test]
fn contains_and_has_child_nodes_walk_the_tree() {
    let (doc, errs) = run(
        r#"<title>t</title><div id=tree><span id=child><em id=grand>x</em></span><b id=sibling>s</b></div><script>
        var tree = document.getElementById('tree'), child = document.getElementById('child');
        var grand = document.getElementById('grand'), sibling = document.getElementById('sibling');
        var tn = document.createTextNode('x'), out = [];
        out.push(tree.contains(grand), tree.contains(sibling), tree.contains(tree), child.contains(tree));
        out.push(tn.contains(tn), tn.contains(tree));
        out.push(tree.hasChildNodes());
        child.removeChild(grand);
        out.push(child.hasChildNodes(), tree.contains(grand));
        document.title = out.join('|');
      </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "true|true|true|false|true|false|true|false|false"
    );
}

#[test]
fn root_node_and_connected_agree_for_parsed_and_detached() {
    let (doc, errs) = run(r#"<title>t</title><div id=tree><span>x</span></div><script>
        var tree = document.getElementById('tree'), detached = document.createElement('div');
        document.title = [String(tree.getRootNode() === document), String(tree.isConnected),
                          String(detached.getRootNode() === detached), String(detached.isConnected)].join('|');
      </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "true|true|true|false");
}
