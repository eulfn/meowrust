//! The in-flight count and the bounded wait a shell uses before it exits (F011 failure 1): a request
//! that is inside the network — a TLS handshake included — must be visible to `wait_until_quiet`, and
//! the wait must give up at its deadline instead of hanging. Loopback only, no network.
//!
//! One process runs every test in this file, and the counter is process-wide, so each test takes the
//! same lock to keep its `inflight()` assertions from seeing another test's request.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// A loopback server that answers each request `delay` after its head arrives, so a request can be
/// caught in flight. Returns its base URL.
fn serve(delay: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            thread::spawn(move || {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                thread::sleep(delay);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
            });
        }
    });
    base
}

/// Wait until the request thread has reached the server, so it is certainly inside the network.
fn until_in_flight() {
    let deadline = Instant::now() + Duration::from_secs(2);
    while meow_net::inflight() == 0 {
        assert!(Instant::now() < deadline, "no request reached the network");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn an_idle_network_is_quiet_at_once() {
    let _lock = alone();
    assert_eq!(meow_net::inflight(), 0, "nothing has been requested yet");
    let started = Instant::now();
    assert!(meow_net::wait_until_quiet(Duration::from_millis(500)));
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "an idle wait must not sleep: {:?}",
        started.elapsed()
    );
}

#[test]
fn a_request_in_flight_is_counted_and_the_wait_outlasts_it() {
    let _lock = alone();
    let url = format!("{}/slow", serve(Duration::from_millis(400)));
    let worker = thread::spawn(move || meow_net::fetch(&url).map(|bytes| bytes.len()));
    until_in_flight();
    assert_eq!(
        meow_net::inflight(),
        1,
        "a request inside the network must be counted"
    );

    let started = Instant::now();
    assert!(
        meow_net::wait_until_quiet(Duration::from_secs(5)),
        "the wait gave up while a request was about to finish"
    );
    assert!(
        started.elapsed() >= Duration::from_millis(100),
        "the wait returned before the request finished: {:?}",
        started.elapsed()
    );
    assert_eq!(meow_net::inflight(), 0);
    assert_eq!(worker.join().unwrap().unwrap(), 2);
}

#[test]
fn the_wait_gives_up_at_its_deadline_and_leaves_the_count_alone() {
    let _lock = alone();
    let url = format!("{}/slower", serve(Duration::from_millis(900)));
    let worker = thread::spawn(move || meow_net::fetch(&url).map(|bytes| bytes.len()));
    until_in_flight();

    let started = Instant::now();
    assert!(
        !meow_net::wait_until_quiet(Duration::from_millis(200)),
        "a request that outlives the deadline must be reported, not waited out"
    );
    assert!(
        started.elapsed() < Duration::from_millis(600),
        "the wait must be bounded, not a join: {:?}",
        started.elapsed()
    );
    assert_eq!(
        meow_net::inflight(),
        1,
        "the request is still in the network after the deadline"
    );

    assert_eq!(worker.join().unwrap().unwrap(), 2);
    assert_eq!(meow_net::inflight(), 0);
}
