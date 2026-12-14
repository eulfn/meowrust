//! `window.Image`, the preloader constructor older pages open with, and `document.images`, the
//! collection those pages count: both are read here as a page's script would.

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

/// The constructor makes a detached `<img>` through the document's `createElement`, takes the
/// optional width/height, and resolves `src` exactly like a created element. `document.images` is the
/// parsed pictures plus one appended during the script, and the detached preload is not in it.
#[test]
fn image_constructor_and_the_images_collection_behave_like_a_browser() {
    let (doc, errs) = run(r#"<!doctype html><title>images</title><body>
        <img id=a src=a.png><img id=b src=b.png>
        <p id=out></p>
        <script>
          var out = document.getElementById('out');
          var preload = new Image();
          var sized = new Image(10, 20);
          var created = document.createElement('img');
          preload.src = '/next.png';
          created.src = '/next.png';
          var first = document.images.length;
          sized.id = 'sized';
          document.body.appendChild(sized);
          out.textContent = [
            preload.tagName,
            preload.parentNode === null,
            preload.src,
            created.src,
            sized.width,
            sized.height,
            first,
            document.images.length,
            document.images.indexOf(preload),
            document.images[2].id,
          ].join(',');
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "IMG,true,http://example.com/next.png,http://example.com/next.png,10,20,2,3,-1,sized",
        "detached constructor, resolved src, width/height, and the snapshot collection"
    );
}
