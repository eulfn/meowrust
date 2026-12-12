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
/// `/first` answers with a long-lived HSTS header, `/expire` with `max-age=0`, every other path with
/// neither.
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
            let (hsts, body) = match path.as_str() {
                "/first" => ("Strict-Transport-Security: max-age=3600\r\n", "first"),
                "/expire" => ("Strict-Transport-Security: max-age=0\r\n", "expire"),
                _ => ("", "second"),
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
fn an_hsts_header_from_an_accepted_certificate_does_not_pin_the_host() {
    let log: Log = Arc::default();
    let base = serve("127.0.0.1", log.clone());
    let port = port_of(&base);
    // The fixture certificate is self-signed, so this host and port are accepted for the rest of the
    // run (D81) once a failure has shown it: the acceptance is for that certificate. RFC 6797 8.1 says
    // a header received with a certificate error is ignored: a certificate the user accepted must not
    // let that server pin this host — or, with includeSubDomains, its subdomains — for the rest of the
    // run.
    let refused =
        meow_net::load_document(&format!("{base}/probe")).expect_err("a self-signed cert");
    let fingerprint = meow_net::certificate_failure(&refused)
        .expect("a certificate failure")
        .fingerprint
        .expect("the certificate the failure showed");
    meow_net::accept_certificate("127.0.0.1", port, &fingerprint);

    // The first load is https, and its response carries an HSTS header we must ignore.
    let first = meow_net::load_document(&format!("{base}/first")).expect("the https load");
    assert!(
        String::from_utf8_lossy(&first.loaded.bytes).contains("first"),
        "{}",
        String::from_utf8_lossy(&first.loaded.bytes)
    );

    // Without a usable entry, the same host's plain `http://` address goes out in the clear. This
    // server speaks only TLS, so the cleartext request fails and never reaches the request log.
    let second = meow_net::load_document(&format!("http://127.0.0.1:{port}/second"));
    assert!(
        second.is_err(),
        "a header from an accepted certificate upgraded the http address"
    );
    let seen = log.lock().unwrap().clone();
    assert!(
        !seen.iter().any(|path| path == "/second"),
        "the http address was upgraded to TLS: {seen:?}"
    );
}

/// RFC 6797 8.1 / D157: a header received on a certificate the user accepted is ignored, so a
/// `max-age=0` from that server must not delete a live entry — otherwise a MITM the user clicked
/// through could turn HSTS off and later `http://` links would go out in the clear.
#[test]
fn a_max_age_zero_from_an_accepted_certificate_leaves_the_entry_in_place() {
    let log: Log = Arc::default();
    let base = serve("127.0.0.7", log);
    let port = port_of(&base);
    // A verified https load would have taught this host; the seeding helper stands in for one here.
    meow_net::hsts_seed("127.0.0.7", 3600);
    assert!(meow_net::hsts_known("127.0.0.7"));
    // The user clicks through this server's self-signed certificate (D81); the acceptance is for the
    // certificate that failure showed (D169), so the failure has to be seen first.
    let refused =
        meow_net::load_document(&format!("{base}/probe")).expect_err("a self-signed cert");
    let fingerprint = meow_net::certificate_failure(&refused)
        .expect("a certificate failure")
        .fingerprint
        .expect("the certificate the failure showed");
    meow_net::accept_certificate("127.0.0.7", port, &fingerprint);

    let page =
        meow_net::load_document(&format!("{base}/expire")).expect("the accepted server loads");
    assert!(
        String::from_utf8_lossy(&page.loaded.bytes).contains("expire"),
        "{}",
        String::from_utf8_lossy(&page.loaded.bytes)
    );
    assert!(
        meow_net::hsts_known("127.0.0.7"),
        "an accepted certificate's max-age=0 deleted the HSTS entry"
    );
}
