//! `document.characterSet` and `document.contentType`: the encoding the response declared and the MIME
//! type the shell decided, which a page reads to pick a parser or a charset. Loopback only.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use meow_shell::nav::{Download, Navigator};

/// Serves one response with `content_type` and `body`, and hands back the page the navigator fetched.
fn page_from(content_type: &str, body: &str) -> meow_shell::nav::Page {
    page_with_headers(content_type, "", body)
}

/// [`page_from`] with lines the caller wants in the response head — `Last-Modified` among them.
fn page_with_headers(content_type: &str, headers: &str, body: &str) -> meow_shell::nav::Page {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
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
        page.charset,
        Some(&page.content_type),
        page.last_modified.as_deref(),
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

/// `document.characterSet` names the encoding the bytes were decoded with, not the header's
/// spelling: `latin1` is a label for windows-1252, and an unknown label leaves the body to the
/// fallback that decoded it.
#[test]
fn the_document_names_the_encoding_it_was_decoded_with() {
    let page = page_from("text/html; charset=latin1", BODY);
    assert_eq!(
        meta(&page),
        "windows-1252|text/html",
        "a latin1 label was reported raw instead of the encoding it names"
    );

    let page = page_from("text/html; charset=evil", BODY);
    assert_eq!(
        meta(&page),
        "UTF-8|text/html",
        "an unknown label was reported although the body was decoded as UTF-8"
    );
}

/// A BOM and a served `<meta>` decide the encoding when the transport named none, and the document
/// names what they decided rather than the header it never had.
#[test]
fn a_bom_and_a_meta_name_the_encoding_they_decoded_with() {
    let page = page_from("text/html", &format!("\u{feff}{BODY}"));
    assert_eq!(meta(&page), "UTF-8|text/html", "a BOM names UTF-8");

    let dir = std::env::temp_dir().join(format!("meow-document-meta-bom-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page_file = dir.join("latin2.html");
    let mut bytes = b"<meta charset=\"iso-8859-2\">".to_vec();
    bytes.extend_from_slice(BODY.as_bytes());
    std::fs::write(&page_file, bytes).unwrap();

    let mut nav = Navigator::new(".".into());
    let page = nav.enter(&page_file.to_string_lossy());
    assert!(!page.failed, "{}", page.html);
    assert_eq!(
        meta(&page),
        "ISO-8859-2|text/html",
        "a file's own <meta> named UTF-8 although the body was decoded as ISO-8859-2"
    );

    let _ = std::fs::remove_dir_all(&dir);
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

/// What a page's own script read for `document.lastModified`, and whether its own engine could parse
/// that string as a date: `<the string>|<true|false>`.
const LAST_MODIFIED_BODY: &str = "<!doctype html><title>t</title>\
    <script>document.title = String(document.lastModified) + '|' +\
      String(new Date(String(document.lastModified)).getTime() > 0);</script>";

/// The response's `Last-Modified` is the document's, verbatim — a page that prints "last updated"
/// reads the server's own words, not a date this browser invented.
#[test]
fn the_document_reads_the_responses_last_modified_verbatim() {
    let page = page_with_headers(
        "text/html",
        "Last-Modified: Tue, 15 Dec 2026 06:33:30 GMT\r\n",
        LAST_MODIFIED_BODY,
    );
    assert_eq!(
        meta(&page),
        "Tue, 15 Dec 2026 06:33:30 GMT|true",
        "the header is the document's lastModified"
    );
}

/// A response that names no `Last-Modified` still answers a date, and the page's own `new Date` can
/// parse it: the standard's answer is the time the document was made.
#[test]
fn a_response_without_the_header_answers_a_date() {
    let page = page_from("text/html", LAST_MODIFIED_BODY);
    let read = meta(&page);
    let (last_modified, parsed) = read.split_once('|').expect("the script wrote both halves");
    assert!(
        last_modified.ends_with(" GMT") && last_modified.len() > 20,
        "not a date: {last_modified:?}"
    );
    assert_eq!(parsed, "true", "the page could not parse it: {read}");
}

/// A document with no response behind it — built by hand, as the start page and the help page are —
/// answers a date too, and never `undefined`.
#[test]
fn a_document_with_no_response_answers_a_date() {
    let doc = meow_shell::build_document(LAST_MODIFIED_BODY, "http://example.test/page.html", None);
    let read = doc
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    let (last_modified, parsed) = read.split_once('|').expect("the script wrote both halves");
    assert!(
        !last_modified.is_empty() && last_modified.ends_with(" GMT"),
        "not a date: {last_modified:?}"
    );
    assert_eq!(
        parsed, "true",
        "a hand-built document could not parse it: {read}"
    );
}
