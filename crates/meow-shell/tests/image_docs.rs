//! Opening an image or a text file directly: the page this browser shows for it, over loopback and
//! from a file. Window-free: the assertions are on the HTML the navigator hands to the document.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use meow_shell::nav::Navigator;

/// A 1x1 PNG. These tests never decode it: the image page points Blitz at the URL and the body stays
/// opaque bytes, so what is under test is the page this browser generates, not the decoder.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\
\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\nIDATx\x9cc\x00\x01\x00\x00\x05\x00\x01\r\n-\
\xb4\x00\x00\x00\x00IEND\xaeB`\x82";

/// Serves one response and returns the URL of `path` on it.
fn serve(path: &str, content_type: &'static str, body: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}{path}", listener.local_addr().unwrap());
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    url
}

/// A file of this test's own, so nothing is written into the fixture directory.
fn file(tag: &str, name: &str, body: &[u8]) -> String {
    let dir = std::env::temp_dir().join(format!("meow-image-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), body).unwrap();
    format!("file://{}", dir.join(name).display())
}

#[test]
fn a_png_response_becomes_an_image_page() {
    let url = serve("/photo.png", "image/png", PNG);
    let mut nav = Navigator::new(PathBuf::from("/"));
    let page = nav.enter(&url);
    assert!(!page.failed, "{}", page.html);
    assert!(
        page.html.contains(&format!("<img src=\"{url}\"")),
        "{}",
        page.html
    );
    assert!(
        page.html.contains("<title>photo.png</title>"),
        "{}",
        page.html
    );
    assert!(page.html.contains("background:#3b3b3b"), "{}", page.html);
    assert!(page.html.contains("align-items:center"), "{}", page.html);
    assert!(
        page.html.contains("justify-content:center"),
        "{}",
        page.html
    );
    assert!(
        !page.html.contains("IHDR"),
        "the body was decoded into the page: {}",
        page.html
    );
    assert_eq!(nav.current().unwrap().as_str(), url);
}

#[test]
fn a_text_response_becomes_a_pre() {
    let url = serve(
        "/note.txt",
        "text/plain; charset=utf-8",
        "café <b>x</b>\n".as_bytes(),
    );
    let mut nav = Navigator::new(PathBuf::from("/"));
    let page = nav.enter(&url);
    assert!(!page.failed, "{}", page.html);
    assert!(
        page.html.contains("<title>note.txt</title>"),
        "{}",
        page.html
    );
    assert!(page.html.contains("<pre"), "{}", page.html);
    assert!(
        page.html.contains("café &lt;b&gt;x&lt;/b&gt;"),
        "the text is not the decoded body, escaped: {}",
        page.html
    );
    assert!(!page.html.contains("<b>x</b>"), "{}", page.html);
}

#[test]
fn a_page_named_png_is_still_parsed_as_a_page() {
    // The Content-Type outranks the name: a header that says HTML wins over a .png URL.
    let url = serve("/photo.png", "text/html; charset=utf-8", b"<h1>hello</h1>");
    let mut nav = Navigator::new(PathBuf::from("/"));
    let page = nav.enter(&url);
    assert!(!page.failed, "{}", page.html);
    assert_eq!(page.html, "<h1>hello</h1>");
}

#[test]
fn a_png_file_becomes_an_image_page() {
    let url = file("png", "dot.png", PNG);
    let mut nav = Navigator::new(PathBuf::from("/"));
    let page = nav.enter(&url);
    assert!(!page.failed, "{}", page.html);
    assert!(
        page.html.contains(&format!("<img src=\"{url}\"")),
        "{}",
        page.html
    );
    assert!(
        page.html.contains("<title>dot.png</title>"),
        "{}",
        page.html
    );
    assert!(page.html.contains("background:#3b3b3b"), "{}", page.html);
}

#[test]
fn a_text_file_becomes_a_pre() {
    let url = file("txt", "note.txt", b"plain text, no markup\n");
    let mut nav = Navigator::new(PathBuf::from("/"));
    let page = nav.enter(&url);
    assert!(!page.failed, "{}", page.html);
    assert!(
        page.html.contains("<title>note.txt</title>"),
        "{}",
        page.html
    );
    assert!(
        page.html.contains("<pre") && page.html.contains("plain text, no markup"),
        "{}",
        page.html
    );
}
