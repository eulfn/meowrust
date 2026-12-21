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
