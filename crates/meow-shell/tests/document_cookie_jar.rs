//! The shell hands `document.cookie` the network crate's jar: a page built the way the window builds
//! one writes into the jar its own requests use, and reads back what is there.

fn text(page: &meow_shell::page::PageDoc, id: &str) -> String {
    let node = page.get_element_by_id(id).expect("element");
    page.get_node(node).expect("node").text_content()
}

#[test]
fn a_shell_page_reads_and_writes_the_network_jar() {
    meow_shell::store::use_cookie_jar();
    let url = "http://127.0.0.1:9/shell-jar/page.html";
    let page = meow_shell::build_page(
        r#"<p id="o">waiting</p><script>
          document.cookie = "shell_jar=1; Path=/shell-jar";
          document.getElementById("o").textContent = document.cookie;
        </script>"#,
        url,
        None,
    );
    assert_eq!(text(&page, "o"), "shell_jar=1");
    assert_eq!(meow_net::document_cookie(url), "shell_jar=1");
}

/// RFC 6265bis 5.6: a `Secure` cookie received over an insecure channel is ignored whole. A page's write
/// is its own document's, so an http page's `Secure` write files nothing — the same host's https page
/// then reads none of it — while the https page's own write is filed and read back.
#[test]
fn a_secure_write_on_an_http_page_files_nothing_and_on_https_files_it() {
    meow_shell::store::use_cookie_jar();
    let http = "http://cookie-secure.test/secure/page.html";
    let https = "https://cookie-secure.test/secure/page.html";
    let html = r#"<script>document.cookie = "sec_jar=1; Secure; Path=/secure";</script>"#;
    let _http_page = meow_shell::build_page(html, http, None);
    assert_eq!(
        meow_net::document_cookie(https),
        "",
        "an http page's Secure write was filed"
    );
    let _https_page = meow_shell::build_page(html, https, None);
    assert_eq!(meow_net::document_cookie(https), "sec_jar=1");
}
