//! `document.characterSet` and `document.contentType`: the encoding the response declared and the MIME
//! type the shell decided, which a page reads to pick a parser or a charset. Loopback only.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use meow_shell::nav::{Download, Navigator};

/// Serves one response with `content_type` and `body`, and hands back the page the navigator fetched.
fn page_from(content_type: &str, body: &str) -> meow_shell::nav::Page {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let server = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    let mut nav = Navigator::new(".".into());
    let url = url::Url::parse(&format!("http://127.0.0.1:{port}/page.html")).unwrap();
    let page = nav.go(url, Download::Allow);
    server.join().unwrap();
    assert!(!page.failed, "{}", page.html);
    page
}

/// What the page's own script read for `document.characterSet` and `document.contentType`.
fn meta(page: &meow_shell::nav::Page) -> String {
    let doc = meow_shell::build_page_with_referrer(
        &page.html,
        &page.target,
        None,
        page.script_policy.as_ref(),
        None,
        meow_shell::new_window_name(),
        page.charset.as_deref(),
        Some(&page.content_type),
    );
    doc.find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default()
}

const BODY: &str = "<!doctype html><title>t</title>\
    <script>try { document.characterSet = 'evil'; document.contentType = 'evil'; } catch (e) {}\
    document.title = document.characterSet + '|' + document.contentType;</script>";

#[test]
fn the_document_names_its_encoding_and_type() {
    let page = page_from("text/html; charset=iso-8859-2", BODY);
    assert_eq!(meta(&page), "ISO-8859-2|text/html");

    let page = page_from("text/html", BODY);
    assert_eq!(meta(&page), "UTF-8|text/html", "no charset named");
}

/// A file has no `Content-Type`: its name decides the type, as it decides the view, and it names no
/// charset. A page cannot write either value — they are the response's, not the script's.
#[test]
fn a_file_reports_the_type_its_name_stands_for() {
    let dir = std::env::temp_dir().join(format!("meow-document-meta-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let notes = dir.join("notes.txt");
    std::fs::write(&notes, "plain text").unwrap();
    let page_file = dir.join("page.html");
    std::fs::write(&page_file, BODY).unwrap();

    let mut nav = Navigator::new(".".into());
    let text = nav.enter(&notes.to_string_lossy());
    assert!(!text.failed, "{}", text.html);
    assert_eq!(text.content_type, "text/plain", "a text file's own type");

    let mut nav = Navigator::new(".".into());
    let page = nav.enter(&page_file.to_string_lossy());
    assert!(!page.failed, "{}", page.html);
    assert_eq!(meta(&page), "UTF-8|text/html", "a file names no charset");

    let _ = std::fs::remove_dir_all(&dir);
}
