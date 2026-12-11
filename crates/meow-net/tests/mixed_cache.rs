//! F5 of the full review: the mixed-content rule (S5) must hold for a response the HTTP cache would serve,
//! not only for one fetched. The cache key ignores the scheme, so an entry made for an http page on a site
//! is a fresh hit for an https page on the same site.

use std::io::{Read, Write};
use std::net::TcpListener;

#[test]
fn a_cached_http_script_is_still_refused_to_an_https_document() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(4) {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = "window.pwned = 1;";
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nCache-Control: max-age=3600\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let script = format!("http://127.0.0.1:{port}/app.js");
    // An http page on this host loads it: allowed, and the response is cacheable (first-party key).
    meow_net::fetch_for(&format!("http://127.0.0.1:{port}/"), &script)
        .expect("an http page may load it");
    // An https page on the same site may not: S5. Same cache key, because `same_site` ignores the scheme.
    let second = meow_net::fetch_for("https://127.0.0.1/", &script);
    assert!(
        second.is_err(),
        "mixed content served from the HTTP cache: {second:?}"
    );
}
