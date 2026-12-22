//! Files from a site, tried on the engine itself: what is saved, and that the tab keeps its page.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
use meowrust::downloads;
use servo::{
    EventLoopWaker, RenderingContext, ServoBuilder, SoftwareRenderingContext, WebViewBuilder,
};
use url::Url;

struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

/// The headers and the body of an answer. `/broken` ends before its length.
fn answer(path: &str) -> (&'static str, usize, &'static str) {
    match path {
        "/named" => (
            "Content-Type: text/html\r\nContent-Disposition: attachment; filename=\"../../a b.html\"",
            6,
            "<p>one",
        ),
        "/two.zip" => ("Content-Type: application/zip", 3, "two"),
        "/broken.zip" => ("Content-Type: application/zip", 100, "half"),
        "/data" => ("Content-Type: application/json", 2, "{}"),
        "/frames" => (
            "Content-Type: text/html",
            49,
            "<iframe src=/two.zip></iframe><iframe src=/named>",
        ),
        _ => ("Content-Type: text/html", 5, "hello"),
    }
}

#[test]
fn a_file_is_saved_when_the_user_asked_and_the_tab_keeps_its_page() {
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Url::parse(&format!("http://{}/", site.local_addr().unwrap())).unwrap();
    thread::spawn(move || {
        for stream in site.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let first = lines.next().unwrap_or_default();
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let (headers, length, body) = answer(first.split(' ').nth(1).unwrap_or_default());
            let _ = write!(
                &stream,
                "HTTP/1.1 200 OK\r\n{headers}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
        }
    });
    let folder = env::temp_dir().join(format!("meowrust-downloads-{}", process::id()));
    fs::create_dir_all(&folder).unwrap();
    let saved = || {
        let entries = fs::read_dir(&folder).unwrap().flatten();
        let mut files: Vec<_> = entries
            .map(|entry| {
                let name = entry.file_name().into_string().unwrap();
                format!("{name}: {}", fs::read_to_string(entry.path()).unwrap())
            })
            .collect();
        files.sort();
        files
    };

    meowrust::init_crypto();
    downloads::init(Some(folder.clone()), Box::new(NoWaker));
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .event_loop_waker(Box::new(NoWaker))
        .build();
    let spin = |for_ms: u64, done: &dyn Fn() -> bool| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(for_ms) && !done() {
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
        done()
    };
    let page = address.join("page").unwrap();
    let tab = WebViewBuilder::new(&servo, context)
        .url(page.clone())
        .build();
    let shows = |url: &Url| tab.url().as_ref() == Some(url);
    assert!(spin(10_000, &|| shows(&page)));

    // Nobody clicked: it waits for a yes.
    tab.load(address.join("two.zip").unwrap());
    spin(1000, &|| false);
    assert_eq!(saved(), [""; 0]);

    // The site's name for it cannot lead out of the folder.
    downloads::clicked();
    tab.load(address.join("named").unwrap());
    let one = ["a b.html: <p>one"];
    spin(10_000, &|| saved() == one);
    assert_eq!(saved(), one);

    // Twice the same: from the site both times, and the first stays.
    for _ in 0..2 {
        downloads::clicked();
        tab.load(address.join("two.zip").unwrap());
        spin(1000, &|| false);
    }
    let three = ["a b.html: <p>one", "two (1).zip: two", "two.zip: two"];
    assert_eq!(saved(), three);

    // Half a file is none.
    downloads::clicked();
    tab.load(address.join("broken.zip").unwrap());
    spin(1000, &|| false);
    assert_eq!(saved(), three);
    assert!(
        shows(&page),
        "the tab left its page for a file: {:?}",
        tab.url()
    );

    // What the engine can show is a page, clicked or not.
    downloads::clicked();
    let data = address.join("data").unwrap();
    tab.load(data.clone());
    assert!(spin(10_000, &|| shows(&data)));

    // In a frame only what the site calls a file. The click is the one `/data` did not use.
    tab.load(address.join("frames").unwrap());
    let four = ["a b (1).html: <p>one", three[0], three[1], three[2]];
    spin(10_000, &|| saved() == four);
    spin(500, &|| false);
    assert_eq!(saved(), four);
    fs::remove_dir_all(&folder).unwrap();
}
