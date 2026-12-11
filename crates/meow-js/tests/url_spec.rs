//! U8: two deviations of `URL` from the spec that pages notice: a relative input with no base is an error, and
//! a `searchParams` object already held follows `url.search`.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let url = "https://a.example/dir/page.html";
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

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_relative_url_without_a_base_throws_a_type_error_and_a_held_search_params_follows_search() {
    let (doc, errs) = run(r#"<i id=o></i><script>
        var out = [];
        try { new URL('rel/path'); out.push('no throw'); } catch (e) { out.push(e instanceof TypeError); }
        out.push(new URL('rel', 'https://b.example/x/').href);
        var u = new URL('https://b.example/?a=1');
        var sp = u.searchParams;
        u.search = '?b=2';
        out.push(sp.get('b') + ':' + sp.get('a'));
        try { u.href = 'rel'; out.push('no throw'); } catch (e) { out.push(e instanceof TypeError); }
        document.getElementById('o').textContent = out.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "true,https://b.example/x/rel,2:null,true");
}
