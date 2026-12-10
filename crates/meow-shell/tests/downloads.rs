//! Top-level downloads over loopback, with a temp HOME: the response goes to disk, and the page
//! reports where it went. Window-free; no compositor involved.

use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use blitz_dom::Document;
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

// --- S11/S12: who may start a download, what history does with one, and how long a name may be ---

const PAGE: &str = "<!doctype html><html><head><title>page</title></head><body>\
                    <p>page</p></body></html>";
const DESKTOP: &[u8] = b"[Desktop Entry]\nExec=x\n";
const HTML_HEADERS: &str = "Content-Type: text/html; charset=utf-8\r\n";
const DESKTOP_HEADERS: &str = "Content-Type: application/octet-stream\r\n\
                               Content-Disposition: attachment; filename=\"run.desktop\"\r\n";

/// Answers every request on one loopback port from `routes` (`path`, extra headers, body) and 404s
/// anything else. The thread lives until the test process exits, so one site can serve a page and
/// then the attachment it links to.
fn serve_site(routes: Vec<(&'static str, String, &'static [u8])>) -> String {
    use std::io::{Read, Write};
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let response = match routes.iter().find(|(route, _, _)| *route == path) {
                Some((_, extra, body)) => reply("200 OK", extra, body),
                None => reply("404 Not Found", "", b""),
            };
            let _ = stream.write_all(&response);
        }
    });
    base
}

fn reply(status: &str, extra: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn click(doc: &mut meow_shell::page::PageDoc, selector: &str) {
    let id = doc.query_selector(selector).unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(blitz_traits::events::UiEvent::untimed(
        blitz_traits::events::UiEventData::PointerDown(event.clone()),
    ));
    doc.handle_ui_event(blitz_traits::events::UiEvent::untimed(
        blitz_traits::events::UiEventData::PointerUp(event),
    ));
}

/// S11: a page's script asking to navigate to an attachment must not write a file. The shell cannot
/// tell a script's request from a click on a link (both reach Blitz's navigation provider), so this
/// is the request a script produces, followed the way the shell follows one.
#[test]
fn a_script_navigation_does_not_download() {
    let home = temp_home();
    let base = serve_site(vec![
        ("/page", HTML_HEADERS.to_owned(), PAGE.as_bytes()),
        ("/run.desktop", DESKTOP_HEADERS.to_owned(), DESKTOP),
    ]);
    let html = format!(
        "<!doctype html><html><head><title>page</title></head><body>\
         <button id=\"go\" onclick=\"location.href = '{base}/run.desktop'\">go</button></body></html>"
    );
    let mut doc = meow_shell::build_page(&html, &format!("{base}/page"), None);
    let links = meow_shell::interact::LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (320, 200);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);

    click(&mut doc, "#go");
    let request = links.take_last().expect("the script asked to navigate");

    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));
    let page = nav.go(request.url);

    let saved = home.join("Downloads").join("run.desktop");
    assert!(
        !saved.exists(),
        "a script started a download: {}",
        saved.display()
    );
    assert!(
        page.html.contains("script") && page.html.contains("/run.desktop"),
        "the page must say a script asked for a file, and name it: {}",
        page.html
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// S11: a download is not a history entry, so Back, Forward and Reload never fetch the attachment
/// again (the reviewer's probe saved `run (1).desktop`, `run (2).desktop`).
#[test]
fn a_download_is_not_a_history_entry() {
    let home = temp_home();
    let base = serve_site(vec![
        ("/one", HTML_HEADERS.to_owned(), PAGE.as_bytes()),
        ("/two", HTML_HEADERS.to_owned(), PAGE.as_bytes()),
        ("/run.desktop", DESKTOP_HEADERS.to_owned(), DESKTOP),
    ]);
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));
    assert!(!nav.enter(&format!("{base}/one")).failed);
    assert!(!nav.enter(&format!("{base}/two")).failed);
    let downloaded = nav.enter(&format!("{base}/run.desktop"));
    assert!(!downloaded.failed, "{}", downloaded.html);
    assert!(home.join("Downloads").join("run.desktop").exists());

    // Back reaches the page before it, forward and reload come back to the same page: the
    // attachment is never asked for again.
    assert!(!nav.back().expect("the second page").failed);
    assert!(!nav.forward().expect("back to the second page").failed);
    assert!(!nav.reload().expect("the second page again").failed);
    let _ = nav.back();

    let files: Vec<_> = std::fs::read_dir(home.join("Downloads")).unwrap().collect();
    assert_eq!(
        files.len(),
        1,
        "a history move fetched the attachment again"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// S12: a 300-character name used to fail with ENAMETOOLONG ("The download could not be saved.").
#[test]
fn a_long_file_name_is_saved_truncated_with_its_extension() {
    let home = temp_home();
    let long = format!("{}.desktop", "n".repeat(290));
    let headers = format!(
        "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{long}\"\r\n"
    );
    let base = serve_site(vec![("/run.desktop", headers, DESKTOP)]);
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));

    let page = nav.enter(&format!("{base}/run.desktop"));

    assert!(!page.failed, "the download failed: {}", page.html);
    let names: Vec<String> = std::fs::read_dir(home.join("Downloads"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(
        names[0].len() <= 200,
        "{} is {} bytes",
        names[0],
        names[0].len()
    );
    assert!(names[0].ends_with(".desktop"), "{}", names[0]);
    let _ = std::fs::remove_dir_all(&home);
}
