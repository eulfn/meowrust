//! P2-15: the prelude APIs that did not do what their comments said: `<body onload>`, `new URL('bad')`
//! throwing a `TypeError`, `new Headers()`, style reads, and a `__proto__` storage key.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let url = "https://prelude.example/";
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(url));
    (doc, errs)
}

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().unwrap().text_content()
}

#[test]
fn body_onload_fires() {
    let (doc, errs) = run("<body onload=\"document.title='loaded'\"><p>x</p></body>");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "loaded");
}

#[test]
fn a_bad_url_is_a_type_error() {
    let (doc, errs) = run(r#"<p id=p></p><script>
        var r = [];
        try { new URL('http://'); } catch (e) { r.push(e instanceof TypeError, e.name); }
        document.title = r.join('|');
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "true|TypeError");
}

#[test]
fn headers_can_be_built_and_changed_by_a_page() {
    let (doc, errs) = run(r#"<p></p><script>
        var r = [];
        var empty = new Headers();
        r.push(empty.has('a'));
        var h = new Headers({ 'X-A': '1' });
        h.append('x-a', '2');
        h.set('Y', 'z');
        r.push(h.get('x-a'), h.get('y'));
        h.delete('y');
        r.push(h.has('y'));
        r.push(new Headers([['k', 'v']]).get('K'), new Headers(h).get('x-a'));
        document.title = r.join('|');
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "false|1, 2|z|false|v|1, 2");
}

#[test]
fn style_reads_back_what_was_set() {
    let (doc, errs) = run(r#"<div id=d style="color: red"></div><script>
        var s = document.getElementById('d').style, r = [];
        r.push(s.color);
        s.backgroundColor = 'blue';
        r.push(s.backgroundColor, s.getPropertyValue('background-color'));
        s.setProperty('margin-top', '3px');
        r.push(s.marginTop, s.cssText.includes('margin-top'));
        s.cssText = 'width: 5px';
        r.push(s.width, s.color === '');
        document.title = r.join('|');
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "red|blue|blue|3px|true|5px|true");
}

#[test]
fn a_proto_key_survives_the_storage_snapshot() {
    let dir = std::env::temp_dir().join(format!("meow-js-p2-15-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    meow_js::set_storage_dir(Some(dir.clone()));
    let (_doc, errs) = run("<script>localStorage.setItem('__proto__', 'kept');</script>");
    assert!(errs.is_empty(), "{errs:?}");
    let (doc, errs) =
        run("<script>document.title = String(localStorage.getItem('__proto__'));</script>");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "kept");
    let _ = std::fs::remove_dir_all(&dir);
}
