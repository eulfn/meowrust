//! Batch-6 T3: the saved session (open tab URLs) round-trips, is written atomically, and a corrupt or empty
//! file is no session rather than an error that stops the window.
//!
//! batch-6 T3: a restored tab used to be shown as HTML whatever its `Content-Type`, so a `text/plain`
//! body with markup in it became a document in that site's origin, with its scripts. `fetch_page` is the
//! one place the startup target and the restore now choose the view, and these tests hold it to the
//! in-window rule: text stays text, an image stays an image.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use meow_shell::nav::fetch_page;
use meow_shell::session::Session;

/// A data home of this test's own.
fn home(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("meow-session-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Serves one response with `content_type`, `status` and `body` on loopback and returns its URL. The
/// path ends in `.txt` so the name cannot be what makes a text body text: the `Content-Type` must.
fn serve(content_type: &str, status: &str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/note.txt", listener.local_addr().unwrap());
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(body.as_bytes());
            let _ = socket.flush();
        }
    });
    url
}

/// Answers every request with a 302 to `to`, and returns its URL.
fn redirect(to: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/out", listener.local_addr().unwrap());
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.flush();
        }
    });
    url
}

#[test]
fn a_fetched_page_names_the_url_it_came_from_after_redirects() {
    // F3: the startup target and a restored tab build their document from this, so it is the origin the
    // page's scripts, storage and cookies belong to.
    let landed = serve("text/html", "200 OK", "<p>there</p>");
    let asked = redirect(landed.clone());
    assert_ne!(asked, landed);
    let fetched = fetch_page(&asked).expect("the redirect is followed");
    assert!(fetched.html.contains("<p>there</p>"), "{}", fetched.html);
    assert_eq!(fetched.final_url, landed);

    // A page with no redirect is its own final URL.
    assert_eq!(fetch_page(&landed).expect("loads").final_url, landed);
}

#[test]
fn a_saved_session_round_trips_in_order() {
    let home = home("round-trip");
    let session = Session::for_data_home(&home);
    let urls = vec![
        "https://a.example/".to_owned(),
        "https://b.example/page?q=1".to_owned(),
    ];
    session.save(&urls);
    assert_eq!(session.load(), urls);

    // Atomic: the finished file is the only one left, never the temp file it was written through.
    let names: Vec<String> = std::fs::read_dir(home.join("meowrust"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session".to_owned()], "{names:?}");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn an_empty_or_missing_file_is_no_session() {
    let home = home("empty");
    let session = Session::for_data_home(&home);
    // Missing entirely.
    assert!(session.load().is_empty());
    // Present but empty.
    std::fs::create_dir_all(home.join("meowrust")).unwrap();
    std::fs::write(session.path(), b"").unwrap();
    assert!(session.load().is_empty());
    // Saving nothing removes the file, so a launch with no tabs opens the start page.
    session.save(&[]);
    assert!(!session.path().exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_corrupt_file_is_no_session() {
    let home = home("corrupt");
    let session = Session::for_data_home(&home);
    std::fs::create_dir_all(home.join("meowrust")).unwrap();

    // Not text at all: unreadable, so there is nothing to reopen.
    std::fs::write(session.path(), b"\xff\xfe\x00garbage").unwrap();
    assert!(session.load().is_empty());

    // Text, but not a session: every line that is not an http(s) URL is dropped, and a NUL or a
    // local path is never handed to the window.
    std::fs::write(
        session.path(),
        "not a url\nfile:///etc/passwd\nmeow://start\njavascript:alert(1)\nhttps://ok.example/\n\x00\n",
    )
    .unwrap();
    assert_eq!(session.load(), vec!["https://ok.example/".to_owned()]);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_restored_text_body_stays_text_and_the_markup_in_it_stays_inert() {
    // batch-6 T3: the tab showed this body as text when it was saved. Reopening it must show the same
    // escaped text, not a document in that site's origin where `<script>` in it runs.
    let url = serve(
        "text/plain; charset=utf-8",
        "200 OK",
        "<script>alert(1)</script>\nhello",
    );
    let fetched = fetch_page(&url).expect("the tab loads");
    assert!(!fetched.page, "a text/plain body is not a page");
    assert!(fetched.html.contains("<pre"), "{}", fetched.html);
    assert!(
        !fetched.html.contains("<script>"),
        "the body's markup must not become markup: {}",
        fetched.html
    );
    assert!(fetched.html.contains("&lt;script&gt;"), "{}", fetched.html);
}

#[test]
fn a_restored_image_is_shown_as_an_image_not_parsed() {
    let url = serve("image/png", "200 OK", "not really a png");
    let fetched = fetch_page(&url).expect("the tab loads");
    assert!(!fetched.page, "an image is not a page");
    assert!(fetched.html.contains("<img src="), "{}", fetched.html);
    assert!(
        !fetched.html.contains("not really a png"),
        "the image bytes must not be parsed as text or markup: {}",
        fetched.html
    );
}

#[test]
fn a_restored_page_is_a_page_and_an_error_bodys_kind_is_what_decides() {
    let page = serve("text/html", "200 OK", "<title>ok</title><p>hi</p>");
    let fetched = fetch_page(&page).expect("the tab loads");
    assert!(fetched.page, "text/html is a page");
    assert_eq!(fetched.status, 200);
    assert!(fetched.html.contains("<p>hi</p>"), "{}", fetched.html);

    // F011/3: a 4xx/5xx body is shown only when it is a page, and the caller decides that from this
    // flag. A `text/plain` error body is not one, so the startup exits 1 and the restore drops the tab
    // rather than rendering its bytes as a document.
    let text = serve("text/plain", "404 Not Found", "<b>gone</b>");
    let fetched = fetch_page(&text).expect("the tab loads");
    assert!(!fetched.page, "a text/plain error body is not a page");
    assert_eq!(fetched.status, 404);
    assert!(!fetched.html.contains("<b>gone</b>"), "{}", fetched.html);
}

#[test]
fn a_saved_tab_whose_fetch_failed_stays_in_the_queue_and_in_the_next_save() {
    let dir = home("offline");
    let session = Session::for_data_home(&dir);
    let saved = vec![
        "http://127.0.0.1:1/a".to_owned(),
        "http://127.0.0.1:1/b".to_owned(),
    ];
    session.save(&saved);
    let mut pending = session.load();
    // The first page opened; the second could not be fetched.
    meow_shell::session::landed(&mut pending, &saved[0], true);
    meow_shell::session::landed(&mut pending, &saved[1], false);
    assert_eq!(pending, vec![saved[1].clone()]);
    session.save(&pending);
    assert_eq!(session.load(), vec![saved[1].clone()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_lock_that_cannot_be_taken_says_why_and_the_session_is_read_only() {
    let dir = home("lockfail");
    std::fs::create_dir_all(&dir).unwrap();
    // `meowrust` is a file, so the session directory cannot be created under it.
    std::fs::write(dir.join("meowrust"), "x").unwrap();
    let mut session = Session::for_data_home(&dir);
    assert!(session.try_own().is_none());
    let reason = session.lock_error().expect("a failure has a reason");
    assert!(reason.contains("cannot create"), "{reason}");
    session.save(&["http://example.com/".to_owned()]);
    assert!(
        session.load().is_empty(),
        "a read-only session saves nothing"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_lock_another_instance_holds_is_not_an_error() {
    let dir = home("lockheld");
    let mut first = Session::for_data_home(&dir);
    let _lock = first.try_own().expect("the first instance owns it");
    let mut second = Session::for_data_home(&dir);
    assert!(second.try_own().is_none());
    assert!(second.lock_error().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
