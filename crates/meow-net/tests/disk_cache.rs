//! The page cache outlives the run: a second process asks the server only for what the first run's copy does not
//! answer. A program of its own, since the cache folder is process-wide, and each "run" is this program started again
//! on `run_once` with the folder and the address in its environment.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

mod common;

use common::TmpDir;

/// Answers every request with `respond(request head)` and records the heads.
fn serve(respond: impl Fn(&str) -> String + Send + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let heads: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = heads.clone();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => raw.extend_from_slice(&buf[..k]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let response = respond(&head);
            log.lock().unwrap().push(head);
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, heads)
}

fn ok(headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The child half: load the address once with the folder set, and print what came.
#[test]
fn run_once() {
    let Ok(url) = std::env::var("DISK_CACHE_URL") else {
        return;
    };
    meow_net::set_cache_dir(std::env::var_os("DISK_CACHE_DIR").map(Into::into));
    let page = meow_net::document_from(None, &url).and_then(|d| d.read());
    let page = page.expect("the page");
    println!("BODY[{}]", String::from_utf8_lossy(&page.bytes));
    println!("REFERRER[{:?}]", page.referrer_policy);
}

/// One run of the browser's network side: the body it got.
fn run(dir: &Path, url: &str) -> String {
    run_and_read(dir, url, "BODY[")
}

/// One run, and what it printed after `field`.
fn run_and_read(dir: &Path, url: &str, field: &str) -> String {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "run_once", "--nocapture"])
        .env("DISK_CACHE_URL", url)
        .env("DISK_CACHE_DIR", dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let body = text
        .split_once(field)
        .and_then(|(_, rest)| rest.split_once(']'));
    body.unwrap_or_else(|| panic!("{text} {}", String::from_utf8_lossy(&out.stderr)))
        .0
        .to_owned()
}

fn files(dir: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect()
}

#[test]
fn a_fresh_page_is_not_asked_for_again_by_the_next_run() {
    let dir = TmpDir::new("disk-cache-fresh");
    let (base, heads) = serve(|_| {
        ok(
            "Cache-Control: max-age=600\r\nContent-Type: text/html\r\n",
            "<p>kept",
        )
    });
    for _ in 0..3 {
        assert_eq!(run(&dir, &format!("{base}/a")), "<p>kept");
    }
    assert_eq!(heads.lock().unwrap().len(), 1);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(files(&dir).len(), 1);
    assert_eq!(mode(&files(&dir)[0]), 0o600);
}

#[test]
fn a_page_from_the_next_run_keeps_its_referrer_policy() {
    for (at, policy) in [
        ("a", "NoReferrer"),
        ("b", "SameOrigin"),
        ("c", "Origin"),
        ("d", "OriginWhenCrossOrigin"),
        ("e", "StrictOriginWhenCrossOrigin"),
    ] {
        let dir = TmpDir::new("disk-cache-referrer");
        let (base, heads) = serve(|head| {
            let policy = match head.split_whitespace().nth(1) {
                Some("/a") => "no-referrer",
                Some("/b") => "same-origin",
                Some("/c") => "origin",
                Some("/d") => "origin-when-cross-origin",
                _ => "strict-origin-when-cross-origin",
            };
            let headers = format!("Cache-Control: max-age=600\r\nReferrer-Policy: {policy}\r\n");
            ok(&headers, "<p>kept")
        });
        for _ in 0..2 {
            let got = run_and_read(&dir, &format!("{base}/{at}"), "REFERRER[");
            assert_eq!(got, policy);
        }
        assert_eq!(heads.lock().unwrap().len(), 1, "{policy}: asked again");
    }
}

/// "Continue anyway" on a bad certificate is for this run only, so what it let in must not reach the
/// next one. In this process: the other tests here set the folder in processes of their own.
#[test]
fn a_response_under_an_accepted_certificate_is_not_written() {
    let dir = TmpDir::new("disk-cache-accepted");
    meow_net::set_cache_dir(Some(dir.to_path_buf()));
    let seed = |host: &str| {
        let url = format!("https://{host}/a.js");
        meow_net::seed_stale_copy(&url, &url, "\"e\"", b"body");
    };
    seed("trusted.test");
    assert_eq!(files(&dir).len(), 1);
    // A copy from before the certificate went bad goes too.
    seed("accepted.test");
    assert_eq!(files(&dir).len(), 2);
    meow_net::accept_certificate("accepted.test", 443, &[7; 32]);
    seed("accepted.test");
    assert_eq!(files(&dir).len(), 1);
}

#[test]
fn a_stale_page_is_confirmed_with_the_server_not_downloaded() {
    let dir = TmpDir::new("disk-cache-stale");
    let (base, heads) = serve(|head| {
        if head.contains("If-None-Match: \"v1\"") || head.contains("if-none-match: \"v1\"") {
            "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_owned()
        } else {
            ok(
                "Cache-Control: no-cache\r\nETag: \"v1\"\r\nContent-Type: text/html\r\n",
                "<p>big",
            )
        }
    });
    assert_eq!(run(&dir, &format!("{base}/a")), "<p>big");
    assert_eq!(run(&dir, &format!("{base}/a")), "<p>big");
    let heads = heads.lock().unwrap();
    assert_eq!(heads.len(), 2);
    assert!(
        heads[1].to_lowercase().contains("if-none-match: \"v1\""),
        "{}",
        heads[1]
    );
}

#[test]
fn what_may_not_be_stored_leaves_no_file() {
    let dir = TmpDir::new("disk-cache-no-store");
    let (base, heads) = serve(|_| {
        ok(
            "Cache-Control: no-store\r\nETag: \"v1\"\r\nContent-Type: text/html\r\n",
            "<p>secret",
        )
    });
    run(&dir, &format!("{base}/a"));
    run(&dir, &format!("{base}/a"));
    assert_eq!(heads.lock().unwrap().len(), 2);
    assert!(files(&dir).is_empty());
}

/// A file cut short, scribbled over, or copied to another address's name is never shown: the server is asked.
#[test]
fn a_damaged_or_misplaced_file_is_a_miss() {
    let dir = TmpDir::new("disk-cache-damaged");
    let (base, heads) = serve(|head| {
        let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
        ok(
            "Cache-Control: max-age=600\r\nContent-Type: text/html\r\n",
            &format!("<p>{path}"),
        )
    });
    let (a, b) = (format!("{base}/a"), format!("{base}/b"));
    assert_eq!(run(&dir, &a), "<p>/a");
    let file_a = files(&dir).remove(0);
    let good = fs::read(&file_a).unwrap();
    for bad in [&good[..good.len() - 2], b"nonsense", b""] {
        fs::write(&file_a, bad).unwrap();
        assert_eq!(run(&dir, &a), "<p>/a");
    }
    assert_eq!(heads.lock().unwrap().len(), 4);
    assert_eq!(run(&dir, &b), "<p>/b");
    let file_b = files(&dir).into_iter().find(|f| *f != file_a).unwrap();
    fs::write(&file_b, &good).unwrap();
    assert_eq!(run(&dir, &b), "<p>/b");
}
