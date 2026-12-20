//! `Referrer-Policy`: the initiating page's policy decides what the next hop's `Referer` is.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use meow_net::ReferrerPolicy;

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

/// Answers every request with `ok`, carrying `header` (a full `Referrer-Policy: …` line) when given;
/// returns the base URL and every request head seen.
fn serve(header: Option<&'static str>) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let head = read_head(&mut stream);
            let extra = header.map(|line| format!("{line}\r\n")).unwrap_or_default();
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\n{extra}Content-Length: 2\r\nConnection: close\r\n\r\nok"
                    )
                    .as_bytes(),
                )
                .ok();
            tx.send(head).ok();
        }
    });
    (base, rx)
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

#[test]
fn each_policy_decides_the_referer_of_the_next_hop() {
    let (base, seen) = serve(None);
    let page = format!("{base}/dir/page.html?q=1");
    let target = format!("{base}/next");
    let origin = format!("{base}/");
    for (policy, expected) in [
        (ReferrerPolicy::NoReferrer, None),
        (ReferrerPolicy::SameOrigin, Some(page.clone())),
        (ReferrerPolicy::Origin, Some(origin.clone())),
        (ReferrerPolicy::OriginWhenCrossOrigin, Some(page.clone())),
        (
            ReferrerPolicy::StrictOriginWhenCrossOrigin,
            Some(page.clone()),
        ),
    ] {
        meow_net::document_download_from_with_referrer(Some(&page), &target, policy).unwrap();
        let head = seen.recv().unwrap();
        assert_eq!(
            header(&head, "referer"),
            expected.as_deref(),
            "{policy:?}: {head}"
        );
    }
}

#[test]
fn a_cross_origin_hop_with_origin_when_cross_origin_sends_only_the_origin() {
    let (page_base, _page_seen) = serve(None);
    let (other_base, other_seen) = serve(None);
    let page = format!("{page_base}/deep/page.html?q=1");
    let target = format!("{other_base}/pixel");
    for (policy, expected) in [
        (
            ReferrerPolicy::OriginWhenCrossOrigin,
            Some(format!("{page_base}/")),
        ),
        (
            ReferrerPolicy::StrictOriginWhenCrossOrigin,
            Some(format!("{page_base}/")),
        ),
        (ReferrerPolicy::SameOrigin, None),
        (ReferrerPolicy::NoReferrer, None),
    ] {
        meow_net::document_download_from_with_referrer(Some(&page), &target, policy).unwrap();
        let head = other_seen.recv().unwrap();
        assert_eq!(
            header(&head, "referer"),
            expected.as_deref(),
            "{policy:?}: {head}"
        );
    }
}

#[test]
fn an_https_page_asking_for_http_sends_none_even_for_the_strict_policy() {
    let (base, seen) = serve(None);
    meow_net::document_download_from_with_referrer(
        Some("https://page.localhost/dir/page.html"),
        &format!("{base}/x"),
        ReferrerPolicy::StrictOriginWhenCrossOrigin,
    )
    .unwrap();
    let head = seen.recv().unwrap();
    assert_eq!(header(&head, "referer"), None, "{head}");
}

#[test]
fn a_form_post_sends_what_the_submitting_pages_policy_allows() {
    let (base, seen) = serve(None);
    let page = format!("{base}/dir/form.html");
    let target = format!("{base}/submit");
    let origin = format!("{base}/");
    for (policy, expected) in [
        (ReferrerPolicy::NoReferrer, None),
        (ReferrerPolicy::SameOrigin, Some(page.clone())),
        (ReferrerPolicy::Origin, Some(origin)),
    ] {
        meow_net::post_for_with_referrer(
            &page,
            &target,
            "application/x-www-form-urlencoded",
            b"a=1",
            policy,
        )
        .unwrap();
        let head = seen.recv().unwrap();
        assert!(head.starts_with("POST /submit "), "{head}");
        assert_eq!(
            header(&head, "referer"),
            expected.as_deref(),
            "{policy:?}: {head}"
        );
    }
}

#[test]
fn the_response_header_is_parsed_and_the_last_known_value_wins() {
    let (base, _seen) = serve(Some("Referrer-Policy: made-up, no-referrer, origin"));
    let fetched = meow_net::document_download_from(None, &base).unwrap();
    assert_eq!(
        fetched.referrer_policy,
        ReferrerPolicy::Origin,
        "the last known token is the policy"
    );

    let (base, _seen) = serve(Some("Referrer-Policy: not-a-policy"));
    let fetched = meow_net::document_download_from(None, &base).unwrap();
    assert_eq!(
        fetched.referrer_policy,
        ReferrerPolicy::StrictOriginWhenCrossOrigin,
        "no known token is the default"
    );
}
