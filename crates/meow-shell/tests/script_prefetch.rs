//! The window paints a page before its scripts run, and now lets their bytes arrive off its thread
//! too: `PageDoc::prefetch_scripts` starts the fetches and returns at once, `scripts_ready` stays false
//! until they land (the wake callback fires then), and the run afterwards takes no network time. While
//! a page is not ready the window leaves its scripts due and keeps handling keys.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use meow_shell::build_page_unscripted;
use meow_shell::interact::LinkNav;
use meow_shell::run_scripts_and_label;

/// A loopback server whose `/title.js` sets the title, held for `hold`; it counts its requests.
fn serve(hold: Duration) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&requests);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let counter = Arc::clone(&counter);
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                counter.fetch_add(1, Ordering::SeqCst);
                thread::sleep(hold);
                let body = "document.title += ' scripted';";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).ok();
            });
        }
    });
    (base, requests)
}

#[test]
fn a_due_page_is_ready_only_once_its_scripts_have_arrived() {
    let (base, requests) = serve(Duration::from_millis(400));
    let html = "<!doctype html><title>markup</title><script src=/title.js></script>";
    let mut page = build_page_unscripted(html, &format!("{base}/page.html"), None);
    assert!(page.scripts_due());
    let woken = Arc::new(AtomicUsize::new(0));
    let wake = Arc::clone(&woken);
    let started = Instant::now();
    page.prefetch_scripts(move || {
        wake.fetch_add(1, Ordering::SeqCst);
    });
    assert!(
        started.elapsed() < Duration::from_millis(250),
        "starting the fetch waited for it ({:?})",
        started.elapsed()
    );
    assert!(!page.scripts_ready(), "the held script cannot have arrived");
    while !page.scripts_ready() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the fetch never ended"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    let run = Instant::now();
    let label = run_scripts_and_label(&mut page, &LinkNav::new(|| {}), "fallback");
    assert_eq!(label, "markup scripted");
    assert_eq!(
        requests.load(Ordering::SeqCst),
        1,
        "the run fetched the script again"
    );
    assert!(
        run.elapsed() < Duration::from_millis(300),
        "the run waited on the network ({:?})",
        run.elapsed()
    );
}

#[test]
fn a_page_with_nothing_to_fetch_or_nothing_due_is_ready_at_once() {
    let inline = "<!doctype html><title>t</title><script>document.title = 'x'</script>";
    let mut page = build_page_unscripted(inline, "http://127.0.0.1:9/page.html", None);
    page.prefetch_scripts(|| {});
    assert!(page.scripts_ready());
    run_scripts_and_label(&mut page, &LinkNav::new(|| {}), "fallback");
    assert!(!page.scripts_due());
    assert!(
        page.scripts_ready(),
        "a page whose scripts ran has nothing to wait for"
    );
}
