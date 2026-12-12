//! D81 (finding 011, failure 2): a certificate error must be a page with a way through, not a dead
//! end. These serve a page over TLS with a self-signed certificate of their own, so the failure is a
//! real one: rustls refusing the chain, not a stub.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;

use meow_shell::nav::Navigator;

/// Serves over TLS on `ip` with the self-signed certificate in `fixtures/` (CN=meowrust test, SAN
/// 127.0.0.1 and localhost), answering each request with `respond(path, cookie_header)`. Every
/// connection is served until the test process exits; a handshake the client abandons is just a
/// closed stream.
fn serve_paths(
    ip: &'static str,
    respond: &'static (dyn Fn(&str, &str) -> Vec<u8> + Send + Sync),
) -> String {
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
                // The client refused the certificate and dropped the connection.
                continue;
            }
            let head = String::from_utf8_lossy(&request).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let cookie = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.trim()
                        .eq_ignore_ascii_case("cookie")
                        .then(|| value.trim().to_owned())
                })
                .unwrap_or_default();
            let _ = tls.write_all(&respond(&path, &cookie));
            let _ = tls.flush();
        }
    });
    base
}

/// Serves `body` as `text/html` for every path.
fn serve(ip: &'static str, body: &'static [u8]) -> String {
    // A test process serves a handful of these and never drops one, so leaking the closure is what
    // gives the server its reply.
    let respond: &'static (dyn Fn(&str, &str) -> Vec<u8> + Send + Sync) =
        Box::leak(Box::new(move |_: &str, _: &str| {
            let mut out = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            out.extend_from_slice(body);
            out
        }));
    serve_paths(ip, respond)
}

#[test]
fn a_bad_certificate_is_a_page_with_a_way_through() {
    let base = serve("127.0.0.9", b"<title>first page</title><p>hello</p>");
    let mut nav = Navigator::with_downloads(".".into(), std::env::temp_dir());
    let page = nav.enter(&format!("{base}/page"));

    assert!(page.failed, "a certificate failure did not load the page");
    assert!(
        page.html.contains("Continue anyway"),
        "the certificate page offers no way through: {}",
        page.html
    );
    assert!(page.html.contains("Go back"), "{}", page.html);
    assert!(
        page.html.contains("127.0.0.9"),
        "the page must name the host it is about: {}",
        page.html
    );
}

/// "Continue anyway" accepts that one host for the rest of the run and loads the page again — and
/// the certificate page itself is not a history entry, so the site appears once it really loads.
#[test]
fn continue_anyway_loads_that_host_for_the_rest_of_the_run() {
    let base = serve("127.0.0.1", b"<title>first page</title><p>hello</p>");
    let mut nav = Navigator::with_downloads(".".into(), std::env::temp_dir());
    let url = format!("{base}/page");

    let refused = nav.enter(&url);
    let pending = refused
        .certificate
        .clone()
        .expect("a certificate failure says what it is about");
    assert_eq!(pending.host, "127.0.0.1");
    assert_eq!(pending.url, url);
    assert!(
        nav.current().is_none(),
        "the certificate page is not a history entry"
    );

    let page = nav.certificate_continue(&pending);
    assert!(
        !page.failed,
        "the accepted host still failed: {}",
        page.html
    );
    assert!(page.html.contains("hello"), "{}", page.html);
    assert!(meow_net::certificate_accepted("127.0.0.1", port_of(&base)));
    assert_eq!(
        nav.current().map(ToString::to_string),
        Some(url),
        "it is history now"
    );

    // In memory for this run: another navigator in the same process gets through without asking.
    let mut fresh = Navigator::with_downloads(".".into(), std::env::temp_dir());
    let again = fresh.enter(&format!("{base}/page"));
    assert!(!again.failed, "{}", again.html);
    assert!(again.html.contains("hello"), "{}", again.html);
}

/// The exception is one host's. Accepting 127.0.0.2 says nothing about 127.0.0.3 — not for a
/// navigation and not for a sub-resource a page asks for — even though both serve the same
/// certificate.
#[test]
fn an_accepted_host_does_not_cover_another_origin() {
    let accepted = serve("127.0.0.2", b"<title>a</title><p>hello</p>");
    let other = serve("127.0.0.3", b"<title>b</title><p>other</p>");
    meow_net::accept_certificate("127.0.0.2", port_of(&accepted));

    let mut nav = Navigator::with_downloads(".".into(), std::env::temp_dir());
    let page = nav.enter(&format!("{other}/page"));
    assert!(
        page.failed,
        "another origin rode the accepted host's exception: {}",
        page.html
    );
    assert_eq!(
        page.certificate.map(|pending| pending.host),
        Some("127.0.0.3".to_owned())
    );

    // A page at the accepted origin loading a sub-resource from it works; from the other origin it
    // does not, which is what "never applied to cross-origin sub-resources" means here.
    assert!(
        meow_net::fetch_for(
            &format!("{accepted}/page"),
            &format!("{accepted}/style.css")
        )
        .is_ok()
    );
    assert!(
        meow_net::fetch_for(&format!("{accepted}/page"), &format!("{other}/style.css")).is_err()
    );
}

/// Only a click on the certificate page acts on its two controls: the same addresses from a page
/// (a link, or a script's `location.href`) reach the shell with no certificate page on screen, and
/// are ordinary navigations there.
#[test]
fn only_a_click_on_the_certificate_page_reaches_its_controls() {
    use meow_nav::{CERT_BACK, CERT_CONTINUE, CertControl};
    use meow_shell::nav::{CertPage, certificate_click};

    let pending = CertPage {
        host: "127.0.0.1".into(),
        url: "https://127.0.0.1/page".into(),
        reason: "certificate expired".into(),
        overridable: true,
    };
    let continue_url = meow_nav::Url::parse(CERT_CONTINUE).expect("a URL");
    let back_url = meow_nav::Url::parse(CERT_BACK).expect("a URL");

    assert_eq!(
        certificate_click(&continue_url, Some(&pending)),
        Some(CertControl::Continue)
    );
    assert_eq!(
        certificate_click(&back_url, Some(&pending)),
        Some(CertControl::Back)
    );
    assert_eq!(
        certificate_click(&continue_url, None),
        None,
        "a page reached the control with no certificate page on screen"
    );
    assert_eq!(
        certificate_click(&back_url, None),
        None,
        "a page reached the control with no certificate page on screen"
    );
    assert_eq!(
        certificate_click(
            &meow_nav::Url::parse("https://127.0.0.1/page").expect("a URL"),
            Some(&pending)
        ),
        None,
        "a normal link on the page is still a normal link"
    );
}

/// The controls are real links on the built page: a click on "Continue anyway" reaches the shell as
/// a request for `meow:cert-continue` — the address `certificate_click` recognises — and the document
/// says which host it is about, which is what the window checks before acting on it.
#[test]
fn a_click_on_continue_anyway_reaches_the_shell() {
    use blitz_dom::Document;
    use meow_nav::{CERT_CONTINUE, LoadError};
    use meow_shell::interact::LinkNav;
    use meow_shell::nav::CertPage;

    let pending = CertPage {
        host: "127.0.0.1".into(),
        url: "https://127.0.0.1/page".into(),
        reason: "certificate expired".into(),
        overridable: true,
    };
    let html = meow_nav::error_page_html(&LoadError::Certificate {
        url: pending.url.clone(),
        host: pending.host.clone(),
        reason: "certificate expired".into(),
        overridable: true,
    });
    let mut doc = meow_shell::build_page(&html, &pending.url, None);
    doc.set_certificate_page(Some(pending.clone()));
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.viewport_mut().window_size = (640, 480);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    assert_eq!(doc.certificate_page(), Some(&pending));

    let anchor = doc
        .query_selector(&format!("a[href=\"{CERT_CONTINUE}\"]"))
        .expect("selector")
        .expect("the page offers Continue anyway as a link");
    let event = doc
        .get_node(anchor)
        .expect("node")
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(blitz_traits::events::UiEvent::untimed(
        blitz_traits::events::UiEventData::PointerDown(event.clone()),
    ));
    doc.handle_ui_event(blitz_traits::events::UiEvent::untimed(
        blitz_traits::events::UiEventData::PointerUp(event),
    ));

    let request = links.take_last().expect("the click asked the shell for it");
    assert_eq!(request.url.as_str(), CERT_CONTINUE, "{}", request.url);
}

/// Accepting a host's certificate must not weaken the cookie rule for it (D30): a request made on
/// behalf of another site still carries no cookie, while the accepted site's own requests do.
#[test]
fn a_cross_site_request_to_an_accepted_host_carries_no_cookie() {
    fn respond(path: &str, cookie: &str) -> Vec<u8> {
        let login = path == "/login";
        let headers = if login {
            "Set-Cookie: session=meow42; HttpOnly\r\n"
        } else {
            ""
        };
        let body = if login {
            "in".to_owned()
        } else {
            format!("check[cookie: {cookie}]")
        };
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{headers}Content-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }
    let base = serve_paths("127.0.0.4", Box::leak(Box::new(respond)));
    meow_net::accept_certificate("127.0.0.4", port_of(&base));

    // The accepted site's own visit stores its cookie in that agent's jar.
    meow_net::load_document(&format!("{base}/login")).expect("the accepted host loads");

    let own = meow_net::fetch_for(&format!("{base}/page"), &format!("{base}/check"))
        .expect("a first-party sub-resource");
    assert!(
        String::from_utf8_lossy(&own).contains("meow42"),
        "the site's own request lost its cookie: {}",
        String::from_utf8_lossy(&own)
    );
    let cross = meow_net::fetch_for("https://127.0.0.1/page", &format!("{base}/check"))
        .expect("the certificate is accepted, so the fetch runs");
    assert!(
        !String::from_utf8_lossy(&cross).contains("meow42"),
        "a cross-site request carried the accepted host's cookie: {}",
        String::from_utf8_lossy(&cross)
    );
}

/// The port of a `serve` base URL.
fn port_of(base: &str) -> u16 {
    url::Url::parse(base)
        .unwrap()
        .port()
        .expect("a loopback port")
}

/// T5: the exception is for one server, not for every service on its host. Two servers on the same address
/// differ only by port; accepting one must leave the other refused.
#[test]
fn an_accepted_certificate_does_not_cover_another_port_of_the_host() {
    let accepted = serve("127.0.0.5", b"<title>a</title><p>hello</p>");
    let other = serve("127.0.0.5", b"<title>b</title><p>other</p>");
    assert_ne!(port_of(&accepted), port_of(&other));
    meow_net::accept_certificate("127.0.0.5", port_of(&accepted));
    assert!(meow_net::certificate_accepted(
        "127.0.0.5",
        port_of(&accepted)
    ));
    assert!(!meow_net::certificate_accepted(
        "127.0.0.5",
        port_of(&other)
    ));

    let mut nav = Navigator::with_downloads(".".into(), std::env::temp_dir());
    let page = nav.enter(&format!("{other}/page"));
    assert!(
        page.failed,
        "another port rode the accepted server's exception: {}",
        page.html
    );
    let page = nav.enter(&format!("{accepted}/page"));
    assert!(!page.failed, "{}", page.html);
}

/// RFC 6797 12.1: a host that asked for https only (a live `Strict-Transport-Security` entry) has no
/// user recourse to a certificate error — not even "Continue anyway". Its certificate page offers no
/// such control, and Continue through the API accepts nothing.
#[test]
fn a_known_hsts_host_offers_no_certificate_continue() {
    let base = serve("127.0.0.6", b"<title>pinned</title><p>hi</p>");
    // A self-signed fixture can never be learned from (8.1), so seed the entry a verified https load
    // would have left behind: the state this test is about, not the way it was reached.
    meow_net::hsts_seed("127.0.0.6", 3600);
    let mut nav = Navigator::with_downloads(".".into(), std::env::temp_dir());
    let page = nav.enter(&format!("{base}/page"));

    assert!(page.failed, "the certificate failure did not load a page");
    assert!(
        !page.html.contains("Continue anyway"),
        "an HSTS host offered a certificate bypass: {}",
        page.html
    );
    assert!(
        page.html.contains("Go back"),
        "the pinned certificate page has no way away from it: {}",
        page.html
    );

    let pending = page
        .certificate
        .clone()
        .expect("it is still a certificate page");
    let again = nav.certificate_continue(&pending);
    assert!(
        again.failed,
        "Continue anyway reloaded an HSTS host's bad certificate"
    );
    assert!(
        !meow_net::certificate_accepted("127.0.0.6", port_of(&base)),
        "Continue anyway accepted the certificate of an HSTS host"
    );
}
