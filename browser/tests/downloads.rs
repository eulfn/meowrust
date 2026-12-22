//! Files from a site, tried on the engine itself: what is saved, and that the tab keeps its page.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
use meowrust::downloads;
use servo::{
    EventLoopWaker, JSValue, RenderingContext, ServoBuilder, SoftwareRenderingContext,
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

/// Files that a page makes itself. Web apps click a link that is not on the page, and forget its address at once.
const MADE: &str = "<script>
function save(href, name) {
    let link = document.createElement('a');
    link.href = href;
    link.download = name;
    link.click();
}
let made = URL.createObjectURL(new Blob(['made here'], { type: 'text/plain' }));
save(made, 'my notes.txt');
URL.revokeObjectURL(made);
save('data:text/plain,short', '../c.txt');
save('/page', 'page.txt');
</script>";
/// The same without a name, so that only its type tells the ending, and a link to nothing.
const OPENED: &str = "<a href=/none download=none.txt></a><script>
document.querySelector('a').click();
location = URL.createObjectURL(new Blob(['zip'], { type: 'application/zip' }));
</script>";
const ELSEWHERE: &str = "<a download=x.txt></a><script>
let link = document.querySelector('a');
link.href = `http://localhost:${location.port}/page`;
link.click();
</script>";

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
        "/text" => ("Content-Type: text/plain; charset=utf-8", 4, "text"),
        "/latin" => ("Content-Type: text/plain; charset=iso-8859-1", 4, "text"),
        "/moved" => ("Location: /page", 0, ""),
        "/frames" => (
            "Content-Type: text/html",
            49,
            "<iframe src=/two.zip></iframe><iframe src=/named>",
        ),
        // What the page may read does not limit what the user saves.
        "/made" => (
            "Content-Type: text/html\r\nContent-Security-Policy: connect-src 'none'",
            MADE.len(),
            MADE,
        ),
        "/opened" => ("Content-Type: text/html", OPENED.len(), OPENED),
        "/elsewhere" => ("Content-Type: text/html", ELSEWHERE.len(), ELSEWHERE),
        "/leaked" => ("Content-Type: text/html", 6, "leaked"),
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
            let mut path = first.split(' ').nth(1).unwrap_or_default();
            // What the page calls the file is not the site's to know.
            if lines
                .take_while(|line| !line.is_empty())
                .any(|line| line.to_lowercase().starts_with("content-disposition"))
            {
                path = "/leaked";
            }
            let (headers, length, body) = answer(path);
            let status = match path {
                "/none" => 404,
                "/moved" => 302,
                _ => 200,
            };
            if path == "/slow" {
                thread::sleep(Duration::from_millis(500));
            }
            let _ = write!(
                &stream,
                "HTTP/1.1 {status} OK\r\n{headers}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
        }
    });
    let folder = env::temp_dir().join(format!("meowrust-downloads-{}", process::id()));
    fs::create_dir_all(&folder).unwrap();
    let saved = || {
        let entries = fs::read_dir(&folder).unwrap().flatten();
        let mut files: Vec<_> = entries
            .filter_map(|entry| {
                let name = entry.file_name().into_string().unwrap();
                // The unfinished file can get its real name between the list and this.
                Some(format!(
                    "{name}: {}",
                    fs::read_to_string(entry.path()).ok()?
                ))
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
    for (path, shown) in [("data", "{}"), ("text", "text"), ("latin", "text")] {
        let data = address.join(path).unwrap();
        tab.load(data.clone());
        assert!(spin(3000, &|| shows(&data)), "/{path} is not shown");
        spin(300, &|| false);
        let text = Rc::new(RefCell::new(None));
        let read = text.clone();
        tab.evaluate_javascript("document.body.textContent", move |value| {
            *read.borrow_mut() = value.ok();
        });
        spin(3000, &|| text.borrow().is_some());
        let text = text.take();
        let holds = matches!(&text, Some(JSValue::String(text)) if text.contains(shown));
        assert!(holds, "/{path} shows {text:?}");
    }

    // In a frame only what the site calls a file. The click is the one that no page used.
    tab.load(address.join("frames").unwrap());
    let four = ["a b (1).html: <p>one", three[0], three[1], three[2]];
    spin(10_000, &|| saved() == four);
    spin(500, &|| false);
    assert_eq!(saved(), four);

    // What the page made itself, and a page of the site that the link calls a file.
    (0..3).for_each(|_| downloads::clicked());
    let made = address.join("made").unwrap();
    tab.load(made.clone());
    let seven = [
        four[0],
        four[1],
        "c.txt: short",
        "my notes.txt: made here",
        "page.txt: hello",
        four[2],
        four[3],
    ];
    spin(10_000, &|| saved() == seven);
    assert_eq!(saved(), seven);
    assert!(shows(&made));

    // Without a link too, and what is not there is not saved.
    (0..2).for_each(|_| downloads::clicked());
    let opened = address.join("opened").unwrap();
    tab.load(opened.clone());
    let eight = [
        seven[0],
        seven[1],
        seven[2],
        "download.zip: zip",
        seven[3],
        seven[4],
        seven[5],
        seven[6],
    ];
    spin(10_000, &|| saved() == eight);
    spin(500, &|| false);
    assert_eq!(saved(), eight);
    assert!(shows(&opened));

    // A page cannot call another site's page a file: that link opens.
    downloads::clicked();
    tab.load(address.join("elsewhere").unwrap());
    let mut other = page.clone();
    other.set_host(Some("localhost")).unwrap();
    assert!(spin(10_000, &|| shows(&other)));
    assert_eq!(saved(), eight);

    // The link's name also holds after a redirect, the site's own name comes first, and the page may be gone by then.
    for (link, file) in [
        ("/moved', 'moved.txt", "moved.txt: hello"),
        ("/named', 'mine.txt", "a b (2).html: <p>one"),
        (
            "/slow', 'slow.txt'); location.assign('/page",
            "slow.txt: hello",
        ),
    ] {
        tab.load(made.clone());
        spin(1000, &|| false);
        downloads::clicked();
        let before = saved().len();
        tab.evaluate_javascript(format!("save('{link}')"), |_| ());
        spin(3000, &|| saved().len() > before);
        assert!(
            saved().iter().any(|name| name == file),
            "{link}: {:?}",
            saved()
        );
    }
    assert!(spin(3000, &|| shows(&page)));
    fs::remove_dir_all(&folder).unwrap();
}
