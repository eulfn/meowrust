//! The page's `Referrer-Policy` decides what every request the page makes may say about it, not only
//! the next navigation: the image, sheet, scripts, modules, worker and `fetch()`es it asks for, and the
//! preflight of a cross-origin one. A copy of the page from the HTTP cache keeps its policy.
//!
//! Loopback only: A and B are two loopback addresses, so they are two origins.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use meow_shell::nav::Navigator;

type Seen = Arc<Mutex<Vec<String>>>;

/// Asks for one thing of each kind on its own host (`/a-…`) and on the other one (`FAR/b-…`).
const PAGE: &str = r#"<!doctype html><link rel=stylesheet href=/a-sheet.css><img src=/a-img.png>
<img src=FAR/b-img.png><script src=/a-script.js></script><script src=FAR/b-script.js></script>
<script type=module src=/a-module.js></script><script>
var s = document.createElement("script"); s.src = "/a-added.js"; document.body.appendChild(s);
new Worker("/a-worker.js");
fetch("/a-fetch"); fetch("/a-omit", { credentials: "omit" });
fetch("FAR/b-fetch", { headers: { "x-custom": "1" } });
</script>"#;

const NEAR: [&str; 8] = [
    "GET /a-sheet.css",
    "GET /a-img.png",
    "GET /a-script.js",
    "GET /a-module.js",
    "GET /a-added.js",
    "GET /a-worker.js",
    "GET /a-fetch",
    "GET /a-omit",
];
const FAR: [&str; 5] = [
    "GET /b-img.png",
    "GET /b-script.js",
    "GET /b-module.js",
    "OPTIONS /b-fetch",
    "GET /b-fetch",
];

fn read_head(stream: &mut TcpStream) -> String {
    let mut raw = Vec::new();
    let mut buf = [0u8; 1024];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

/// Serves `page` (its extra headers and its markup) at `/page…` and an empty body of the right type
/// anywhere else, every one readable by any origin.
fn serve(host: &str, page: Option<(String, String)>, module: String) -> (String, Seen) {
    let listener = TcpListener::bind((host, 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Seen::default();
    let heads = Arc::clone(&seen);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let head = read_head(&mut stream);
            let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
            let (kind, extra, body) = match &page {
                Some((extra, html)) if path.starts_with("/page") => {
                    ("text/html", extra.as_str(), html.as_str())
                }
                _ if path == "/a-module.js" => ("text/javascript", "", module.as_str()),
                _ if path.ends_with(".js") => ("text/javascript", "", ""),
                _ if path.ends_with(".css") => ("text/css", "", ""),
                _ => ("text/plain", "", ""),
            };
            heads.lock().unwrap().push(head);
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{extra}Access-Control-Allow-Origin: *\r\n\
                     Access-Control-Allow-Headers: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    (base, seen)
}

/// The head of the request that starts with `line`, once it has arrived.
fn sent(seen: &Seen, line: &str) -> Option<String> {
    let heads = seen.lock().unwrap();
    heads
        .iter()
        .find(|head| head.starts_with(&format!("{line} ")))
        .cloned()
}

fn referer(head: &str) -> Option<&str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case("referer").then(|| value.trim())
    })
}

#[test]
fn every_request_of_a_page_follows_its_referrer_policy() {
    // What a request to the page's own host may name, and what one to another host may.
    #[derive(Clone, Copy, Debug)]
    enum Says {
        Nothing,
        Origin,
        Page,
    }
    for (policy, near_says, far_says) in [
        ("", Says::Page, Says::Origin),
        ("no-referrer", Says::Nothing, Says::Nothing),
        ("same-origin", Says::Page, Says::Nothing),
        ("origin", Says::Origin, Says::Origin),
    ] {
        let (b, b_seen) = serve("127.0.0.2", None, String::new());
        let mut extra = "Cache-Control: max-age=600\r\n".to_owned();
        if !policy.is_empty() {
            extra.push_str(&format!("Referrer-Policy: {policy}\r\n"));
        }
        let page = (extra, PAGE.replace("FAR", &b));
        let module = format!("import '{b}/b-module.js';");
        let (a, a_seen) = serve("127.0.0.1", Some(page), module);
        let url = format!("{a}/page?token=secret");

        for from in ["the network", "the cache"] {
            a_seen.lock().unwrap().clear();
            b_seen.lock().unwrap().clear();
            let page = Navigator::new(std::env::current_dir().unwrap()).enter(&url);
            assert_eq!(
                sent(&a_seen, "GET /page?token=secret").is_some(),
                from == "the network",
                "{policy:?}: the page did not come from {from}"
            );
            let mut doc = meow_shell::build_page_with_referrer(
                &page.html,
                &page.target,
                None,
                page.script_policy.as_ref(),
                None,
                meow_shell::new_window_name(),
                page.charset,
                Some(page.content_type.as_str()),
                None,
            );
            let deadline = Instant::now() + Duration::from_secs(20);
            for (seen, lines, says) in [
                (&a_seen, &NEAR[..], near_says),
                (&b_seen, &FAR[..], far_says),
            ] {
                for line in lines {
                    let head = loop {
                        if let Some(head) = sent(seen, line) {
                            break head;
                        }
                        assert!(
                            Instant::now() < deadline,
                            "{policy:?} from {from}: {line} never arrived"
                        );
                        doc.tick(Instant::now());
                        thread::yield_now();
                    };
                    let origin = format!("{a}/");
                    let want = match says {
                        Says::Nothing => None,
                        Says::Origin => Some(origin.as_str()),
                        Says::Page => Some(url.as_str()),
                    };
                    assert_eq!(referer(&head), want, "{policy:?} from {from}: {line}");
                }
            }
        }
    }
}
