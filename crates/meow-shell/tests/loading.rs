//! D94: a navigation fetches on a thread of its own, so the window keeps painting while a server
//! stalls; Esc abandons it, and history moves only when a page actually lands.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use meow_shell::loading::{self, Loading};
use meow_shell::nav::{Navigator, Next};
use url::Url;

fn temp_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("meow-loading-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fresh navigator whose downloads land in `dir` (never used by these tests, but it must exist).
fn navigator(dir: &std::path::Path) -> Navigator {
    Navigator::with_downloads(dir.to_path_buf(), dir.to_path_buf())
}

/// Read one whole request: the head, then `Content-Length` bytes of body. A POST's head and body can arrive
/// in separate segments, and a server that answers and closes with the body still unread makes the kernel
/// reset the connection, so the client sees a transport error instead of the response (the flake in
/// `a_post_entry_needs_no_request_when_it_is_moved_onto`).
fn read_request(socket: &mut std::net::TcpStream) {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match socket.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    };
    let head = String::from_utf8_lossy(&raw[..head_end]).to_ascii_lowercase();
    let wanted = head
        .lines()
        .find_map(|line| {
            line.strip_prefix("content-length:")?
                .trim()
                .parse::<usize>()
                .ok()
        })
        .unwrap_or(0);
    while raw.len() < head_end + wanted {
        match socket.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    }
}

/// Loopback HTTP server answering every request with `body`, one connection at a time.
fn serve(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            read_request(&mut socket);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(body.as_bytes());
            let _ = socket.flush();
        }
    });
    base
}

/// A loopback server that reads the request and then sends nothing for `hold`: the client blocks in
/// the read exactly as it does against a stalled server. `touched` fires once the request is in hand.
fn stall(touched: Sender<()>, hold: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let _ = touched.send(());
            thread::sleep(hold);
            let body = "<h1>late</h1>\n";
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(body.as_bytes());
            let _ = socket.flush();
        }
    });
    base
}

#[test]
fn a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing() {
    let (touched_tx, touched_rx) = channel();
    let base = stall(touched_tx, Duration::from_secs(2));
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    let url = format!("{base}/slow");

    let Next::Load(load) = nav.enter_next(&url) else {
        panic!("a URL entry is a load");
    };
    let (woke_tx, woke_rx) = channel();
    let pending = Loading::start(load, move || {
        let _ = woke_tx.send(());
    })
    .expect("a load thread");

    assert_eq!(pending.url(), url);
    assert!(loading::title(pending.url()).starts_with("Loading "));
    // The request is in flight on another thread: the server has read it while this thread runs on.
    assert!(
        touched_rx.recv_timeout(Duration::from_secs(5)).is_ok(),
        "the server saw the request"
    );
    // Nothing above waited on the network: history still has no page, and the load has not answered.
    assert!(
        nav.current().is_none(),
        "history does not move before a load lands"
    );
    assert!(pending.poll().is_none(), "the load has not answered");

    // Esc.
    pending.stop();
    assert!(pending.poll().is_none(), "a stopped load never lands");
    assert!(
        woke_rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "a stopped load never wakes the UI"
    );
    assert!(nav.current().is_none(), "history is still untouched");
}

#[test]
fn a_landed_load_is_collected_off_the_thread_and_recorded() {
    let base = serve("<h1>hello</h1>");
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    let url = format!("{base}/page");

    let Next::Load(load) = nav.enter_next(&url) else {
        panic!("a URL entry is a load");
    };
    let (woke_tx, woke_rx) = channel();
    let pending = Loading::start(load, move || {
        let _ = woke_tx.send(());
    })
    .expect("a load thread");

    // The worker comes back on its own and wakes the UI thread, which lands the page there.
    woke_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the worker wakes the UI when it is done");
    let done = pending.poll().expect("the finished load is waiting");
    let page = nav.land(done);

    assert_eq!(page.url, url);
    assert!(page.html.contains("hello"));
    assert_eq!(nav.current().map(|u| u.as_str()), Some(url.as_str()));
}

#[test]
fn a_stopped_history_move_leaves_the_position_where_it_was() {
    let base = serve("<p>one</p>");
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    nav.enter(&format!("{base}/1"));
    nav.enter(&format!("{base}/2"));
    let here = nav.current().cloned().expect("a current page");

    let next = nav.back_next().expect("there is an earlier entry");
    assert!(
        matches!(next, Next::Load(_)),
        "a GET move loads on a worker"
    );
    // The move was read, not taken: the request has not run, so the position is unchanged.
    assert_eq!(nav.current(), Some(&here));
    drop(next); // Esc: the request is never run.
    assert_eq!(nav.current(), Some(&here), "a stopped move changes nothing");
}

#[test]
fn a_post_entry_needs_no_request_when_it_is_moved_onto() {
    let base = serve("<form></form>");
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    nav.enter(&format!("{base}/form"));
    let posted = format!("{base}/posted");
    nav.submit(
        &format!("{base}/form"),
        Url::parse(&posted).unwrap(),
        "application/x-www-form-urlencoded",
        b"x=1",
    );
    assert_eq!(nav.current().map(|u| u.as_str()), Some(posted.as_str()));

    // Back off a POST result loads the GET entry before it.
    let before = nav.back().expect("an earlier entry");
    assert_eq!(before.url, format!("{base}/form"));

    // Forward onto the POST result shows the notice page instead of re-sending the form: no request,
    // so the move happens at once.
    let next = nav.forward_next().expect("a later entry");
    assert!(matches!(next, Next::Page(_)));
    assert_eq!(nav.current().map(|u| u.as_str()), Some(posted.as_str()));
}

#[test]
fn the_loading_title_is_one_sanitised_line() {
    assert_eq!(loading::title("http://a/"), "Loading http://a/ …");
    assert!(!loading::title("http://a/\n evil").contains('\n'));
    assert!(loading::title(&"http://a/".repeat(40)).chars().count() <= "Loading ".len() + 64 + 2);
}

#[test]
fn the_loading_title_escapes_bidi_controls() {
    // Full review, meow-js low 5: a right-to-left override in the address would reorder the title.
    let title = loading::title("http://a/\u{202e}fdp.exe");
    assert!(!title.contains('\u{202e}'), "{title:?}");
    assert!(title.contains("\\u{202e}"), "{title:?}");
}
