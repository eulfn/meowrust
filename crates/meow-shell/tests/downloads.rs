//! Top-level downloads over loopback, with a temp HOME: the response goes to disk, and the page
//! reports where it went. Window-free; no compositor involved.

use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use meow_shell::nav::Navigator;

fn temp_home() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let home = std::env::temp_dir().join(format!("meow-download-home-{nanos}"));
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// Serves one response and returns its URL. `extra` carries Content-Type/Disposition headers.
fn serve(extra: &str, body: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/report.pdf", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 200 OK\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        use std::io::{Read, Write};
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    url
}

#[test]
fn a_pdf_is_saved_to_the_temp_home_and_replaced_with_a_status_page() {
    let home = temp_home();
    let url = serve(
        "Content-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"notes.pdf\"\r\n",
        "%PDF-1.7 body",
    );
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));
    let page = nav.enter(&url);

    assert!(!page.failed, "{}", page.html);
    let saved = home.join("Downloads").join("notes.pdf");
    assert!(page.html.contains("downloaded to"));
    assert!(page.html.contains(&saved.to_string_lossy().into_owned()));
    assert_eq!(std::fs::read(&saved).unwrap(), b"%PDF-1.7 body");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_repeat_download_gets_a_numbered_name_and_never_overwrites() {
    let home = temp_home();
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));
    for body in ["first", "second"] {
        let url = serve("Content-Type: application/octet-stream\r\n", body);
        let page = nav.enter(&url);
        assert!(!page.failed, "{}", page.html);
    }
    let dir = home.join("Downloads");
    assert_eq!(std::fs::read(dir.join("report.pdf")).unwrap(), b"first");
    assert_eq!(
        std::fs::read(dir.join("report (1).pdf")).unwrap(),
        b"second"
    );
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn html_is_still_rendered_and_attachment_wins_over_the_type() {
    let home = temp_home();
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));

    let html_url = serve(
        "Content-Type: text/html; charset=utf-8\r\n",
        "<h1>hello</h1>",
    );
    let page = nav.enter(&html_url);
    assert!(!page.failed && page.html.contains("hello"));
    assert!(!home.join("Downloads").join("report.pdf").exists());

    let attached = serve(
        "Content-Type: text/html\r\nContent-Disposition: attachment; filename=\"x.html\"\r\n",
        "<h1>hello</h1>",
    );
    let page = nav.enter(&attached);
    assert!(!page.failed && page.html.contains("downloaded to"));
    assert_eq!(
        std::fs::read(home.join("Downloads").join("x.html")).unwrap(),
        b"<h1>hello</h1>"
    );
    std::fs::remove_dir_all(&home).unwrap();
}
