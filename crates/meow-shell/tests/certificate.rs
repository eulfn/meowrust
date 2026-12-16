//! D81 (finding 011, failure 2): a certificate error must be a page with a way through, not a dead
//! end. These serve a page over TLS with a self-signed certificate of their own, so the failure is a
//! real one: rustls refusing the chain, not a stub. It is refused because the only trust anchors this
//! build has are the bundled ones — Mozilla's root list, compiled in from `webpki-roots` (D166) — and
//! a self-signed certificate chains to no root there.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use meow_shell::nav::Navigator;

mod common;

use common::TmpDir;

/// A TLS server on one address, answering every path with `body` under the certificate in `cert` and
/// `key` (DER). Unlike [`serve`] it can be stopped, so a test can put a *different* certificate on
/// the same host:port next.
struct TlsServer {
    base: String,
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    serving: Option<thread::JoinHandle<()>>,
}

impl TlsServer {
    /// Serves on `ip`:`port`, or a free port when `port` is 0.
    fn start(
        ip: &'static str,
        port: u16,
        cert: &'static [u8],
        key: &'static [u8],
        body: &'static [u8],
    ) -> TlsServer {
        let cert = rustls::pki_types::CertificateDer::from(cert);
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(
            rustls::pki_types::PrivatePkcs8KeyDer::from(key),
        );
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .expect("protocol versions")
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .expect("the fixture certificate and key");
        let config = Arc::new(config);

        let listener = TcpListener::bind(format!("{ip}:{port}")).expect("bind loopback");
        let addr = listener.local_addr().expect("a bound address");
        let stop = Arc::new(AtomicBool::new(false));
        let serving = {
            let stop = stop.clone();
            thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let Ok((socket, _)) = listener.accept() else {
                        continue;
                    };
                    let Ok(conn) = rustls::ServerConnection::new(config.clone()) else {
                        continue;
                    };
                    let mut tls = rustls::StreamOwned::new(conn, socket);
                    let mut request = [0u8; 4096];
                    if tls.read(&mut request).is_err() {
                        // The client refused the certificate and dropped the connection.
                        continue;
                    }
                    let mut out = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        body.len()
                    )
                    .into_bytes();
                    out.extend_from_slice(body);
                    let _ = tls.write_all(&out);
                    let _ = tls.flush();
                }
            })
        };
        TlsServer {
            base: format!("https://{addr}"),
            addr,
            stop,
            serving: Some(serving),
        }
    }

    fn port(&self) -> u16 {
        self.addr.port()
    }
}

impl Drop for TlsServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the flag and returns, which drops the listener and frees
        // the port for the server that takes it next.
        let _ = TcpStream::connect(self.addr);
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}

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

/// Serves a 302 to `to` for `from`, and a `<title>home</title>` page for anything else.
fn serve_redirect(ip: &'static str, from: &'static str, to: &'static str) -> String {
    let respond: &'static (dyn Fn(&str, &str) -> Vec<u8> + Send + Sync) =
        Box::leak(Box::new(move |path: &str, _: &str| {
            if path == from {
                return format!(
                    "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\
                     Connection: close\r\n\r\n"
                )
                .into_bytes();
            }
            let body = b"<title>home</title><p>home</p>";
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

/// A plain-HTTP server on `ip` answering a 302 to `to` for `from`, and 404 for anything else, so
/// a test can start on http and be redirected into a self-signed https host.
fn serve_plain_redirect(ip: &'static str, from: String, to: String) -> String {
    let listener = TcpListener::bind(format!("{ip}:0")).expect("bind plain loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let Ok(read) = socket.read(&mut request) else {
                continue;
            };
            let head = String::from_utf8_lossy(&request[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/");
            let out = if path == from.as_str() {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\
                     Connection: close\r\n\r\n"
                )
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned()
            };
            let _ = socket.write_all(out.as_bytes());
        }
    });
    base
}

#[test]
fn a_bad_certificate_is_a_page_with_a_way_through() {
    let tmp = TmpDir::new("certificate");
    let base = serve("127.0.0.9", b"<title>first page</title><p>hello</p>");
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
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

/// The startup target is fetched before any window exists, and a certificate failure there is the
/// same interstitial a typed address gets: the run renders it, the page names the host and the
/// reason, and it carries the certificate the shell's click path reads, so "Continue anyway" works.
#[test]
fn a_startup_certificate_failure_is_the_certificate_page() {
    let base = serve("127.0.0.12", b"<title>first page</title><p>hello</p>");
    let url = format!("{base}/page");
    let page = meow_shell::nav::startup_page(&url).expect("a certificate failure builds a page");

    let refusal = meow_net::load_document(&url).expect_err("a self-signed certificate");
    let failure = meow_net::certificate_failure(&refusal).expect("a certificate failure");
    assert!(page.failed, "a certificate page is not a history entry");
    assert!(
        page.html
            .contains("The certificate for this site could not be verified."),
        "the startup document is not the interstitial: {}",
        page.html
    );
    assert!(
        page.html.contains("127.0.0.12"),
        "the page must name the host it is about: {}",
        page.html
    );
    assert!(
        page.html.contains(&failure.reason),
        "the page must name the reason: {}",
        page.html
    );
    assert!(
        page.html.contains("Continue anyway"),
        "the page offers no way through: {}",
        page.html
    );
    let certificate = page
        .certificate
        .clone()
        .expect("the certificate field the click path reads");
    assert_eq!(certificate.host, "127.0.0.12");
    assert_eq!(certificate.url, url);
    assert_eq!(certificate.reason, failure.reason);
    assert_eq!(certificate.fingerprint, failure.fingerprint);
    assert!(certificate.overridable);
    assert_eq!(
        meow_shell::nav::certificate_click(
            &url::Url::parse(meow_nav::CERT_CONTINUE).unwrap(),
            page.certificate.as_ref()
        ),
        Some(meow_nav::CertControl::Continue),
        "the shell's click path does not read the startup page's certificate"
    );
}

/// The startup page goes through the same interstitial as a typed address, which withholds
/// "Continue anyway" from an HSTS host (RFC 6797 12.1).
#[test]
fn a_startup_certificate_page_for_an_hsts_host_offers_no_continue() {
    let base = serve("127.0.0.13", b"<p>pinned</p>");
    meow_net::hsts_seed("127.0.0.13", 3600);
    let page = meow_shell::nav::startup_page(&format!("{base}/page"))
        .expect("an HSTS certificate failure builds a page");
    assert!(
        !page.html.contains("Continue anyway"),
        "an HSTS startup page offered a certificate bypass: {}",
        page.html
    );
    assert!(page.html.contains("Go back"), "{}", page.html);
    assert_eq!(
        page.certificate.map(|certificate| certificate.overridable),
        Some(false)
    );
}

/// "Continue anyway" accepts that one host for the rest of the run and loads the page again — and
/// the certificate page itself is not a history entry, so the site appears once it really loads.
#[test]
fn continue_anyway_loads_that_host_for_the_rest_of_the_run() {
    let tmp = TmpDir::new("certificate");
    let base = serve("127.0.0.1", b"<title>first page</title><p>hello</p>");
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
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
    let mut fresh = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let again = fresh.enter(&format!("{base}/page"));
    assert!(!again.failed, "{}", again.html);
    assert!(again.html.contains("hello"), "{}", again.html);
}

/// A startup target is fetched before the window exists, and the shell records it as a history entry
/// whether or not the page loaded — a refusal included, because the address is what the user typed.
/// "Continue anyway" then loads that address for real: it takes that entry's place, so the site is
/// one entry, as it is for a typed address that had none while its certificate page was up. A push
/// leaves `[address, final]` when the site redirects (as a site's `/` usually does), and Back loads
/// the address again — the same page, which is the finding.
#[test]
fn continue_anyway_on_a_startup_failure_takes_the_entry_in_place() {
    let tmp = TmpDir::new("certificate-startup-history");
    let base = serve_redirect("127.0.0.14", "/page", "/home");
    let url = format!("{base}/page");
    let landed = format!("{base}/home");

    let refused = meow_shell::nav::startup_page(&url).expect("a certificate failure builds a page");
    assert!(
        refused.failed,
        "the startup load did not fail: {}",
        refused.html
    );
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    nav.start(&url);
    assert_eq!(
        nav.current().map(ToString::to_string),
        Some(url.clone()),
        "the start target is the entry the refusal is about"
    );

    let pending = refused
        .certificate
        .clone()
        .expect("the refusal says what it is about");
    let page = nav.certificate_continue(&pending);
    assert!(
        !page.failed,
        "the accepted host still failed: {}",
        page.html
    );
    assert!(page.html.contains("home"), "{}", page.html);
    assert_eq!(
        nav.current().map(ToString::to_string),
        Some(landed.clone()),
        "the entry the refusal was about took the page it loaded"
    );
    let back = nav.back();
    assert!(
        back.is_none(),
        "Back went to {:?}: Continue pushed a second entry instead of taking the refused one's place",
        back.map(|page| page.url)
    );
}

/// A startup target on plain http that redirects into a self-signed host fails its certificate on
/// the https hop, not on the address in history: the certificate page's `url` is that hop while the
/// entry is the requested address. Continue takes the requested entry's place, so the site stays
/// one entry — the final URL — and Back does not re-run the redirect.
#[test]
fn continue_anyway_on_a_redirecting_startup_target_takes_the_entry_in_place() {
    let tmp = TmpDir::new("certificate-startup-redirect");
    let tls = serve("127.0.0.23", b"<title>final page</title><p>final body</p>");
    let final_url = format!("{tls}/final");
    let start = serve_plain_redirect("127.0.0.22", "/start".to_owned(), final_url.clone());
    let url = format!("{start}/start");

    let refused = meow_shell::nav::startup_page(&url).expect("a certificate failure builds a page");
    assert!(
        refused.failed,
        "the redirecting startup load did not fail: {}",
        refused.html
    );
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    nav.start(&url);
    assert_eq!(
        nav.current().map(ToString::to_string),
        Some(url.clone()),
        "the start target is the entry the refusal belongs to"
    );

    let pending = refused
        .certificate
        .clone()
        .expect("the refusal says what it is about");
    assert_eq!(
        pending.url, final_url,
        "the certificate page names the hop that failed"
    );
    let page = nav.certificate_continue(&pending);
    assert!(
        !page.failed,
        "the accepted host still failed: {}",
        page.html
    );
    assert!(page.html.contains("final body"), "{}", page.html);
    assert_eq!(
        nav.current().map(ToString::to_string),
        Some(final_url.clone()),
        "one entry: the final URL"
    );
    assert!(
        nav.back_next().is_none(),
        "Back went to an earlier entry: Continue pushed a second entry instead of taking the \
         refused one's place"
    );
}

/// The in-place rule is for an entry that already is the refused address. A typed address has no
/// entry while its certificate page is up, so its Continue still pushes the site's one entry — and a
/// second flow on a fresh navigator, for a host this run has not accepted yet, still loads the page.
#[test]
fn a_second_continue_anyway_flow_still_loads_the_page() {
    let tmp = TmpDir::new("certificate-second-flow");
    let base = serve("127.0.0.15", b"<p>second</p>");
    let url = format!("{base}/page");

    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let refused = nav.enter(&url);
    assert!(refused.failed, "{}", refused.html);
    assert!(
        nav.current().is_none(),
        "the certificate page is not a history entry"
    );
    let pending = refused.certificate.clone().expect("a certificate failure");
    let page = nav.certificate_continue(&pending);
    assert!(
        !page.failed,
        "the accepted host still failed: {}",
        page.html
    );
    assert!(page.html.contains("second"), "{}", page.html);
    assert_eq!(
        nav.current().map(ToString::to_string),
        Some(url.clone()),
        "the typed Continue must still record the site once"
    );
    let back = nav.back();
    assert!(
        back.is_none(),
        "the typed Continue pushed a second entry: {:?}",
        back.map(|page| page.url)
    );
}

/// The exception is one host's. Accepting 127.0.0.2 says nothing about 127.0.0.3 — not for a
/// navigation and not for a sub-resource a page asks for — even though both serve the same
/// certificate.
#[test]
fn an_accepted_host_does_not_cover_another_origin() {
    let tmp = TmpDir::new("certificate");
    let accepted = serve("127.0.0.2", b"<title>a</title><p>hello</p>");
    let other = serve("127.0.0.3", b"<title>b</title><p>other</p>");
    meow_net::accept_certificate(
        "127.0.0.2",
        port_of(&accepted),
        &shown_certificate(&format!("{accepted}/page")),
    );

    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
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
        target: "https://127.0.0.1/page".into(),
        reason: "certificate expired".into(),
        overridable: true,
        fingerprint: None,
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
        target: "https://127.0.0.1/page".into(),
        reason: "certificate expired".into(),
        overridable: true,
        fingerprint: None,
    };
    let html = meow_nav::error_page_html(&LoadError::Certificate {
        url: pending.url.clone(),
        host: pending.host.clone(),
        reason: "certificate expired".into(),
        overridable: true,
        fingerprint: pending.fingerprint,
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
    meow_net::accept_certificate(
        "127.0.0.4",
        port_of(&base),
        &shown_certificate(&format!("{base}/page")),
    );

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

/// The certificate `url`'s failure showed, which is what "Continue anyway" binds to (D169): the
/// acceptance is for a certificate, so a test that accepts one has to load the failure first.
fn shown_certificate(url: &str) -> [u8; 32] {
    let refused = meow_net::load_document(url).expect_err("a self-signed certificate");
    meow_net::certificate_failure(&refused)
        .expect("a certificate failure")
        .fingerprint
        .expect("the certificate the failure showed")
}

/// D81/D169: the click accepts the certificate the page showed, and nothing that happens between
/// showing it and clicking it may change that. A failed request from anywhere else to the same
/// server must not decide which certificate "Continue anyway" binds to.
#[test]
fn a_failed_request_cannot_choose_which_certificate_continue_accepts() {
    let tmp = TmpDir::new("certificate");
    let first = TlsServer::start(
        "127.0.0.10",
        0,
        include_bytes!("fixtures/cert.der"),
        include_bytes!("fixtures/key.der"),
        b"<title>first page</title><p>hello</p>",
    );
    let port = first.port();
    let url = format!("{}/page", first.base);
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let pending = nav
        .enter(&url)
        .certificate
        .clone()
        .expect("a certificate failure says what it is about");

    // The server is swapped for one with a different certificate, and another page's request reaches
    // it and is refused while this certificate page is still on screen.
    drop(first);
    let second = TlsServer::start(
        "127.0.0.10",
        port,
        include_bytes!("fixtures/cert2.der"),
        include_bytes!("fixtures/key2.der"),
        b"<title>second page</title><p>other</p>",
    );
    assert_eq!(second.port(), port);
    assert!(
        meow_net::load_document(&url).is_err(),
        "the second certificate was not refused"
    );

    // The click is for the certificate the page showed, so the second one stays refused.
    let page = nav.certificate_continue(&pending);
    assert!(
        page.failed,
        "the click accepted a certificate the page never showed: {}",
        page.html
    );
    assert!(
        meow_net::load_document(&url).is_err(),
        "the second certificate rode the first page's exception"
    );
}

/// T5: the exception is for one server, not for every service on its host. Two servers on the same address
/// differ only by port; accepting one must leave the other refused.
#[test]
fn an_accepted_certificate_does_not_cover_another_port_of_the_host() {
    let tmp = TmpDir::new("certificate");
    let accepted = serve("127.0.0.5", b"<title>a</title><p>hello</p>");
    let other = serve("127.0.0.5", b"<title>b</title><p>other</p>");
    assert_ne!(port_of(&accepted), port_of(&other));
    meow_net::accept_certificate(
        "127.0.0.5",
        port_of(&accepted),
        &shown_certificate(&format!("{accepted}/page")),
    );
    assert!(meow_net::certificate_accepted(
        "127.0.0.5",
        port_of(&accepted)
    ));
    assert!(!meow_net::certificate_accepted(
        "127.0.0.5",
        port_of(&other)
    ));

    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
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
    let tmp = TmpDir::new("certificate");
    let base = serve("127.0.0.6", b"<title>pinned</title><p>hi</p>");
    // A self-signed fixture can never be learned from (8.1), so seed the entry a verified https load
    // would have left behind: the state this test is about, not the way it was reached.
    meow_net::hsts_seed("127.0.0.6", 3600);
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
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

/// D81, tighter: the exception is for the certificate the page showed, not for whatever the server
/// presents later. The same host:port serves a different self-signed certificate — another network,
/// another MITM — and that one must be refused, not accepted silently under the first one's exception.
#[test]
fn an_accepted_certificate_does_not_cover_a_different_certificate_for_that_server() {
    let tmp = TmpDir::new("certificate");
    let first = TlsServer::start(
        "127.0.0.7",
        0,
        include_bytes!("fixtures/cert.der"),
        include_bytes!("fixtures/key.der"),
        b"<title>first page</title><p>hello</p>",
    );
    let port = first.port();
    let url = format!("{}/page", first.base);
    // The failure the page is built from names the certificate the server presented: the fixture's
    // own SHA-256. That is what "Continue anyway" binds to.
    let refused = meow_net::load_document(&url).expect_err("a self-signed certificate");
    let failure =
        meow_net::certificate_failure(&refused).expect("a certificate failure, not another error");
    assert_eq!(failure.host, "127.0.0.7");
    assert_eq!(
        failure.fingerprint,
        Some([
            0x69, 0xd6, 0x2a, 0x44, 0xff, 0x17, 0xb3, 0x54, 0xa1, 0xfc, 0x6b, 0xcd, 0xa3, 0x06,
            0x65, 0xf7, 0x19, 0x6f, 0x89, 0xb5, 0x4f, 0x0a, 0x97, 0x0d, 0xd0, 0xa4, 0x0e, 0x6e,
            0xb0, 0xd5, 0x0c, 0x3e,
        ]),
        "the certificate page must name the certificate it is about"
    );

    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let pending = nav
        .enter(&url)
        .certificate
        .clone()
        .expect("a certificate failure says what it is about");
    assert_eq!(pending.host, "127.0.0.7");
    let loaded = nav.certificate_continue(&pending);
    assert!(
        !loaded.failed,
        "the accepted host still failed: {}",
        loaded.html
    );
    assert!(loaded.html.contains("hello"), "{}", loaded.html);
    assert!(meow_net::certificate_accepted("127.0.0.7", port));

    // A different certificate, from a different key, on the same host and port.
    drop(first);
    let second = TlsServer::start(
        "127.0.0.7",
        port,
        include_bytes!("fixtures/cert2.der"),
        include_bytes!("fixtures/key2.der"),
        b"<title>second page</title><p>other</p>",
    );
    assert_eq!(second.port(), port);

    let page = nav.enter(&url);
    assert!(
        page.failed,
        "a different certificate for the accepted server loaded silently: {}",
        page.html
    );
    assert!(
        page.html.contains("Continue anyway"),
        "the second certificate got no page of its own: {}",
        page.html
    );
    assert!(
        meow_net::load_document(&url).is_err(),
        "the second certificate rode the first one's exception"
    );
}

/// D177: a cross-site form POST to a host whose certificate the user accepted files the response's
/// cookie into that host's own jar (D81), never into the jar verified connections use. Otherwise the
/// unverified server's cookie reaches the same host over plain http, where cookies ignore the port and
/// the scheme.
#[test]
fn a_cross_site_form_post_files_an_accepted_hosts_cookie_into_its_own_jar() {
    fn respond(path: &str, cookie: &str) -> Vec<u8> {
        let sso = path == "/sso";
        let headers = if sso { "Set-Cookie: planted=1\r\n" } else { "" };
        let body = if sso {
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
    let base = serve_paths("127.0.0.21", Box::leak(Box::new(respond)));
    meow_net::accept_certificate(
        "127.0.0.21",
        port_of(&base),
        &shown_certificate(&format!("{base}/sso")),
    );

    // The same host over plain http: a cookie filed into the verified jar shows up here.
    let plain = TcpListener::bind("127.0.0.21:0").expect("bind plain loopback");
    let plain_port = plain.local_addr().expect("a bound address").port();
    thread::spawn(move || {
        for stream in plain.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let Ok(read) = socket.read(&mut request) else {
                continue;
            };
            let request = String::from_utf8_lossy(&request[..read]);
            let cookie = request
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.trim()
                        .eq_ignore_ascii_case("cookie")
                        .then(|| value.trim())
                })
                .unwrap_or("");
            let body = format!("check[cookie: {cookie}]");
            let out = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(out.as_bytes());
        }
    });

    // A hostile page on another site auto-submits its form to the accepted (unverified) host.
    meow_net::post_for(
        "http://127.0.0.1/form",
        &format!("{base}/sso"),
        "application/x-www-form-urlencoded",
        b"x",
    )
    .expect("the certificate is accepted, so the POST runs");

    let shared = meow_net::load_document(&format!("http://127.0.0.21:{plain_port}/check"))
        .expect("the plain server answers");
    assert!(
        !String::from_utf8_lossy(&shared.loaded.bytes).contains("planted=1"),
        "the accepted host's cookie reached the verified jar: {}",
        String::from_utf8_lossy(&shared.loaded.bytes)
    );
    let own = meow_net::load_document(&format!("{base}/check")).expect("the accepted host loads");
    assert!(
        String::from_utf8_lossy(&own.loaded.bytes).contains("planted=1"),
        "the accepted host's own jar lost the response's cookie: {}",
        String::from_utf8_lossy(&own.loaded.bytes)
    );
}
