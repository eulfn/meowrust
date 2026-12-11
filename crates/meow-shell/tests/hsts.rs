//! S-hsts end to end: a site that has answered over https with `Strict-Transport-Security` is reached
//! over https from then on — the header's whole point is that the *next* plain `http://` address for
//! that host is never sent in the clear. The TLS server shares the fixtures and shape of
//! `certificate.rs`: a self-signed certificate of our own, so the failure a missing upgrade causes is a
//! real one (a cleartext request to a TLS port), not a stub.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

type Log = Arc<Mutex<Vec<String>>>;

/// Serves over TLS on `ip` with the self-signed fixture certificate, recording each request's path.
/// `/first` answers with the HSTS header; every other path answers with its own name.
fn serve(ip: &'static str, log: Log) -> String {
    let cert = rustls::pki_types::CertificateDer::from(&include_bytes!("fixtures/cert.der")[..]);
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
        &include_bytes!("fixtures/key.der")[..],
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
    let base = format!("https://{}", listener.local_addr().unwrap());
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
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            log.lock().unwrap().push(path.clone());
            let (hsts, body) = if path == "/first" {
                ("Strict-Transport-Security: max-age=3600\r\n", "first")
            } else {
                ("", "second")
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{hsts}Content-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = tls.write_all(response.as_bytes());
            let _ = tls.flush();
        }
    });
    base
}

/// The port of a `serve` base URL.
fn port_of(base: &str) -> u16 {
    url::Url::parse(base)
        .unwrap()
        .port()
        .expect("a loopback port")
}

#[test]
fn an_http_address_for_a_host_that_asked_for_https_reaches_the_tls_server() {
    let log: Log = Arc::default();
    let base = serve("127.0.0.1", log.clone());
    let port = port_of(&base);
    // The fixture certificate is self-signed, so this host and port are accepted for the rest of the
    // run (D81) — the test is about the upgrade, not about the certificate page.
    meow_net::accept_certificate("127.0.0.1", port);

    // The first load is https, and its response asks for https only from then on.
    let first = meow_net::load_document(&format!("{base}/first")).expect("the https load");
    assert!(
        String::from_utf8_lossy(&first.loaded.bytes).contains("first"),
        "{}",
        String::from_utf8_lossy(&first.loaded.bytes)
    );

    // The same host's plain `http://` address is exactly the downgrade the header exists to prevent:
    // it must reach this TLS server (a cleartext request to a TLS port fails its handshake and is never
    // logged) rather than be sent in the clear.
    let second = meow_net::load_document(&format!("http://127.0.0.1:{port}/second")).expect(
        "an http address for an HSTS host must be fetched over https, not sent in the clear",
    );
    assert!(
        String::from_utf8_lossy(&second.loaded.bytes).contains("second"),
        "{}",
        String::from_utf8_lossy(&second.loaded.bytes)
    );
    let seen = log.lock().unwrap().clone();
    assert!(
        seen.iter().any(|path| path == "/second"),
        "the http address never reached the TLS server: {seen:?}"
    );
}
