//! `document.createRange` and `Range`: rich-text editors, highlighters and frameworks that parse
//! markup with `createContextualFragment` build one, and `createRange` was undefined, so they threw.
//! Window-free, straight through `Js`.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

/// Run `body` against `markup` (which pushes strings onto `out`) and return what it pushed.
fn run(markup: &str, body: &str) -> Vec<String> {
    let html = format!(
        r#"{markup}<i id=o></i><script>
        var out = [];
        try {{ {body} }} catch (e) {{ out.push('threw ' + e); }}
        document.getElementById('o').textContent = out.join('\n');
        </script>"#
    );
    let mut doc: BaseDocument = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (_js, errs) = meow_js::start(&mut doc, None);
    assert!(errs.is_empty(), "{errs:?}");
    let n = doc.get_element_by_id("o").unwrap();
    doc.get_node(n)
        .unwrap()
        .text_content()
        .split('\n')
        .map(str::to_owned)
        .collect()
}

const P: &str = "<p id=p>Hello <b id=b>bold</b> world</p>";

#[test]
fn a_range_reads_the_text_between_its_boundaries() {
    let got = run(
        P,
        r#"
        var p = document.getElementById('p');
        var r = document.createRange();
        out.push(r.collapsed + ':' + (r instanceof Range));
        r.setStart(p.firstChild, 2);
        r.setEnd(p.lastChild, 3);
        out.push(r.toString());
        out.push(r.collapsed + ':' + (r.commonAncestorContainer === p));
        r.selectNodeContents(document.getElementById('b'));
        out.push(r.toString() + ':' + r.startOffset + ':' + r.endOffset);
        r.selectNode(document.getElementById('b'));
        out.push(r.startContainer === p ? 'p' : 'no', r.startOffset, r.endOffset);
        r.collapse(true);
        out.push(r.collapsed + ':' + r.toString().length);
    "#,
    );
    assert_eq!(
        got,
        [
            "true:true",
            "llo bold wo",
            "false:true",
            "bold:0:1",
            "p",
            "1",
            "2",
            "true:0"
        ]
    );
}

#[test]
fn a_contextual_fragment_parses_markup_into_nodes() {
    let got = run(
        P,
        r#"
        var f = document.createRange().createContextualFragment('<li>a</li><li>b</li>text');
        out.push(f.nodeType + ':' + f.childNodes.length + ':' + f.firstChild.tagName);
        var ul = document.createElement('ul');
        ul.appendChild(f);
        out.push(ul.innerHTML);
    "#,
    );
    assert_eq!(got, ["11:3:LI", "<li>a</li><li>b</li>text"]);
}

#[test]
fn delete_extract_and_clone_contents() {
    let got = run(
        "<p id=a>abcdef</p><p id=c>Hello <b>bold</b> world</p><p id=e>one <i>two</i> three</p>",
        r#"
        var a = document.getElementById('a');
        var r = document.createRange();
        r.setStart(a.firstChild, 1); r.setEnd(a.firstChild, 4);
        var cloned = r.cloneContents();
        out.push(cloned.textContent + ':' + a.textContent);
        r.deleteContents();
        out.push(a.textContent + ':' + r.collapsed);
        var c = document.getElementById('c');
        r.setStart(c.firstChild, 3); r.setEnd(c.lastChild, 2);
        var x = r.extractContents();
        out.push(x.textContent + '|' + c.textContent);
        var e = document.getElementById('e');
        r.selectNodeContents(e);
        out.push(r.cloneContents().childNodes.length + ':' + e.childNodes.length);
    "#,
    );
    assert_eq!(got, ["bcd:abcdef", "aef:true", "lo bold w|Helorld", "3:3"]);
}

#[test]
fn insert_and_surround() {
    let got = run(
        "<p id=a>abcdef</p><p id=s>wrap me now</p>",
        r#"
        var a = document.getElementById('a');
        var r = document.createRange();
        r.setStart(a.firstChild, 3); r.collapse(true);
        var mark = document.createElement('u'); mark.textContent = 'X';
        r.insertNode(mark);
        out.push(a.innerHTML + ':' + a.childNodes.length);
        var s = document.getElementById('s');
        r.setStart(s.firstChild, 5); r.setEnd(s.firstChild, 7);
        var em = document.createElement('em');
        r.surroundContents(em);
        out.push(s.innerHTML);
        var t = document.createTextNode('split here');
        s.appendChild(t);
        var rest = t.splitText(5);
        out.push(t.data + '|' + rest.data + '|' + (t.nextSibling === rest));
    "#,
    );
    assert_eq!(
        got,
        [
            "abc<u>X</u>def:3",
            "wrap <em>me</em> now",
            "split| here|true"
        ]
    );
}

#[test]
fn boundaries_compare_and_reject_bad_offsets() {
    let got = run(
        P,
        r#"
        var p = document.getElementById('p');
        var r = document.createRange();
        r.selectNodeContents(p);
        var s = document.createRange();
        s.selectNode(document.getElementById('b'));
        out.push(r.compareBoundaryPoints(Range.START_TO_START, s) + ',' + r.compareBoundaryPoints(Range.END_TO_END, s));
        out.push(r.comparePoint(p.firstChild, 1) + ',' + r.isPointInRange(p.firstChild, 1) + ',' + r.intersectsNode(document.getElementById('b')));
        var name = 'none';
        try { r.setStart(p.firstChild, 99); } catch (e) { name = e.name; }
        out.push(name);
        s.setEnd(p.firstChild, 0);
        out.push(s.collapsed + ':' + (s.startContainer === p.firstChild));
        var c = r.cloneRange();
        out.push((c !== r) + ':' + c.toString());
        out.push(typeof r.getBoundingClientRect().width + ':' + r.getClientRects().length);
    "#,
    );
    assert_eq!(
        got,
        [
            "-1,1",
            "0,true,true",
            "IndexSizeError",
            "true:true",
            "true:Hello bold world",
            "number:0"
        ]
    );
}
