//! S-hsts at the `fetch()` seam: a page loaded over plain http keeps fetching its own origin after
//! the host has asked for https only — its request is upgraded, never refused for having "left" an
//! origin it never left. The TLS server shares the self-signed fixture of `meow-shell/tests/hsts.rs`,
//! and speaks only TLS, so the response coming back is the proof that no plain `http://` request was
//! sent to the HSTS host.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;

/// Serves over TLS on `ip` with the fixture certificate: `/start` answers `301` to the same address
/// over plain `http://`, every other path `200` with its own name as the body. Returns the https base
/// URL and its port.
fn serve(ip: &'static str) -> (String, u16) {
    let cert = rustls::pki_types::CertificateDer::from(&include_bytes!("../fixtures/cert.der")[..]);
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
        &include_bytes!("../fixtures/key.der")[..],
    ));
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("protocol versions")
    .with_no_client_auth()
    .with_single_cert(vec![cert], key)
    .expect("the fixture certificate and key");
    let config = Arc::new(config);
    let listener = TcpListener::bind(format!("{ip}:0")).expect("bind loopback");
    let addr = listener.local_addr().expect("the loopback address");
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(socket) = stream else { continue };
            let Ok(conn) = rustls::ServerConnection::new(config.clone()) else {
                continue;
            };
            let mut tls = rustls::StreamOwned::new(conn, socket);
            let mut request = [0u8; 4096];
            if tls.read(&mut request).is_err() {
                // A cleartext request to this port, or a client that refused the certificate.
                continue;
            }
            let head = String::from_utf8_lossy(&request).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/");
            let response = match path {
                "/start" => format!(
                    "HTTP/1.1 301 Moved Permanently\r\nLocation: http://{addr}/next\r\n\
                     Content-Length: 0\r\nConnection: close\r\n\r\n"
                ),
                path => {
                    let body = if path == "/next" { "next" } else { "page" };
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n{body}",
                        body.len()
                    )
                }
            };
            let _ = tls.write_all(response.as_bytes());
            let _ = tls.flush();
        }
    });
    (format!("https://{addr}"), addr.port())
}

/// Accept the fixture certificate for `host:port`, the way the user's "Continue anyway" does: the
/// failure has to show the certificate first (D170).
fn accept_fixture(host: &str, port: u16, base: &str) {
    let refused =
        meow_net::load_document(&format!("{base}/probe")).expect_err("a self-signed cert");
    let fingerprint = meow_net::certificate_failure(&refused)
        .expect("a certificate failure")
        .fingerprint
        .expect("the certificate the failure showed");
    meow_net::accept_certificate(host, port, &fingerprint);
}

/// The request a page's `fetch()` makes, as a struct literal is all `PageRequest` is.
fn get<'a>(url: &'a str) -> meow_net::PageRequest<'a> {
    meow_net::PageRequest {
        url,
        method: "GET",
        headers: &[],
        body: None,
        referrer_policy: Default::default(),
    }
}

#[test]
fn a_same_origin_fetch_is_upgraded_when_its_host_became_hsts_known_after_the_page_loaded() {
    let (base, port) = serve("127.0.0.19");
    accept_fixture("127.0.0.19", port, &base);
    // The page itself is plain http, and the host only asked for https only after it loaded: a seeded
    // entry stands in for the verified https load the self-signed fixture can never be.
    meow_net::hsts_seed("127.0.0.19", 3600);

    let doc = format!("http://127.0.0.19:{port}/page");
    let url = format!("http://127.0.0.19:{port}/next");
    let response = meow_net::fetch_page(&doc, get(&url))
        .expect("a same-origin fetch() to an HSTS-known host was refused");

    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"next");
}

#[test]
fn a_same_origin_redirect_to_the_plain_http_address_is_upgraded_not_refused() {
    let (base, port) = serve("127.0.0.20");
    accept_fixture("127.0.0.20", port, &base);
    meow_net::hsts_seed("127.0.0.20", 3600);

    let doc = format!("http://127.0.0.20:{port}/page");
    let url = format!("http://127.0.0.20:{port}/start");
    let response = meow_net::fetch_page(&doc, get(&url))
        .expect("a same-origin redirect to the host's http address was refused");

    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"next");
}
