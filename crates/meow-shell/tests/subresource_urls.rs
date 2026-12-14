//! A stylesheet whose `@font-face` names an absolute URL as a root path — the form BBC's CSS ships
//! (`url(/https://static.files.bbci.co.uk/…/Freight_Disp_Light.woff2)`). Joined against the page it
//! becomes `https://www.bbc.com/https://static…` and 404s; the resource must be fetched from the host
//! the URL names, and the same holds for an absolute `<link rel=preload as=font>`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use blitz_traits::time::Timestamp;
use meow_shell::build_document;

/// Serves `respond(path)` for every connection and hands back the base URL and each request line.
fn serve(respond: impl Fn(&str) -> String + Send + 'static) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let line = head.lines().next().unwrap_or_default().to_owned();
            let path = line.split(' ').nth(1).unwrap_or("/").to_owned();
            stream.write_all(respond(&path).as_bytes()).ok();
            tx.send(line).ok();
        }
    });
    (base, rx)
}

fn ok(content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn drain(seen: &Receiver<String>) -> Vec<String> {
    let mut lines = Vec::new();
    while let Ok(line) = seen.try_recv() {
        lines.push(line);
    }
    lines
}

#[test]
fn a_root_path_absolute_resource_url_is_fetched_from_its_own_host() {
    let (cdn, cdn_seen) = serve(|_| ok("font/woff2", "not really a font"));
    // The stylesheet's own text, exactly as the site ships it: an absolute URL behind a leading `/`.
    let nested = format!("/{cdn}/f.woff2");
    let css = format!(
        "@font-face {{ font-family: Probe; src: url({nested}) format(\"woff2\"); }}\n\
         body {{ font-family: Probe; }}"
    );
    let (page, page_seen) = serve(move |path| {
        if path == "/x.css" {
            ok("text/css", &css)
        } else {
            ok("text/html", "<!doctype html><title>t</title>")
        }
    });
    let html = format!(
        "<!doctype html><title>t</title>\
         <link rel=stylesheet href=\"{page}/x.css\">\
         <link rel=preload as=font href=\"{cdn}/f.woff2\">\
         <p>x</p>"
    );

    let mut doc = build_document(&html, &format!("{page}/page.html"), None);
    let start = Instant::now();
    let deadline = start + Duration::from_secs(15);
    let mut cdn_lines = Vec::new();
    let mut page_lines = Vec::new();
    while Instant::now() < deadline && cdn_lines.is_empty() {
        doc.resolve_frame(Timestamp::from_duration(start.elapsed()));
        thread::sleep(Duration::from_millis(20));
        cdn_lines.extend(drain(&cdn_seen));
        page_lines.extend(drain(&page_seen));
    }
    page_lines.extend(drain(&page_seen));

    assert_eq!(
        cdn_lines.first().map(String::as_str),
        Some("GET /f.woff2 HTTP/1.1"),
        "the font was not fetched from the host its URL names; the page saw {page_lines:?}"
    );
    assert!(
        !page_lines.iter().any(|line| line.contains("http://")),
        "a request went to the page's host with the URL appended: {page_lines:?}"
    );
}
