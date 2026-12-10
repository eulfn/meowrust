//! The shell's exit step (F011 failure 1): before the process returns, the network gets a bounded
//! chance to go quiet, because tearing down under a live TLS handshake aborts in aws-lc-rs. Loopback
//! only, no network. One process runs both tests, so they share a lock.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use meow_shell::exit::quiet_before_exit;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// A loopback server that answers each request `delay` after its head arrives.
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

fn until_in_flight() {
    let deadline = Instant::now() + Duration::from_secs(2);
    while meow_net::inflight() == 0 {
        assert!(Instant::now() < deadline, "no request reached the network");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn nothing_in_flight_exits_at_once_and_says_nothing() {
    let _lock = alone();
    let started = Instant::now();
    assert_eq!(quiet_before_exit(Duration::from_millis(500)), None);
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "an idle exit must not sleep: {:?}",
        started.elapsed()
    );
}

#[test]
fn a_request_in_flight_is_waited_for_and_one_that_outlives_the_bound_is_reported() {
    let _lock = alone();
    let url = format!("{}/slow", serve(Duration::from_millis(400)));
    let worker = thread::spawn(move || meow_net::fetch(&url).map(|bytes| bytes.len()));
    until_in_flight();

    let started = Instant::now();
    assert_eq!(
        quiet_before_exit(Duration::from_secs(5)),
        None,
        "the exit step gave up while a request was about to finish"
    );
    assert!(
        started.elapsed() >= Duration::from_millis(100),
        "the exit step did not wait for the request: {:?}",
        started.elapsed()
    );
    assert_eq!(worker.join().unwrap().unwrap(), 2);

    let url = format!("{}/slower", serve(Duration::from_millis(900)));
    let worker = thread::spawn(move || meow_net::fetch(&url).map(|bytes| bytes.len()));
    until_in_flight();
    let started = Instant::now();
    assert_eq!(
        quiet_before_exit(Duration::from_millis(200)),
        Some(1),
        "the exit step must name how many requests it gave up on"
    );
    assert!(
        started.elapsed() < Duration::from_millis(600),
        "the exit step must be bounded: {:?}",
        started.elapsed()
    );
    worker.join().unwrap().unwrap();
}
