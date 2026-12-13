//! Top-level downloads over loopback, with a temp HOME: the response goes to disk, and the page
//! reports where it went. Window-free; no compositor involved.

use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use blitz_dom::Document;
use meow_shell::nav::{Download, Navigator, Next};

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

/// Serves one response whose body is `len` bytes of `x`, written in 4 KiB chunks so the client reads
/// a stream rather than one write.
fn serve_streaming(extra: &'static str, len: usize) -> String {
    use std::io::{Read, Write};
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/blob.bin", listener.local_addr().unwrap());
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut request = [0u8; 2048];
        let _ = stream.read(&mut request);
        let head =
            format!("HTTP/1.1 200 OK\r\n{extra}Content-Length: {len}\r\nConnection: close\r\n\r\n");
        let _ = stream.write_all(head.as_bytes());
        let chunk = [b'x'; 4096];
        let mut left = len;
        while left > 0 {
            let n = left.min(chunk.len());
            let _ = stream.write_all(&chunk[..n]);
            left -= n;
        }
    });
    url
}

/// A body past the page cap — here a 16 KiB test limit against 64 KiB — still saves whole: the body
/// streams to the file instead of being refused as an oversized document.
#[test]
fn a_download_larger_than_the_limit_saves_whole() {
    let home = temp_home();
    let limit = 16 * 1024;
    let body = 64 * 1024;
    let url = serve_streaming(
        "Content-Type: application/octet-stream\r\n\
         Content-Disposition: attachment; filename=\"blob.bin\"\r\n",
        body,
    );
    let mut nav = Navigator::with_downloads_and_limit(".".into(), home.join("Downloads"), limit);

    let page = nav.enter(&url);

    assert!(!page.failed, "the download failed: {}", page.html);
    let saved = home.join("Downloads").join("blob.bin");
    let bytes = std::fs::read(&saved).expect("the saved file");
    assert_eq!(bytes.len(), body, "saved {} of {body} bytes", bytes.len());
    assert!(bytes.iter().all(|byte| *byte == b'x'));
    std::fs::remove_dir_all(&home).unwrap();
}

/// A write that fails part-way leaves no file: neither under the target's name nor under the
/// temporary one written beside it.
#[test]
fn a_short_write_leaves_no_target_file() {
    let home = temp_home();
    let dir = home.join("Downloads");
    let result = meow_nav::download::save_stream(&dir, "part.bin", |file| {
        use std::io::Write;
        file.write_all(b"half")?;
        // What a full disk's write_all gives back, after a partial write.
        Err(std::io::Error::from_raw_os_error(28))
    });
    assert!(result.is_err(), "a failed write reported success");
    assert!(files_in(&dir).is_empty(), "a file was left behind");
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

/// S11: a page's script asking to navigate to an attachment must not write a file. A script and a
/// click both reach Blitz's navigation provider, so the shell marks the navigation the script asked
/// for when the request is queued (`NavRequest::download`, S11/B2), and the request is followed the
/// way `main.rs` follows one.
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
    let page = nav.go(request.url, request.download);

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

/// The file names in a directory; empty when it was never created.
fn files_in(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// S11 (batch-4 blocker B2): a `<meta http-equiv="refresh">` is the page's navigation, not the
/// user's, so a refresh that lands on an attachment must not save it. It was followed through
/// `Navigator::go`, which asked the "a script asked for this" mark for the answer — and a refresh
/// sets no mark, so the save was allowed. `follow_refresh` is what `main.rs` calls now.
#[test]
fn a_meta_refresh_to_an_attachment_writes_no_file() {
    let home = temp_home();
    let base = serve_site(vec![
        ("/page", HTML_HEADERS.to_owned(), PAGE.as_bytes()),
        ("/run.desktop", DESKTOP_HEADERS.to_owned(), DESKTOP),
    ]);
    let page_url = format!("{base}/page");
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));
    nav.enter(&page_url);
    let doc = meow_shell::build_page(
        &format!("<meta http-equiv=refresh content=\"0;url={base}/run.desktop\">"),
        &page_url,
        None,
    );
    let refresh = meow_shell::page_refresh(&doc, &page_url).expect("refresh parsed");
    let page = nav.follow_refresh(refresh.url);
    assert!(
        page.html.contains("Download not started"),
        "the refresh page must name the file, not save it: {}",
        page.html
    );
    assert!(
        files_in(&home.join("Downloads")).is_empty(),
        "a meta refresh saved {:?}",
        files_in(&home.join("Downloads"))
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// S11 (batch-4 blocker B2): the "Download not started" page used to be recorded under the
/// attachment's URL, so Reload, Back and Forward fetched the attachment again with
/// `Download::Allow` and saved it — each pass another `run (N).desktop`. It is not a history entry
/// now, and the request that gets it there carries its own `Download::Refuse`.
#[test]
fn a_refused_script_download_is_not_saved_by_reload_back_or_forward() {
    let home = temp_home();
    let base = serve_site(vec![
        ("/page", HTML_HEADERS.to_owned(), PAGE.as_bytes()),
        ("/run.desktop", DESKTOP_HEADERS.to_owned(), DESKTOP),
    ]);
    let page_url = format!("{base}/page");
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));
    nav.enter(&page_url);
    let html = format!(
        "<!doctype html><html><head><title>page</title></head><body>\
         <button id=\"go\" onclick=\"location.href = '{base}/run.desktop'\">go</button></body></html>"
    );
    let mut doc = meow_shell::build_page(&html, &page_url, None);
    let links = meow_shell::interact::LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (320, 200);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    click(&mut doc, "#go");
    let request = links.take_last().expect("the script asked to navigate");
    assert_eq!(
        request.download,
        meow_shell::nav::Download::Refuse,
        "the script's request is not the user's"
    );

    let refused = nav.go(request.url, request.download);
    assert!(
        refused.html.contains("Download not started"),
        "harness: the script mark was not set: {}",
        refused.html
    );
    assert!(files_in(&home.join("Downloads")).is_empty());
    let _ = nav.reload(); // Ctrl+R on the "Download not started" page
    let _ = nav.back();
    let _ = nav.forward();
    assert!(
        files_in(&home.join("Downloads")).is_empty(),
        "history moves saved {:?}",
        files_in(&home.join("Downloads"))
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// S11/B2, the other half of "the mark belongs to its own request": a script that asks to navigate
/// while the page loads has its request queued with the page (D201). Its mark must not be left
/// behind for the next navigation — the user's — to inherit.
#[test]
fn a_load_time_script_navigation_does_not_mark_the_users_next_one() {
    let base = serve_site(vec![
        ("/page", HTML_HEADERS.to_owned(), PAGE.as_bytes()),
        ("/run.desktop", DESKTOP_HEADERS.to_owned(), DESKTOP),
    ]);
    let page_url = format!("{base}/page");
    let html = format!(
        "<!doctype html><html><head><title>page</title>\
         <script>location.href = '{base}/run.desktop';</script></head>\
         <body><a id=\"dl\" href=\"{base}/run.desktop\">download</a></body></html>"
    );
    let mut doc = meow_shell::build_page(&html, &page_url, None);
    let links = meow_shell::interact::LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (320, 200);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);

    click(&mut doc, "#dl");
    let request = links.take_last().expect("the click asked to navigate");
    assert_eq!(
        request.download,
        meow_shell::nav::Download::Allow,
        "a navigation the shell dropped left its mark on the user's click"
    );
}

#[test]
fn a_download_stopped_before_it_is_saved_writes_no_file() {
    // FR5: Esc sets the load's stop flag; the worker used to run `download::save` to the end anyway.
    let home = temp_home();
    let url = serve(
        "Content-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"notes.pdf\"\r\n",
        "%PDF-1.7 body",
    );
    let mut nav = Navigator::with_downloads(".".into(), home.join("Downloads"));
    let Next::Load(load) = nav.go_next(url::Url::parse(&url).unwrap(), Download::Allow) else {
        panic!("a URL is a load");
    };
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let _done = load.with_stop(stop).run();
    assert!(
        !home.join("Downloads").join("notes.pdf").exists(),
        "a stopped download was saved"
    );
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_download_with_no_downloads_directory_is_a_named_error_and_writes_nothing_here() {
    // S1: with no HOME (or a relative one) there is no ~/Downloads, and the page's bytes must not land
    // in whatever directory the browser was started from either — the download is refused with a page
    // that says why.
    let cwd = temp_home(); // a fresh empty directory standing in for the shell's working directory
    let url = serve(
        "Content-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"notes.pdf\"\r\n",
        "%PDF-1.7 body",
    );
    let mut nav = Navigator::without_downloads(cwd.clone());
    let page = nav.enter(&url);

    assert!(
        page.failed,
        "a download with nowhere to go must be an error page: {}",
        page.html
    );
    assert!(page.html.contains("could not be saved"), "{}", page.html);
    assert!(
        page.html.contains("HOME"),
        "the page must say why there is no downloads directory: {}",
        page.html
    );
    assert!(
        std::fs::read_dir(&cwd).unwrap().next().is_none(),
        "nothing may be written into the directory the browser was started from"
    );
    std::fs::remove_dir_all(&cwd).unwrap();
}
