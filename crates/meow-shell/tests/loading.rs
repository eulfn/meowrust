//! D94: a navigation fetches on a thread of its own, so the window keeps painting while a server
//! stalls; Esc abandons it, and history moves only when a page actually lands.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use meow_shell::loading::{self, Abandoned, Loading};
use meow_shell::nav::{Download, Navigator, Next};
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
    let pending = Loading::start(
        load,
        move || {
            let _ = woke_tx.send(());
        },
        Abandoned::default(),
    )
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
    let pending = Loading::start(
        load,
        move || {
            let _ = woke_tx.send(());
        },
        Abandoned::default(),
    )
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

/// A stalled server that holds every connection at the same time, one thread each: a page that starts
/// eight loads at once must have all eight in flight, not queued behind one accept.
fn stall_at_once(hold: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            thread::spawn(move || {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request);
                thread::sleep(hold);
                let body = "<h1>late</h1>\n";
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(body.as_bytes());
                let _ = socket.flush();
            });
        }
    });
    base
}

#[test]
fn a_page_that_abandons_its_loads_is_capped_while_the_user_is_not() {
    // F4's thread half: `stop_pending` drops the result but the fetch thread keeps running to its
    // timeout, so a page that navigates from a timer to a server that never answers starts one thread
    // per wake. Eight abandoned threads are the cap; a page's own navigation is refused while they are
    // running, the user's own is not, and a thread that ends gives its slot back.
    let base = stall_at_once(Duration::from_millis(900));
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    let url = Url::parse(&format!("{base}/slow")).unwrap();
    let abandoned = Abandoned::default();
    let mut held = Vec::new();
    for _ in 0..loading::MAX_ABANDONED {
        // A script's navigation is the one the page's script marked (`Download::Refuse`).
        let Next::Load(load) = nav.go_next(url.clone(), Download::Refuse) else {
            panic!("a script navigation is a load");
        };
        let pending = Loading::start(load, || {}, abandoned.clone()).expect("a load thread");
        // Esc: the shell abandons the request; its thread is still in the read.
        pending.stop();
        held.push(pending);
    }
    assert_eq!(
        abandoned.count(),
        loading::MAX_ABANDONED,
        "every stopped thread that has not returned is counted"
    );
    assert!(
        loading::script_load_refused(&abandoned),
        "at the cap a page's own navigation is refused"
    );

    // The user's own navigation is never refused, whatever the count is.
    let Next::Load(load) = nav.enter_next(&format!("{base}/typed")) else {
        panic!("a typed address is a load");
    };
    let typed = Loading::start(load, || {}, abandoned.clone()).expect("a user load always starts");
    assert_eq!(typed.url(), format!("{base}/typed"));

    // Once the stalled threads come back their slots return, and a page may navigate again.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while abandoned.count() > 0 && std::time::Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        abandoned.count(),
        0,
        "a thread that ended releases its slot"
    );
    assert!(
        !loading::script_load_refused(&abandoned),
        "with no abandoned thread running the page is not capped"
    );
    drop(typed);
    drop(held);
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

/// The 192b4b8 review's after-promotion 1: the 2 MiB URL cap covered only `LinkNav`, so a
/// `<meta http-equiv=refresh>` (and a `target=_blank` open) could still queue a tens-of-MB URL into one
/// tab's history — a server serving each page with a fresh huge refresh climbs toward a few GB. Both
/// paths go through `Navigator::go_from_next`, which is where the cap sits.
#[test]
fn a_url_over_the_cap_is_refused_however_the_navigation_was_asked_for() {
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    nav.start("https://a.example/");
    let over = |tail: &str| {
        Url::parse(&format!(
            "https://b.example/?q={}",
            tail.repeat(2 * 1024 * 1024)
        ))
        .unwrap()
    };

    match nav.follow_refresh_next(over("x")) {
        Next::Page(page) => assert!(page.failed, "a refusal page, not a load"),
        Next::Load(_) => panic!("a refresh over the URL cap was queued for loading"),
    }
    let (_, next) = nav.open_link_next(over("y"));
    assert!(
        matches!(next, Next::Page(_)),
        "an over-long new-tab open is refused too"
    );

    // Just under the cap still loads: the limit is 2 MiB, not a few KiB.
    let long_but_ok =
        Url::parse(&format!("https://d.example/?q={}", "z".repeat(64 * 1024))).unwrap();
    assert!(
        matches!(nav.follow_refresh_next(long_but_ok), Next::Load(_)),
        "a long URL under the cap still loads"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A loopback server whose attachment body arrives one chunk at a time: after the headers it sends
/// `CHUNKS` pieces of `CHUNK` bytes with `pause` between them, and signals once the first is out, so a
/// test can stop a download while it is being written.
fn dribble(on_first_chunk: Sender<()>, pause: Duration) -> String {
    const CHUNK: usize = 16 * 1024;
    const CHUNKS: usize = 80;
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"big.bin\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                CHUNK * CHUNKS
            );
            if socket.write_all(head.as_bytes()).is_err() {
                continue;
            }
            let piece = vec![b'x'; CHUNK];
            let mut signalled = false;
            for _ in 0..CHUNKS {
                if socket.write_all(&piece).is_err() || socket.flush().is_err() {
                    break;
                }
                if !signalled {
                    let _ = on_first_chunk.send(());
                    signalled = true;
                }
                thread::sleep(pause);
            }
        }
    });
    base
}

/// A stop while the body is still arriving ends the stream at the next chunk: the worker gives its
/// abandoned slot back, and the temporary file the download was filling is removed (review of
/// 43634cb: before this, Esc only stopped the shell's side and the transfer ran to the timeout).
#[test]
fn a_stopped_download_ends_the_stream_and_leaves_no_temporary_file() {
    let (chunk_tx, chunk_rx) = channel();
    let base = dribble(chunk_tx, Duration::from_millis(40));
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    let url = format!("{base}/big.bin");

    let Next::Load(load) = nav.enter_next(&url) else {
        panic!("a URL entry is a load");
    };
    let abandoned = Abandoned::default();
    let pending = Loading::start(load, || {}, abandoned.clone()).expect("a load thread");
    chunk_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the body started");

    pending.stop();
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while abandoned.count() > 0 && std::time::Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        abandoned.count(),
        0,
        "a stopped stream kept its worker past the deadline"
    );
    assert!(pending.poll().is_none(), "a stopped load never lands");
    let leftover: Vec<String> = std::fs::read_dir(&dir)
        .expect("the downloads directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".meow-"))
        .collect();
    assert!(
        leftover.is_empty(),
        "a stopped download left its temporary file: {leftover:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same slow request without a stop still lands and saves its file.
#[test]
fn an_unstopped_download_still_completes() {
    let (chunk_tx, _chunk_rx) = channel();
    let base = dribble(chunk_tx, Duration::ZERO);
    let dir = temp_dir();
    let mut nav = navigator(&dir);
    let url = format!("{base}/big.bin");

    let Next::Load(load) = nav.enter_next(&url) else {
        panic!("a URL entry is a load");
    };
    let pending = Loading::start(load, || {}, Abandoned::default()).expect("a load thread");
    let mut done = pending.poll();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while done.is_none() && std::time::Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
        done = pending.poll();
    }
    assert!(done.is_some(), "the download never finished");
    assert!(
        dir.join("big.bin").is_file(),
        "the unstopped download was not saved"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
