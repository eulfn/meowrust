//! `window.isSecureContext` (alpha item 8): the trustworthy-origin gate a page puts in front of its
//! crypto, clipboard and service-worker code. Window-free: `build_page` runs the page's scripts.

use meow_shell::build_page;

/// What `window.isSecureContext` answers for a document at `url`, read out of the page the way a page
/// reads it.
fn answer(url: &str) -> String {
    let html = "<!doctype html><p id=o></p><script>\
                document.getElementById('o').textContent = String(window.isSecureContext);\
                </script>";
    let doc = build_page(html, url, None);
    let n = doc.get_element_by_id("o").expect("the output paragraph");
    doc.get_node(n).expect("a node").text_content()
}

#[test]
fn is_secure_context_follows_the_document_url() {
    assert_eq!(answer("https://example.com/"), "true", "https is secure");
    assert_eq!(answer("http://example.com/"), "false", "plain http is not");
    assert_eq!(
        answer("http://localhost:8080/"),
        "true",
        "localhost is potentially trustworthy"
    );
    assert_eq!(
        answer("http://127.0.0.1/"),
        "true",
        "the loopback address is potentially trustworthy"
    );
    assert_eq!(
        answer("http://[::1]:8080/"),
        "true",
        "the IPv6 loopback is potentially trustworthy"
    );
    assert_eq!(answer("file:///tmp/x.html"), "true", "file is secure");
}
