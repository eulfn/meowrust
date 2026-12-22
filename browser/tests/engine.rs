//! What `vendor/servo-constellation` changes, tried on the engine itself: the remote control waits for a page before it
//! passes on the next address.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use dpi::PhysicalSize;
use servo::{
    EventLoopWaker, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebViewBuilder,
};
use url::Url;

struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

fn spin(servo: &Servo, for_ms: u64, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(for_ms) {
        servo.spin_event_loop();
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(1));
    }
    false
}

/// A site that takes the call and says nothing: whatever was opened in its tab after that was dropped.
#[test]
fn a_silent_site_does_not_hold_its_tab() {
    // The system takes the call, and nobody reads it.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let nothing = Url::parse(&format!("http://{}/", silent.local_addr().unwrap())).unwrap();
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Url::parse(&format!("http://{}/", site.local_addr().unwrap())).unwrap();
    let (asked, requests) = channel();
    thread::spawn(move || {
        for stream in site.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let first = lines.next().unwrap_or_default();
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let _ = (&stream).write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
            );
            asked.send(first).unwrap();
        }
    });
    let was_asked = |page: &str| requests.try_iter().any(|line| line.contains(page));

    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .event_loop_waker(Box::new(NoWaker))
        .build();

    let tab = WebViewBuilder::new(&servo, context)
        .url(nothing.clone())
        .build();
    spin(&servo, 1000, || false);
    tab.load(address.join("one").unwrap());
    let first = spin(&servo, 10_000, || was_asked("/one"));
    assert!(first, "a new tab waits for the silent site");

    spin(&servo, 1000, || false);
    tab.load(nothing);
    spin(&servo, 1000, || false);
    tab.load(address.join("two").unwrap());
    let later = spin(&servo, 10_000, || was_asked("/two"));
    assert!(later, "the tab waits for the silent site");
}
