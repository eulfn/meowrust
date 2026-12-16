//! The viewport globals a responsive page measures: `innerWidth`/`innerHeight` in CSS pixels,
//! `devicePixelRatio`, and `document.scrollingElement`. Each read asks the document's own viewport, so
//! a resize or a generated document's default is what the page sees.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const PROBE: &str = r#"<p id=o></p><script>
  var ok = [
    typeof innerWidth, innerWidth, typeof innerHeight, innerHeight,
    typeof devicePixelRatio, devicePixelRatio,
    document.scrollingElement === document.documentElement,
    typeof self.innerWidth, self.innerWidth,
  ];
  document.title = ok.join('|');
</script>"#;

fn run_with(size: (u32, u32), zoom: f32) -> (BaseDocument, Vec<String>) {
    let mut doc = HtmlDocument::from_html(
        PROBE,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    {
        let mut viewport = doc.viewport_mut();
        viewport.window_size = size;
        viewport.zoom = zoom;
    }
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().unwrap().text_content()
}

#[test]
fn the_viewport_globals_read_the_documents_own_viewport() {
    let (doc, errs) = run_with((800, 600), 1.0);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "number|800|number|600|number|1|true|number|800"
    );

    // The size is in CSS pixels: a zoomed viewport divides by the scale, and that same scale is `dpr`.
    let (doc, errs) = run_with((800, 600), 2.0);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "number|400|number|300|number|2|true|number|400"
    );

    // A document with no window of its own reports its default viewport, not the last one used.
    let (doc, errs) = run_with((0, 0), 1.0);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "number|0|number|0|number|1|true|number|0");
}
