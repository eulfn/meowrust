//! What `vendor/servo-constellation` changes, tried on the engine itself: the remote control waits for a page before it
//! passes on the next address.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dpi::PhysicalSize;
use servo::{
    EventLoopWaker, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder,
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

/// A site whose pages `/slow…` answer once, are not kept, and say nothing when they are asked for again; `/late…` takes two
/// seconds, `/moved` is somewhere else the second time, `…push`, `/moved` and `/leaves` add a step of their own, `#2`, and
/// `/holds` goes back and forward all the time.
/// With the paths that were asked for.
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
                if path.starts_with("/late") {
                    thread::sleep(Duration::from_secs(2));
                }
                let elsewhere = format!(
                    "http://localhost:{}/other",
                    stream.local_addr().unwrap().port()
                );
                if again && path == "/moved" {
                    let _ = (&stream).write_all(
                        format!(
                            "HTTP/1.1 302 Found\r\nLocation: {elsewhere}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    );
                    return;
                }
                // A page that listens for its end is thrown away when it is left.
                let mut body = String::from("hello<script>");
                if path != "/z" {
                    body += "addEventListener('unload', () => {});";
                }
                if path.ends_with("push") || path == "/moved" || path == "/leaves" {
                    body += "const step = () => { if (!location.hash) history.pushState(1, '', '#2') };\
                             addEventListener('load', () => setTimeout(step, 200));";
                }
                if path == "/leaves" {
                    body += &format!("setTimeout(() => location.replace('{elsewhere}'), 1500);");
                }
                if path == "/holds" {
                    body += "setInterval(() => { history.back(); history.forward() }, 100);";
                }
                body += "</script>";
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

    // The steps a page made within itself go with it. Another page would get its address by them, and with that its cookies
    // and the base of its links.
    let open = |tab: &WebView, page: &str, shown: &str| {
        tab.load(site.join(page).unwrap());
        assert!(spin(&servo, 10_000, || shows(tab, shown)), "{page}");
        spin(&servo, 500, || false);
    };
    let new_tab = || {
        let tab = WebViewBuilder::new(&servo, context.clone())
            .url(site.join("/z").unwrap())
            .build();
        assert!(spin(&servo, 10_000, || shows(&tab, "/z")));
        spin(&servo, 500, || false);
        tab
    };
    let mut wrong = Vec::new();
    let mut expect = |ok: bool, what: &str, tab: &WebView| {
        if !ok {
            wrong.push(format!("{what}: {:?}", tab.url().map(String::from)));
        }
    };
    let elsewhere = |tab: &WebView| {
        tab.url()
            .is_some_and(|url| url.host_str() == Some("localhost") && url.path() == "/other")
    };

    let tab = new_tab();
    open(&tab, "/slowpush", "/slowpush#2");
    open(&tab, "/b", "/b");
    tab.go_back(1);
    assert!(spin(&servo, 10_000, || times("/slowpush") == 2));
    open(&tab, "/c", "/c");
    tab.go_back(1);
    let before = spin(&servo, 3000, || shows(&tab, "/z"));
    expect(before, "typed over a slow Back", &tab);

    let tab = new_tab();
    open(&tab, "/moved", "/moved#2");
    open(&tab, "/b", "/b");
    tab.go_back(1);
    assert!(spin(&servo, 10_000, || elsewhere(&tab)));
    spin(&servo, 500, || false);
    tab.go_back(1);
    let before = spin(&servo, 3000, || shows(&tab, "/z"));
    expect(before, "sent elsewhere by its server", &tab);

    let tab = new_tab();
    open(&tab, "/leaves", "/leaves#2");
    assert!(spin(&servo, 10_000, || elsewhere(&tab)));
    spin(&servo, 500, || false);
    tab.go_back(1);
    let before = spin(&servo, 3000, || shows(&tab, "/z"));
    expect(before, "put another page in its place", &tab);

    // A page that comes back has its steps again.
    let tab = new_tab();
    open(&tab, "/push", "/push#2");
    open(&tab, "/b", "/b");
    tab.go_back(1);
    assert!(spin(&servo, 10_000, || shows(&tab, "/push#2")));
    spin(&servo, 500, || false);
    tab.go_back(1);
    let own = spin(&servo, 3000, || shows(&tab, "/push"));
    expect(own, "lost its own steps", &tab);

    // Back and Forward while the typed page is still on its way: it is dropped, and the history stays with the page on screen.
    let typed_after_back = |slow: &str, late: &str| {
        let tab = new_tab();
        open(&tab, slow, slow);
        open(&tab, "/b", "/b");
        tab.go_back(1);
        assert!(spin(&servo, 10_000, || times(slow) == 2));
        tab.load(site.join(late).unwrap());
        assert!(spin(&servo, 10_000, || times(late) == 1));
        tab
    };
    let tab = typed_after_back("/slow3", "/late1");
    tab.go_back(1);
    assert!(spin(&servo, 1500, || shows(&tab, "/z")));
    let came = spin(&servo, 3500, || !shows(&tab, "/z"));
    expect(!came, "typed, then Back, and it came after all", &tab);
    open(&tab, "/e", "/e");
    tab.go_back(1);
    let before = spin(&servo, 3000, || shows(&tab, "/z"));
    expect(before, "typed, then Back, and then another", &tab);

    let tab = typed_after_back("/slow4", "/late2");
    tab.go_forward(1);
    let came = spin(&servo, 3500, || !shows(&tab, "/b"));
    expect(!came, "typed, then Forward, and it came after all", &tab);
    tab.load(site.join("/f").unwrap());
    let loads = spin(&servo, 10_000, || shows(&tab, "/f"));
    expect(loads, "typed, then Forward, and then another", &tab);
    // What was pressed before the address does not throw it away, nor does the page that is still on screen.
    let tab = new_tab();
    open(&tab, "/slow5", "/slow5");
    open(&tab, "/b", "/b");
    tab.go_back(1);
    assert!(spin(&servo, 10_000, || times("/slow5") == 2));
    tab.go_back(1);
    tab.load(site.join("/g").unwrap());
    let loads = spin(&servo, 5000, || shows(&tab, "/g"));
    expect(loads, "Back twice, then typed", &tab);
    spin(&servo, 500, || false);
    tab.go_back(1);
    let before = spin(&servo, 3000, || shows(&tab, "/z"));
    expect(before, "Back twice, then typed, then Back", &tab);

    let tab = new_tab();
    open(&tab, "/slow6", "/slow6");
    tab.load(site.join("/holds").unwrap());
    assert!(spin(&servo, 10_000, || times("/slow6") == 2));
    spin(&servo, 500, || false);
    tab.load(site.join("/late3").unwrap());
    let loads = spin(&servo, 5000, || shows(&tab, "/late3"));
    expect(loads, "typed over a page that goes back all the time", &tab);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
