//! Every request an image makes is judged by `img-src`, whatever its `data:` URL says it holds (The
//! image requests are marked as images): Blitz marks the requests of an `<img>` and of a CSS image with
//! Fetch's image `Accept`, so the provider knows them without guessing from the URL. Fonts, frames and
//! stylesheets carry no such mark, so `img-src` still never refuses them.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use blitz_traits::time::Timestamp;
use meow_net::{MeowNetProvider, ScriptPolicy};

/// One request as the provider saw it: its URL, its `Accept`, and how it ended (`None` while open,
/// `Some(Ok)` with bytes, `Some(Err(why))` refused or failed).
#[derive(Clone, Debug)]
struct Seen {
    url: String,
    accept: Option<String>,
    end: Option<Result<(), String>>,
}

type Log = Arc<Mutex<Vec<Seen>>>;

/// The real provider, with every request and its outcome written down on the way through.
struct Recording {
    inner: MeowNetProvider,
    log: Log,
}

struct Outcome {
    inner: Box<dyn NetHandler>,
    log: Log,
    index: usize,
}

impl NetHandler for Outcome {
    fn bytes(self: Box<Self>, url: String, bytes: Bytes) {
        self.log.lock().unwrap()[self.index].end = Some(Ok(()));
        self.inner.bytes(url, bytes);
    }
    fn error(self: Box<Self>, url: String, error: String) {
        self.log.lock().unwrap()[self.index].end = Some(Err(error.clone()));
        self.inner.error(url, error);
    }
}

impl NetProvider for Recording {
    fn fetch(&self, doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let index = {
            let mut log = self.log.lock().unwrap();
            log.push(Seen {
                url: request.url.to_string(),
                accept: request
                    .headers
                    .get("accept")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned),
                end: None,
            });
            log.len() - 1
        };
        let handler = Box::new(Outcome {
            inner: handler,
            log: Arc::clone(&self.log),
            index,
        });
        self.inner.fetch(doc_id, request, handler);
    }
}

const PAGE: &str = "https://page.test/";
const IMG_TEXT: &str = "data:text/plain,hello";
const IMG_OCTETS: &str = "data:application/octet-stream;base64,AAECAw==";
const CSS_IMAGE: &str = "data:text/plain,background";
const FONT: &str = "data:application/octet-stream;base64,d09GMgABAAA=";

fn html() -> String {
    format!(
        "<style>#box {{ width: 50px; height: 50px; background-image: url(\"{CSS_IMAGE}\"); }}\
         @font-face {{ font-family: Inline; src: url(\"{FONT}\") format(\"woff2\"); }}\
         p {{ font-family: Inline; }}</style>\
         <img id=a src=\"{IMG_TEXT}\"><img id=b src=\"{IMG_OCTETS}\"><div id=box></div><p>text</p>"
    )
}

/// Loads the page under `policy` and waits until each of `urls` has ended (bounded); hands back the log.
fn load(policy: Option<&str>, urls: &[&str]) -> Vec<Seen> {
    let log: Log = Arc::default();
    let provider = Recording {
        inner: MeowNetProvider::with_policy(PAGE, policy.map(ScriptPolicy::parse)),
        log: Arc::clone(&log),
    };
    let config = DocumentConfig {
        base_url: Some(PAGE.to_owned()),
        net_provider: Some(Arc::new(provider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(&html(), config).into_inner();
    let start = Instant::now();
    let deadline = start + Duration::from_secs(10);
    loop {
        doc.resolve_frame(Timestamp::from_duration(start.elapsed()));
        let done = {
            let log = log.lock().unwrap();
            urls.iter()
                .all(|u| log.iter().any(|s| s.url == *u && s.end.is_some()))
        };
        if done || Instant::now() > deadline {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    log.lock().unwrap().clone()
}

fn find<'a>(seen: &'a [Seen], url: &str) -> &'a Seen {
    seen.iter()
        .find(|s| s.url == url)
        .unwrap_or_else(|| panic!("{url} was never asked for: {seen:#?}"))
}

fn refused_by_img_src(seen: &Seen) -> bool {
    matches!(&seen.end, Some(Err(why)) if why.contains("img-src"))
}

#[test]
fn img_src_none_refuses_every_image_data_url_whatever_it_names() {
    let seen = load(Some("img-src 'none'"), &[IMG_TEXT, IMG_OCTETS, CSS_IMAGE]);
    for url in [IMG_TEXT, IMG_OCTETS, CSS_IMAGE] {
        let s = find(&seen, url);
        assert!(refused_by_img_src(s), "{url}: {s:?}");
    }
}

#[test]
fn img_src_data_allows_the_same_urls() {
    let seen = load(Some("img-src data:"), &[IMG_TEXT, IMG_OCTETS, CSS_IMAGE]);
    for url in [IMG_TEXT, IMG_OCTETS, CSS_IMAGE] {
        let s = find(&seen, url);
        assert!(matches!(s.end, Some(Ok(()))), "{url}: {s:?}");
    }
}

/// The mark is what tells the provider: an image request carries an image `Accept`, and a font does
/// not, so `img-src 'none'` leaves the font alone.
#[test]
fn only_image_requests_carry_the_image_mark() {
    let seen = load(
        Some("img-src 'none'"),
        &[IMG_TEXT, IMG_OCTETS, CSS_IMAGE, FONT],
    );
    for url in [IMG_TEXT, IMG_OCTETS, CSS_IMAGE] {
        let s = find(&seen, url);
        assert!(
            s.accept.as_deref().is_some_and(|a| a.starts_with("image/")),
            "{url}: {s:?}"
        );
    }
    let font = find(&seen, FONT);
    assert!(
        !font
            .accept
            .as_deref()
            .is_some_and(|a| a.starts_with("image/")),
        "{font:?}"
    );
    assert!(!refused_by_img_src(font), "{font:?}");
}
