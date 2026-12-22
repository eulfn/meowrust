//! What `vendor/servo-constellation` changes, tried on the engine itself: the remote control waits for a page before it
//! passes on the next address.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dpi::PhysicalSize;
use servo::{
    EventLoopWaker, JSValue, LoadStatus, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder,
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

/// A site whose pages `/slow…` answer once, are not kept, and say nothing when they are asked for again. With the paths that
/// were asked for.
fn site_that_falls_silent() -> (Url, Arc<Mutex<Vec<String>>>) {
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Url::parse(&format!("http://{}/", site.local_addr().unwrap())).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let requests = asked.clone();
    thread::spawn(move || {
        for stream in site.incoming().flatten() {
            let asked = asked.clone();
            thread::spawn(move || {
                let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let first = lines.next().unwrap_or_default();
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                let again = {
                    let mut asked = asked.lock().unwrap();
                    asked.push(path.clone());
                    asked.iter().filter(|other| **other == path).count() > 1
                };
                if again && path.starts_with("/slow") {
                    thread::sleep(Duration::from_secs(60));
                }
                // A page that listens for its end is thrown away when it is left.
                let body = "<script>addEventListener('unload', () => {})</script>hello";
                let length = body.len();
                let _ = (&stream).write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\n\
                         Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                    )
                    .as_bytes(),
                );
            });
        }
    });
    (address, requests)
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

    let tab = WebViewBuilder::new(&servo, context.clone())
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

    // Back to a page that has to be loaded again and does not come, and then another address: that one takes its place in the
    // history. The page in front was closed instead, and the tab took no address any more.
    let (site, asked) = site_that_falls_silent();
    let times = |page: &str| {
        let asked = asked.lock().unwrap();
        asked.iter().filter(|path| *path == page).count()
    };
    let shows = |tab: &WebView, page: &str| tab.url() == site.join(page).ok();
    let instead_of_a_slow_page = |slow: &str| {
        let tab = WebViewBuilder::new(&servo, context.clone())
            .url(site.join(slow).unwrap())
            .build();
        assert!(spin(&servo, 10_000, || shows(&tab, slow)));
        spin(&servo, 500, || false);
        tab.load(site.join("/b").unwrap());
        assert!(spin(&servo, 10_000, || shows(&tab, "/b")));
        spin(&servo, 500, || false);
        tab.go_back(1);
        assert!(spin(&servo, 10_000, || times(slow) == 2), "it was kept");
        tab.load(site.join("/c").unwrap());
        assert!(spin(&servo, 10_000, || shows(&tab, "/c")));
        spin(&servo, 500, || false);
        tab
    };
    let tab = instead_of_a_slow_page("/slow1");
    tab.go_forward(1);
    let forward = spin(&servo, 10_000, || shows(&tab, "/b"));
    assert!(forward, "the page that was in front is not the next one");

    let tab = instead_of_a_slow_page("/slow2");
    tab.go_back(1);
    spin(&servo, 1000, || false);
    tab.load(site.join("/d").unwrap());
    let loads = spin(&servo, 10_000, || times("/d") == 1);
    assert!(loads, "the tab takes no address any more");
}

/// Asks for files twice at the same time. The site sends half of one that is asked for the first time.
const TWICE: &str = "<!doctype html><script>
    const said = {}, pause = ms => new Promise(done => setTimeout(done, ms));
    const read = (name, file) => fetch(file).then(got => got.text()).catch(() => 'broken').then(text => said[name] = text);
    const stopped = async (name, file) => {
        const stop = new AbortController();
        await fetch(file, { signal: stop.signal });
        read(`${name} before`, file);
        await pause(300);
        stop.abort();
        read(`${name} after`, file);
    };
    stopped('silent', '/silent');
    stopped('slow', '/slow');
    read('broken itself', '/breaks');
    pause(300).then(() => read('broken before', '/breaks'));
</script>";

/// Whoever waits for a file that another part of the page asked for gets all of it, also when that other load is stopped or its
/// connection breaks: it got an empty file, or waited forever. That is a reload of a page that was still loading.
#[test]
fn a_load_that_is_stopped_leaves_nothing_behind() {
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Url::parse(&format!("http://{}/", site.local_addr().unwrap())).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    thread::spawn(move || {
        for stream in site.incoming().flatten() {
            let asked = asked.clone();
            thread::spawn(move || {
                let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let first = lines.next().unwrap_or_default();
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                let again = {
                    let mut asked = asked.lock().unwrap();
                    asked.push(path.clone());
                    asked.iter().filter(|other| **other == path).count() > 1
                };
                let body = if path == "/" { TWICE } else { "0123456789" };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: max-age=60\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = (&stream).write_all(head.as_bytes());
                if path == "/" || again {
                    let _ = (&stream).write_all(body.as_bytes());
                    return;
                }
                let _ = (&stream).write_all(b"01234");
                match path.as_str() {
                    "/silent" => thread::sleep(Duration::from_secs(60)),
                    "/slow" => {
                        thread::sleep(Duration::from_secs(1));
                        let _ = (&stream).write_all(b"56789");
                    },
                    _ => thread::sleep(Duration::from_secs(1)),
                }
            });
        }
    });

    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .event_loop_waker(Box::new(NoWaker))
        .build();
    let tab = WebViewBuilder::new(&servo, context).url(address).build();
    assert!(spin(&servo, 10_000, || tab.load_status() == LoadStatus::Complete));

    let said = || {
        let answer = Rc::new(RefCell::new(None));
        let read = answer.clone();
        let script = "Object.keys(said).sort().map(name => `${name}: ${said[name]}`).join('\\n')";
        tab.evaluate_javascript(script, move |value| *read.borrow_mut() = Some(value));
        spin(&servo, 3000, || answer.borrow().is_some());
        match answer.take() {
            Some(Ok(JSValue::String(text))) => text,
            other => format!("{other:?}"),
        }
    };
    let start = Instant::now();
    while said().lines().count() < 6 && start.elapsed() < Duration::from_secs(8) {}
    assert_eq!(
        said(),
        "broken before: 0123456789\nbroken itself: broken\nsilent after: 0123456789\nsilent before: 0123456789\n\
         slow after: 0123456789\nslow before: 0123456789"
    );
}
