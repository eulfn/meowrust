//! The window's own identity: `parent`, `top`, `opener`, `frameElement`, `closed` and `length`. This
//! build has no frames, so every window is a top-level one that nothing opened.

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

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().expect("title").text_content()
}

#[test]
fn a_window_is_its_own_parent_and_top_and_nothing_opened_it() {
    let (doc, errs) = run(r#"<!doctype html><title>x</title><body><script>
          document.title = [
            window.parent === window, top === window, window.top === self, parent === self,
            opener === null, frameElement === null, closed === false, length === 0,
          ].join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "true,true,true,true,true,true,true,true");
}

/// The frame-busting check every older page runs (`if (top !== self) top.location = ...`) finds it is
/// already the top window, and does not navigate.
#[test]
fn the_frame_busting_check_finds_the_top_window() {
    let (doc, errs) = run(r#"<!doctype html><title>x</title><body><script>
          document.title = (window.top !== window.self) ? "framed" : "top";
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "top");
}

/// A strict-mode page that clears `window.opener`, as a link opener does for safety, replaces it
/// rather than throwing.
#[test]
fn a_strict_page_may_assign_opener() {
    let (doc, errs) = run(r#"<!doctype html><title>x</title><body><script>
          "use strict";
          window.opener = null;
          window.length = 3;
          document.title = String(window.opener) + "," + window.length;
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "null,3");
}
