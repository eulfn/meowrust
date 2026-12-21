//! The shell's exit step (F011 failure 1): before the process returns, the network gets a bounded
//! chance to go quiet, because tearing down under a live TLS handshake aborts in aws-lc-rs. Loopback
//! only, no network. One process runs both tests, so they share a lock.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use meow_shell::exit::quiet_before_exit;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// Signal when a request reaches the server, after the shared agent has been initialized.
fn serve(delay: Duration) -> (String, Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (arrived, request) = mpsc::channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 1024];
        assert_ne!(stream.read(&mut buf).unwrap(), 0);
        let _ = arrived.send(());
        thread::sleep(delay);
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
        );
    });
    (base, request)
}

#[test]
fn nothing_in_flight_exits_at_once_and_says_nothing() {
    let _lock = alone();
    assert_eq!(meow_net::inflight(), 0);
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
    let (base, request) = serve(Duration::from_millis(400));
    let url = format!("{base}/slow");
    let worker = thread::spawn(move || meow_net::fetch(&url).map(|bytes| bytes.len()));
    request.recv_timeout(Duration::from_secs(5)).unwrap();

    let started = Instant::now();
    let pending = quiet_before_exit(Duration::from_secs(5));
    let elapsed = started.elapsed();
    assert_eq!(worker.join().unwrap().unwrap(), 2);
    assert_eq!(
        pending,
        None,
        "the exit step gave up while a request was about to finish"
    );
    assert!(
        elapsed >= Duration::from_millis(100),
        "the exit step did not wait for the request: {:?}",
        elapsed
    );

    let (base, request) = serve(Duration::from_millis(900));
    let url = format!("{base}/slower");
    let worker = thread::spawn(move || meow_net::fetch(&url).map(|bytes| bytes.len()));
    request.recv_timeout(Duration::from_secs(5)).unwrap();
    let started = Instant::now();
    let pending = quiet_before_exit(Duration::from_millis(200));
    let elapsed = started.elapsed();
    assert_eq!(worker.join().unwrap().unwrap(), 2);
    assert_eq!(
        pending,
        Some(1),
        "the exit step must name how many requests it gave up on"
    );
    assert!(
        elapsed < Duration::from_millis(600),
        "the exit step must be bounded: {:?}",
        elapsed
    );
}
