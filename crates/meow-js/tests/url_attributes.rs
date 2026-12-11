//! `currentScript.src`, `link.href`, `img.src` and `document.scripts`: the URL-valued members a
//! loader reads back (the survey's `endsWith of undefined` on docs.rs and `record_pageview` on man7).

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

#[test]
fn url_valued_members_are_strings_a_loader_can_call_methods_on() {
    let (doc, errs) = run(r#"<link id=l rel=stylesheet href="/static/main.css">
        <img id=i src="https://img.example/a.png"><a id=a href="x.html">a</a><div id=d></div>
        <script>
          var out = [];
          out.push(document.getElementById('l').href.endsWith('/static/main.css'));
          out.push(document.getElementById('i').src);
          out.push(document.getElementById('a').href.endsWith('x.html'));
          out.push(document.getElementById('d').src, document.getElementById('d').href);
          out.push(document.createElement('img').src === '');
          out.push(document.scripts.length, document.scripts[0] === document.currentScript);
          document.title = out.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "true|https://img.example/a.png|true|||true|1|true"
    );
}
