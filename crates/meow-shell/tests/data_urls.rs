//! `data:` documents: a typed or clicked `data:` URL loads through the same decoder the sub-resource
//! path uses, with the media type picking the view, its own opaque origin and no store file. Window-free.

use std::path::PathBuf;

use meow_shell::nav::{Download, Navigator};
use url::Url;

/// A navigator with a throwaway cwd and downloads directory.
fn navigator() -> (Navigator, PathBuf) {
    let dir = temp_dir("nav");
    let downloads = dir.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    (Navigator::with_downloads(dir.clone(), downloads), dir)
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("meow-data-url-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The text of `#id` in `html`, built as a document at `url`.
fn read(html: &str, url: &str, id: &str) -> String {
    let doc = meow_shell::build_document(html, url, None);
    doc.get_element_by_id(id)
        .map(|node| doc.get_node(node).unwrap().text_content())
        .unwrap_or_default()
}

/// A page at `url` with its scripts run, plus its engine.
fn page_at(url: &str, html: &str) -> (blitz_dom::BaseDocument, meow_js::Js) {
    let mut doc = blitz_html::HtmlDocument::from_html(
        html,
        blitz_dom::DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..blitz_dom::DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = meow_js::start(&mut doc, Some(url));
    assert!(errors.is_empty(), "{errors:?}");
    (doc, js.expect("engine"))
}

/// A typed `data:text/html,…` is a document: the page is the decoded body, its URL stays the `data:`
/// URL (so a relative link resolves to nothing and an absolute one still works), and `#x` reads the
/// text the payload carried.
#[test]
fn a_typed_data_url_builds_a_page() {
    let (mut nav, dir) = navigator();
    let page = nav.enter("data:text/html,<p id=x>hi</p>");
    assert!(!page.failed, "{}", page.html);
    assert!(page.url.starts_with("data:text/html,"), "{}", page.url);
    assert_eq!(read(&page.html, &page.url, "x"), "hi");

    // F3: the document's base is the data: URL itself.
    let base = Url::parse(&page.url).unwrap();
    assert!(
        base.join("relative.html").is_err(),
        "a relative link resolved against a data: base"
    );
    assert_eq!(
        base.join("https://example.com/a").unwrap().as_str(),
        "https://example.com/a"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A page cannot send the tab to a `data:` page: a link click, a script's `location`, a
/// `target=_blank` open and a `<meta http-equiv=refresh>` all reach one funnel, and the page a hostile
/// page could build there is a spoof with nothing in the address bar but `data:…`. Only the address
/// bar, the startup target and a restored tab load one.
#[test]
fn a_page_started_data_navigation_is_refused() {
    let (mut nav, dir) = navigator();
    let url = Url::parse("data:text/html,<p id=y>clicked</p>").unwrap();
    let page = nav.go(url.clone(), Download::Allow);
    assert!(page.failed, "a link opened a data: page: {}", page.html);
    assert!(
        page.html.contains("cannot open a data: URL"),
        "{}",
        page.html
    );
    let page = nav.follow_refresh(url);
    assert!(page.failed, "a refresh opened a data: page: {}", page.html);
    assert!(
        page.html.contains("cannot open a data: URL"),
        "{}",
        page.html
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A `data:` document's origin is opaque: its `localStorage` lives in memory for that document, so a
/// second `data:` document (the same URL included) reads nothing, and no store file is written.
#[test]
fn a_data_documents_storage_is_in_memory_and_never_shared() {
    let store = temp_dir("store");
    meow_js::set_storage_dir(Some(store.clone()));
    let url = "data:text/html,<p>one</p>";
    let (_one, _js) = page_at(url, "<script>localStorage.setItem('k','v');</script>");
    let (doc, _js) = page_at(
        url,
        "<p id=o></p><script>document.getElementById('o').textContent = String(localStorage.getItem('k'));</script>",
    );
    let read_back = doc
        .get_element_by_id("o")
        .map(|node| doc.get_node(node).unwrap().text_content())
        .unwrap_or_default();
    let written: Vec<String> = std::fs::read_dir(&store)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    meow_js::set_storage_dir(None);
    std::fs::remove_dir_all(&store).unwrap();
    assert_eq!(read_back, "null", "one data: document read another's key");
    assert!(written.is_empty(), "a data: document wrote {written:?}");
}

/// A payload past the page body cap is refused with a named error page, not a truncated document.
#[test]
fn an_over_cap_data_payload_is_an_error_page() {
    let dir = temp_dir("cap");
    let downloads = dir.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let mut nav = Navigator::with_downloads_and_limit(dir.clone(), downloads, 16);
    let page = nav.enter(&format!("data:text/html,{}", "x".repeat(40)));
    assert!(page.url.starts_with("data:text/html,"), "{}", page.url);
    assert!(page.failed, "an over-cap payload was not refused");
    assert!(
        page.html.contains("larger than the 16 byte limit"),
        "{}",
        page.html
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A `javascript:` link is still refused with the unsupported-scheme error page.
#[test]
fn a_javascript_link_is_still_refused() {
    let (mut nav, dir) = navigator();
    let page = nav.go(Url::parse("javascript:alert(1)").unwrap(), Download::Allow);
    assert!(page.failed, "a javascript: link loaded");
    assert!(
        page.html.contains("unsupported link scheme javascript"),
        "{}",
        page.html
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
