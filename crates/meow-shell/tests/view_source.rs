//! `view-source:`: the response bytes shown as escaped, line-numbered text, the display cap, and the
//! schemes it refuses.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use meow_shell::nav::{Action, Navigator, bindings, key_action};
use winit::keyboard::KeyCode;

const MARKUP: &str = "<h1>hi</h1>\n<script>alert('x')</script>";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn nav() -> Navigator {
    let mut nav = Navigator::new(dir());
    nav.start("./nav_a.html");
    nav
}

/// `/page` (markup with a script and two lines) and `/big` (a 2 MiB text body): the only two
/// requests a view-source test makes.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut request = [0u8; 1024];
            let read = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..read]);
            let (kind, body): (&str, Vec<u8>) = if request.starts_with("GET /page ") {
                ("text/html; charset=utf-8", MARKUP.as_bytes().to_vec())
            } else {
                ("text/plain", vec![b'a'; 2 * 1024 * 1024])
            };
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    base
}

#[test]
fn view_source_shows_the_response_as_escaped_line_numbered_text() {
    let base = serve();
    let mut nav = nav();
    let page = nav.enter(&format!("view-source:{base}page"));
    assert!(!page.failed, "{}", page.html);
    assert!(page.url.starts_with("view-source:"), "{}", page.url);
    assert!(page.html.contains("view-source:"), "{}", page.html);
    assert!(
        page.html.contains("1  &lt;h1&gt;hi&lt;/h1&gt;"),
        "{}",
        page.html
    );
    assert!(
        page.html
            .contains("2  &lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;"),
        "{}",
        page.html
    );
    assert!(!page.html.contains("<script"), "{}", page.html);
    assert!(!page.html.contains("<img"), "{}", page.html);
    assert!(page.html.contains("font-family:monospace"), "{}", page.html);
    assert_eq!(nav.current().unwrap().as_str(), page.url);
}

#[test]
fn a_body_past_the_cap_is_cut_with_a_visible_notice() {
    let base = serve();
    let mut nav = nav();
    let page = nav.enter(&format!("view-source:{base}big"));
    assert!(!page.failed, "{}", page.html);
    assert!(page.html.contains("source cut at"), "{}", page.html);
    assert!(page.html.contains("of 2097152 bytes"), "{}", page.html);
    assert!(
        page.html.len() < 2 * 1024 * 1024,
        "{} bytes",
        page.html.len()
    );
}

#[test]
fn credentials_in_a_view_source_address_stay_off_the_error_page() {
    let mut nav = nav();
    // A closed port refuses the connection at once; the address carries a password the error page
    // must not print, in its body or in the URL it names.
    let page = nav.enter("view-source:http://user:secret@127.0.0.1:1/");
    assert!(page.failed, "{}", page.url);
    assert!(!page.html.contains("secret"), "{}", page.html);
    assert!(!page.url.contains("secret"), "{}", page.url);
}

#[test]
fn credentials_in_a_refused_view_source_entry_stay_off_the_error_page() {
    let mut nav = nav();
    for input in [
        "view-source:ftp://user:secret@127.0.0.1/",
        "view-source:http://user:secret@127.0.0.1:99999/",
    ] {
        let page = nav.enter(input);
        assert!(page.failed, "{input} loaded: {}", page.html);
        assert!(!page.html.contains("secret"), "{}", page.html);
        assert!(!page.url.contains("secret"), "{}", page.url);
    }
}

#[test]
fn nested_and_file_schemes_are_refused_before_any_request() {
    // A non-blocking listener the refused entries must never reach: `accept` answering WouldBlock at
    // the end is the proof that nothing was connected to.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    listener.set_nonblocking(true).expect("non-blocking");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let mut nav = nav();
    for input in [
        format!("view-source:view-source:{base}page"),
        "view-source:file:///etc/hostname".to_owned(),
        "view-source:ftp://example.com/x".to_owned(),
    ] {
        let page = nav.enter(&input);
        assert!(page.failed, "{input} loaded: {}", page.html);
        assert!(page.html.contains("Cannot load this page"), "{}", page.html);
    }
    match listener.accept() {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        _ => panic!("a refused entry made a request"),
    }
    assert!(nav.back().is_none(), "a refused entry was recorded");
}

#[test]
fn ctrl_u_is_bound_to_view_source() {
    assert_eq!(
        key_action(false, true, false, false, KeyCode::KeyU, None),
        Action::ViewSource
    );
    assert!(
        bindings()
            .iter()
            .any(|b| b.keys == "Ctrl+U" && b.action == Action::ViewSource),
        "the help page's table lacks Ctrl+U"
    );
}
