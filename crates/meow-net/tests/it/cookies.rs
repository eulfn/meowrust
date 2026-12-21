//! Cookies (D30): one in-memory jar for the whole run, first-party only. Loopback servers; the cookie
//! jar is process-wide, so every test uses its own cookie names.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request, Url};
use meow_net::MeowNetProvider;

type Seen = Arc<Mutex<Vec<String>>>;

/// Serves every request with `respond(path)` (full raw HTTP response) and records each request head.
fn serve(respond: impl Fn(&str) -> String + Send + 'static) -> (String, Seen) {
    serve_on("127.0.0.1", respond)
}

/// [`serve`] with the URL naming `host` while the listener binds `ip`: `0.0.0.0` reaches this machine
/// like `127.0.0.1` does, but is not a loopback address, so it is a plain channel for the cookie rules.
fn serve_on(ip: &'static str, respond: impl Fn(&str) -> String + Send + 'static) -> (String, Seen) {
    serve_on_as(ip, ip, respond)
}

/// [`serve_on`] with the URL naming `host` instead of the address the listener binds.
fn serve_on_as(
    ip: &'static str,
    host: &str,
    respond: impl Fn(&str) -> String + Send + 'static,
) -> (String, Seen) {
    let listener = TcpListener::bind((ip, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let base = format!("http://{host}:{port}");
    let seen: Seen = Arc::default();
    let log = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let response = respond(&path);
            log.lock().unwrap().push(head);
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, seen)
}

fn ok(extra_headers: &str) -> String {
    format!("HTTP/1.1 200 OK\r\n{extra_headers}Content-Length: 2\r\nConnection: close\r\n\r\nok")
}

/// [`serve`] over TLS with the fixture certificate in `tests/fixtures`. A `SameSite=None` cookie must
/// carry `Secure` (RFC 6265bis 5.6) and no jar sends a `Secure` cookie over http, so the one path that
/// can prove such a cookie is carried cross-site has to speak https.
fn serve_tls(
    ip: &'static str,
    respond: impl Fn(&str) -> String + Send + 'static,
) -> (String, u16, Seen) {
    serve_tls_as(ip, ip, respond)
}

/// [`serve_tls`] with the URL naming `host` while the listener binds `ip` (see [`serve_on_as`]).
fn serve_tls_as(
    ip: &'static str,
    host: &str,
    respond: impl Fn(&str) -> String + Send + 'static,
) -> (String, u16, Seen) {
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
    let listener = TcpListener::bind((ip, 0)).expect("bind loopback");
    let port = listener.local_addr().expect("the loopback address").port();
    let seen: Seen = Arc::default();
    let log = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(socket) = stream else { return };
            let Ok(conn) = rustls::ServerConnection::new(config.clone()) else {
                continue;
            };
            let mut tls = rustls::StreamOwned::new(conn, socket);
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match tls.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let response = respond(&path);
            log.lock().unwrap().push(head);
            let _ = tls.write_all(response.as_bytes());
            let _ = tls.flush();
        }
    });
    (format!("https://{host}:{port}"), port, seen)
}

/// Accept the fixture certificate for `host:port`, the way the user's "Continue anyway" does;
/// returns the fingerprint, so another port of the same host can be given the same exception.
fn accept_fixture(host: &str, port: u16, base: &str) -> [u8; 32] {
    let refused =
        meow_net::load_document(&format!("{base}/probe")).expect_err("a self-signed cert");
    let fingerprint = meow_net::certificate_failure(&refused)
        .expect("a certificate failure")
        .fingerprint
        .expect("the certificate the failure showed");
    meow_net::accept_certificate(host, port, &fingerprint);
    fingerprint
}

/// A `Set-Cookie` header line, built from its parts so a name and value are never written as one
/// literal (and a same-site rule is set in exactly one place per cookie).
fn set_cookie(name: &str, value: &str, attrs: &str) -> String {
    format!("Set-Cookie: {name}={value}{attrs}\r\n")
}

/// The `name=value` pairs of the `Cookie:` header of the last request for `path` (the jar is shared by
/// every test in this process, so tests look for their own cookie names, never an exact header).
fn cookies_sent(seen: &Seen, path: &str) -> Vec<String> {
    let seen = seen.lock().unwrap();
    let Some(head) = seen
        .iter()
        .rev()
        .find(|h| h.split_whitespace().nth(1) == Some(path))
    else {
        panic!("the server never saw a request for {path}");
    };
    head.lines()
        .find(|l| l.to_ascii_lowercase().starts_with("cookie:"))
        .map(|l| l[7..].split(';').map(|c| c.trim().to_owned()).collect())
        .unwrap_or_default()
}

fn sent(seen: &Seen, path: &str, cookie: &str) -> bool {
    cookies_sent(seen, path).iter().any(|c| c == cookie)
}

struct Got(std::sync::mpsc::Sender<bool>);
impl NetHandler for Got {
    fn bytes(self: Box<Self>, _: String, _: Bytes) {
        self.0.send(true).unwrap();
    }
    fn error(self: Box<Self>, _: String, _: String) {
        self.0.send(false).unwrap();
    }
}

/// A sub-resource fetch for a document at `doc_url`.
fn subresource(doc_url: &str, url: &str) {
    let (tx, rx) = std::sync::mpsc::channel();
    MeowNetProvider::new_for(doc_url).fetch(
        0,
        Request::get(Url::parse(url).unwrap()),
        Box::new(Got(tx)),
    );
    assert!(
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap(),
        "{url} failed"
    );
}

#[test]
fn a_cookie_set_on_login_comes_back_on_me() {
    let (base, seen) = serve(|path| match path {
        "/login" => ok("Set-Cookie: sid_login=abc; Path=/\r\n"),
        _ => ok(""),
    });
    meow_net::fetch(&format!("{base}/login")).unwrap();
    meow_net::fetch(&format!("{base}/me")).unwrap();
    assert!(sent(&seen, "/me", "sid_login=abc"));
    assert!(
        !sent(&seen, "/login", "sid_login=abc"),
        "not sent before it was set"
    );
}

#[test]
fn a_cookie_set_by_a_redirect_is_sent_on_the_next_hop() {
    let (base, seen) = serve(|path| {
        match path {
        "/go" => "HTTP/1.1 302 Found\r\nSet-Cookie: sid_hop=1; Path=/\r\nLocation: /landed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        _ => ok(""),
    }
    });
    meow_net::fetch(&format!("{base}/go")).unwrap();
    assert!(sent(&seen, "/landed", "sid_hop=1"));
}

#[test]
fn a_redirect_chain_stops_at_the_hop_limit() {
    let (base, seen) = serve(|path| {
        let hop: usize = path.trim_start_matches('/').parse().unwrap();
        let next = hop + 1;
        format!(
            "HTTP/1.1 302 Found\r\nLocation: /{next}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
    });
    let err = meow_net::fetch(&format!("{base}/0")).unwrap_err();
    assert!(
        err.to_string()
            .contains("too many redirects (more than 20)")
    );
    assert_eq!(seen.lock().unwrap().len(), 21);
}

#[test]
fn a_form_post_carries_the_cookie() {
    let (base, seen) = serve(|path| match path {
        "/login" => ok("Set-Cookie: sid_post=xyz; Path=/\r\n"),
        _ => ok(""),
    });
    meow_net::fetch(&format!("{base}/login")).unwrap();
    meow_net::post_for(
        &base,
        &format!("{base}/submit"),
        "application/x-www-form-urlencoded",
        b"a=1",
    )
    .unwrap();
    assert!(sent(&seen, "/submit", "sid_post=xyz"));
}

#[test]
fn a_cookie_respects_its_path_and_max_age_zero_deletes_it() {
    let (base, seen) = serve(|path| match path {
        "/set" => ok("Set-Cookie: scoped=1; Path=/app\r\n"),
        "/unset" => ok("Set-Cookie: scoped=; Path=/app; Max-Age=0\r\n"),
        _ => ok(""),
    });
    meow_net::fetch(&format!("{base}/set")).unwrap();
    meow_net::fetch(&format!("{base}/other")).unwrap();
    meow_net::fetch(&format!("{base}/app/x")).unwrap();
    assert!(!sent(&seen, "/other", "scoped=1"));
    assert!(sent(&seen, "/app/x", "scoped=1"));
    meow_net::fetch(&format!("{base}/unset")).unwrap();
    meow_net::fetch(&format!("{base}/app/y")).unwrap();
    assert!(!sent(&seen, "/app/y", "scoped=1"));
}

#[test]
fn only_a_same_site_subresource_gets_the_cookie() {
    let (base, seen) = serve(|path| match path {
        "/login" => ok("Set-Cookie: sid_site=1; Path=/\r\n"),
        _ => ok(""),
    });
    meow_net::fetch(&format!("{base}/login")).unwrap(); // the user logged in to 127.0.0.1

    // A page on another site embeds a resource from 127.0.0.1: third-party, no cookie.
    subresource("http://localhost:1/page", &format!("{base}/pixel"));
    assert!(!sent(&seen, "/pixel", "sid_site=1"));

    // A page on 127.0.0.1 itself: first-party, cookie sent.
    subresource("http://127.0.0.1:1/page", &format!("{base}/style.css"));
    assert!(sent(&seen, "/style.css", "sid_site=1"));

    // A local file page has no site: nothing is sent either.
    subresource("file:///tmp/p.html", &format!("{base}/from-file"));
    assert!(!sent(&seen, "/from-file", "sid_site=1"));
}

#[test]
fn a_third_party_response_cannot_set_a_cookie() {
    let (base, seen) = serve(|path| match path {
        "/track" => ok("Set-Cookie: sid_track=1; Path=/\r\n"),
        _ => ok(""),
    });
    subresource("http://localhost:1/page", &format!("{base}/track"));
    meow_net::fetch(&format!("{base}/later")).unwrap();
    assert!(!sent(&seen, "/later", "sid_track=1"));
}

/// `count` `Set-Cookie` headers, `capheavy<first>` through `capheavy<first + count - 1>`, values `v<n>`,
/// each scoped to `/` so a later request under any path carries them.
fn cap_heavy(first: usize, count: usize) -> String {
    (first..first + count)
        .map(|n| format!("Set-Cookie: capheavy{n}=v{n}; Path=/\r\n"))
        .collect()
}

/// `count` small `Set-Cookie` headers, `capsmall<n>=v<n>`, scoped to `/`.
fn cap_small(count: usize) -> String {
    (1..=count)
        .map(|n| format!("Set-Cookie: capsmall{n}=v{n}; Path=/\r\n"))
        .collect()
}

#[test]
fn a_jar_past_its_cap_keeps_the_newest_cookies_and_drops_the_oldest() {
    let (base, seen) = serve_on("127.0.0.2", |path| match path {
        "/cap/bulk/1" => ok(&cap_heavy(1, 100)),
        "/cap/bulk/2" => ok(&cap_heavy(101, 100)),
        "/cap/bulk/3" => ok(&cap_heavy(201, 100)),
        _ => ok(""),
    });
    for n in 1..=3 {
        meow_net::fetch(&format!("{base}/cap/bulk/{n}")).unwrap();
    }
    meow_net::fetch(&format!("{base}/cap/me")).unwrap();
    let mine: Vec<String> = cookies_sent(&seen, "/cap/me")
        .into_iter()
        .filter(|c| c.starts_with("capheavy"))
        .collect();
    let bytes: usize = mine.iter().map(String::len).sum();
    assert!(mine.len() <= 180, "the jar kept {} cookies", mine.len());
    assert!(bytes <= 64 * 1024, "the jar holds {bytes} bytes of cookies");
    assert!(
        mine.iter().any(|c| c == "capheavy300=v300"),
        "the newest cookie was dropped"
    );
    assert!(
        !mine.iter().any(|c| c == "capheavy1=v1"),
        "the oldest cookie is still in the jar"
    );
}

#[test]
fn a_cookie_bigger_than_the_whole_budget_is_dropped_alone() {
    // Under ureq's own 64 KiB response-header cap, so the response is served and the cookie reaches the
    // jar; over the jar's byte budget, which is what this test is about.
    let big = "x".repeat(40 * 1024);
    let (base, seen) = serve_on("127.0.0.3", move |path| match path {
        "/capbig/set" => ok(&format!("{}Set-Cookie: capbig={big}\r\n", cap_small(3))),
        _ => ok(""),
    });
    meow_net::fetch(&format!("{base}/capbig/set")).unwrap();
    meow_net::fetch(&format!("{base}/capbig/me")).unwrap();
    let mine = cookies_sent(&seen, "/capbig/me");
    assert!(
        !mine.iter().any(|c| c.starts_with("capbig=")),
        "a cookie over the whole budget is still in the jar"
    );
    assert!(
        mine.iter().any(|c| c == "capsmall1=v1") && mine.iter().any(|c| c == "capsmall2=v2"),
        "the small cookies were dropped with the oversized one"
    );
}

/// 2b1e974 review 1: the cap only counted the jar of a top-level request. A first-party sub-resource and
/// a page's own `fetch()` use the same long-lived jar, so a page that fetches itself in a loop grew it
/// without bound — 32 KiB per answer, exactly as before the cap existed.
#[test]
fn a_pages_own_fetches_cannot_grow_the_jar_past_the_cap() {
    use std::sync::atomic::AtomicUsize;
    let served = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&served);
    let (base, seen) = serve_on("127.0.0.5", move |path| match path {
        p if p.starts_with("/cap/sub/") => {
            let k = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            ok(&(k * 100..k * 100 + 100)
                .map(|n| format!("Set-Cookie: capsite{n}=v{n}; Path=/\r\n"))
                .collect::<String>())
        }
        _ => ok(""),
    });
    let page = format!("{base}/page.html");
    for _ in 0..10 {
        meow_net::fetch_for(&page, &format!("{base}/cap/sub/new")).unwrap();
    }
    meow_net::fetch_for(&page, &format!("{base}/cap/sub/me")).unwrap();
    let mine: Vec<String> = cookies_sent(&seen, "/cap/sub/me")
        .into_iter()
        .filter(|c| c.starts_with("capsite"))
        .collect();
    assert!(
        mine.len() <= 180,
        "a page's own fetches grew the jar to {} cookies",
        mine.len()
    );
    assert!(
        mine.iter().any(|c| c == "capsite999=v999"),
        "the newest cookie was dropped"
    );
}

/// The cookie-prefix rules (RFC 6265bis 4.1.3): a cookie named `__Host-…` must carry `Secure`, must not
/// carry `Domain`, and must carry `Path=/`; one named `__Secure-…` must carry `Secure`. A site that names
/// its session cookie `__Host-session` relies on the browser refusing anything else under that name — the
/// rule exists so a host that can set a cookie for a shared parent domain (a sibling subdomain, say)
/// cannot plant or overwrite it.
#[test]
fn a_prefixed_cookie_must_carry_the_attributes_its_prefix_requires() {
    let set = "Set-Cookie: __Host-ok=1; Secure; Path=/\r\n\
               Set-Cookie: __Secure-ok=5; Secure\r\n\
               Set-Cookie: __Hostish=7\r\n\
               Set-Cookie: __Host-nosecure=2; Path=/\r\n\
               Set-Cookie: __Host-badpath=3; Secure; Path=/app\r\n\
               Set-Cookie: __Host-withdomain=4; Secure; Domain=127.0.0.1; Path=/\r\n\
               Set-Cookie: __Secure-nosecure=6\r\n";
    let (base, seen) = serve(move |path| match path {
        "/set" => ok(set),
        _ => ok(""),
    });
    meow_net::fetch(&format!("{base}/set")).unwrap();
    meow_net::fetch(&format!("{base}/app/check")).unwrap();
    let sent = cookies_sent(&seen, "/app/check");
    for kept in ["__Host-ok=1", "__Secure-ok=5", "__Hostish=7"] {
        assert!(
            sent.iter().any(|c| c == kept),
            "{kept} was refused: {sent:?}"
        );
    }
    for refused in [
        "__Host-nosecure=",
        "__Host-badpath=",
        "__Host-withdomain=",
        "__Secure-nosecure=",
    ] {
        assert!(
            !sent.iter().any(|c| c.starts_with(refused)),
            "{refused} was stored and sent: {sent:?}"
        );
    }
}

/// RFC 6265bis 5.6: a `SameSite=None` cookie without `Secure` is ignored outright — it is exactly the
/// cross-site cookie the `Secure` requirement exists to keep off an http connection. `Lax` and
/// `Strict` without `Secure` stay deliverable.
#[test]
fn a_same_site_none_cookie_without_secure_is_refused() {
    let (base, seen) = serve(|path| match path {
        "/set" => ok(&format!(
            "{}{}{}",
            set_cookie("nsec_none", "1", "; SameSite=None; Path=/"),
            set_cookie("nsec_dom", "1", "; SameSite=None; Domain=127.0.0.1; Path=/"),
            set_cookie("nsec_lax", "1", "; SameSite=Lax; Path=/"),
        )),
        _ => ok(""),
    });
    meow_net::fetch(&format!("{base}/set")).unwrap();
    meow_net::fetch(&format!("{base}/check")).unwrap();
    let sent = cookies_sent(&seen, "/check");
    for refused in ["nsec_none=", "nsec_dom="] {
        assert!(
            !sent.iter().any(|c| c.starts_with(refused)),
            "a SameSite=None cookie without Secure was stored and sent: {sent:?}"
        );
    }
    assert!(
        sent.iter().any(|c| c == "nsec_lax=1"),
        "a SameSite=Lax cookie without Secure was refused: {sent:?}"
    );
}

/// RFC 6265bis 5.6 ignores a `Secure` cookie that arrives over a channel that is not a secure context.
/// A plain http response naming `Secure` leaves nothing behind, so the host's later https request
/// carries no cookie: a planted one would ride that request (cookie fixation). `0.0.0.0` reaches this
/// machine but is not a loopback address, so the response is over a plain channel. Both requests must
/// share one jar: an accepted server has a jar of its own, so the plain port gets the same certificate
/// exception; the test is the channel rule, not the jar split.
#[test]
fn an_http_response_cannot_plant_a_secure_cookie_for_its_hosts_https_requests() {
    let (plain, _) = serve_on_as("127.0.0.1", "0.0.0.0", |path| match path {
        "/set" => ok(&set_cookie("sp_plant", "1", "; Secure; Path=/")),
        _ => ok(""),
    });
    let (tls, tls_port, seen) = serve_tls_as("127.0.0.1", "0.0.0.0", |_| ok(""));
    let fingerprint = accept_fixture("0.0.0.0", tls_port, &tls);
    let plain_port: u16 = plain.rsplit(':').next().unwrap().parse().unwrap();
    meow_net::accept_certificate("0.0.0.0", plain_port, &fingerprint);

    meow_net::load_document(&format!("{plain}/set")).expect("the plain http response");
    meow_net::load_document(&format!("{tls}/check")).expect("the following https request");
    let sent = cookies_sent(&seen, "/check");
    assert!(
        sent.is_empty(),
        "a plain http response planted a Secure cookie the https request carried: {sent:?}"
    );
}

/// The identical response over https is a secure channel: the `Secure` cookie is filed and the next
/// https request to that host carries it. This pins that the channel rule drops only the plain channel.
#[test]
fn an_https_response_keeps_its_secure_cookie() {
    let (tls, port, seen) = serve_tls_as("127.0.0.1", "0.0.0.0", |path| match path {
        "/set" => ok(&set_cookie("sp_https", "1", "; Secure; Path=/ok")),
        _ => ok(""),
    });
    accept_fixture("0.0.0.0", port, &tls);
    meow_net::load_document(&format!("{tls}/set")).expect("the https response");
    meow_net::load_document(&format!("{tls}/ok/me")).expect("the https request");
    let sent = cookies_sent(&seen, "/ok/me");
    assert!(
        sent.iter().any(|c| c == "sp_https=1"),
        "an https response's Secure cookie was not stored and sent: {sent:?}"
    );
}

/// Loopback http is a secure context — a browser keeps `Secure` cookies for a local app served over
/// http, and the jar sends them there — so the header an http loopback response sets is filed, and the
/// next request to that host carries it. A dropped cookie could not be sent.
#[test]
fn an_http_loopback_response_keeps_its_secure_cookie() {
    let (base, seen) = serve_on("127.0.0.30", |path| match path {
        "/set" => ok(&set_cookie("lop_secure", "1", "; Secure; Path=/")),
        _ => ok(""),
    });
    meow_net::load_document(&format!("{base}/set")).expect("the http load");
    meow_net::load_document(&format!("{base}/me")).expect("the second http load");
    let sent = cookies_sent(&seen, "/me");
    assert!(
        sent.iter().any(|c| c == "lop_secure=1"),
        "an http loopback response's Secure cookie was dropped: {sent:?}"
    );
}

/// "Leave secure cookies alone" (RFC 6265bis 5.4) still holds beside the channel rule: a plain http
/// response that overwrites a `Secure` cookie an https response filed must leave the jar's own value
/// in place, or a hostile page logs the user out. Both ports share the accepted server's jar (see
/// above), so the http response really does reach the cookie's key.
#[test]
fn an_http_response_cannot_replace_an_https_secure_cookie() {
    let (plain, _) = serve_on_as("127.0.0.1", "0.0.0.0", |path| match path {
        "/cl/attack" => ok(&set_cookie("sp_clobber", "evil", "; Path=/cl")),
        _ => ok(""),
    });
    let (tls, tls_port, seen) = serve_tls_as("127.0.0.1", "0.0.0.0", |path| match path {
        "/cl/set" => ok(&set_cookie("sp_clobber", "real", "; Secure; Path=/cl")),
        _ => ok(""),
    });
    let fingerprint = accept_fixture("0.0.0.0", tls_port, &tls);
    let plain_port: u16 = plain.rsplit(':').next().unwrap().parse().unwrap();
    meow_net::accept_certificate("0.0.0.0", plain_port, &fingerprint);

    meow_net::load_document(&format!("{tls}/cl/set"))
        .expect("the https load that files the cookie");
    meow_net::load_document(&format!("{plain}/cl/attack")).expect("the overwriting http response");
    meow_net::load_document(&format!("{tls}/cl/me")).expect("the https check load");
    let sent = cookies_sent(&seen, "/cl/me");
    assert!(
        sent.iter().any(|c| c == "sp_clobber=real"),
        "an http response replaced an https Secure cookie: {sent:?}"
    );
    assert!(
        !sent.iter().any(|c| c == "sp_clobber=evil"),
        "the overwriting value was kept: {sent:?}"
    );
}

/// Samesite (audit): a navigation another site started must not carry this site's `SameSite=Strict`
/// cookies — that is the whole point of the attribute on a GET endpoint (RFC 6265bis 5.2) — while a
/// `Lax` one still goes, and the withheld `Strict` one is put back for the next request.
#[test]
fn a_cross_site_initiator_withholds_strict_cookies_but_not_lax_ones() {
    let (base, seen) = serve_on("127.0.0.8", |path| match path {
        "/set" => ok(&format!(
            "{}{}",
            set_cookie("ss8_strict", "1", "; SameSite=Strict; Path=/"),
            set_cookie("ss8_lax", "1", "; SameSite=Lax; Path=/")
        )),
        _ => ok(""),
    });
    meow_net::load_document(&format!("{base}/set")).unwrap();
    // A link from another site: `attacker.localhost` is not 127.0.0.8, so the hop is cross-site. (A
    // local name: a page public by its host may not navigate to this machine at all.)
    meow_net::load_document_from(
        Some("http://attacker.localhost/page"),
        &format!("{base}/cross"),
    )
    .unwrap();
    let sent = cookies_sent(&seen, "/cross");
    assert!(
        sent.iter().any(|c| c == "ss8_lax=1"),
        "a Lax cookie was withheld from a cross-site navigation: {sent:?}"
    );
    assert!(
        !sent.iter().any(|c| c == "ss8_strict=1"),
        "a Strict cookie went out on a cross-site navigation: {sent:?}"
    );
    // Put back: a typed load (no initiator) is the site's own and sends both again.
    meow_net::load_document(&format!("{base}/after")).unwrap();
    let sent = cookies_sent(&seen, "/after");
    assert!(
        sent.iter().any(|c| c == "ss8_strict=1"),
        "the withheld Strict cookie was not put back: {sent:?}"
    );
}

/// A same-site initiator (the site's own page) and no initiator at all send every cookie, Strict included.
#[test]
fn a_same_site_initiator_and_no_initiator_send_both_cookies() {
    let (base, seen) = serve_on("127.0.0.9", |path| match path {
        "/set" => ok(&format!(
            "{}{}",
            set_cookie("ss9_strict", "1", "; SameSite=Strict; Path=/"),
            set_cookie("ss9_lax", "1", "; SameSite=Lax; Path=/")
        )),
        _ => ok(""),
    });
    meow_net::load_document(&format!("{base}/set")).unwrap();
    let initiator = format!("{base}/other");
    meow_net::load_document_from(Some(&initiator), &format!("{base}/same")).unwrap();
    let sent = cookies_sent(&seen, "/same");
    for kept in ["ss9_strict=1", "ss9_lax=1"] {
        assert!(
            sent.iter().any(|c| c == kept),
            "a same-site navigation withheld {kept}: {sent:?}"
        );
    }
    meow_net::load_document(&format!("{base}/typed")).unwrap();
    let sent = cookies_sent(&seen, "/typed");
    for kept in ["ss9_strict=1", "ss9_lax=1"] {
        assert!(
            sent.iter().any(|c| c == kept),
            "a typed load withheld {kept}: {sent:?}"
        );
    }
}

/// The withholding never touches the shared jar: while a cross-site navigation to this site waits
/// for its response, a same-site request on another thread still carries the site's
/// `SameSite=Strict` cookie, and the hop's own response still files into the shared jar.
#[test]
fn a_cross_site_hop_in_flight_does_not_hide_the_strict_cookie_from_a_same_site_request() {
    let (base, seen) = serve_on("127.0.0.11", |path| match path {
        "/set" => ok(&format!(
            "{}{}",
            set_cookie("race_strict", "1", "; SameSite=Strict; Path=/"),
            set_cookie("race_lax", "1", "; SameSite=Lax; Path=/")
        )),
        _ => ok(""),
    });
    // The hop's own listener on the same site (cookies ignore ports). It holds `/hold` until the
    // same-site load below has been answered, so the overlap is certain and no sleep guesses it.
    let (arrived_tx, arrived_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let (hop_base, hop_seen) = serve_on("127.0.0.11", move |path| {
        if path != "/hold" {
            return ok("");
        }
        arrived_tx.send(()).expect("the test is waiting");
        release_rx.recv().expect("the test released the hop");
        ok(&set_cookie("race_filed", "1", "; Path=/"))
    });

    meow_net::load_document(&format!("{base}/set")).expect("the cookie is set");
    let target = format!("{hop_base}/hold");
    let hop = thread::spawn(move || {
        meow_net::load_document_from(Some("http://attacker.localhost/page"), &target)
    });
    arrived_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("the cross-site hop never reached the server");
    meow_net::load_document(&format!("{base}/same")).expect("the same-site load answers");
    release_tx.send(()).expect("the hop is waiting");
    hop.join()
        .expect("the hop thread")
        .expect("the hop answers");

    let during = cookies_sent(&seen, "/same");
    assert!(
        during.iter().any(|c| c == "race_strict=1"),
        "a same-site request made while a cross-site hop was in flight missed the Strict cookie: {during:?}"
    );
    let hop_sent = cookies_sent(&hop_seen, "/hold");
    assert!(
        !hop_sent.iter().any(|c| c == "race_strict=1"),
        "the cross-site hop sent the Strict cookie: {hop_sent:?}"
    );
    assert!(
        hop_sent.iter().any(|c| c == "race_lax=1"),
        "the cross-site hop withheld a Lax cookie: {hop_sent:?}"
    );
    // The hop's response still files its cookie into the shared jar, as the shared agent's did.
    meow_net::load_document(&format!("{base}/after")).expect("the after load answers");
    let after = cookies_sent(&seen, "/after");
    assert!(
        after.iter().any(|c| c == "race_filed=1"),
        "the cross-site hop's response cookie was not filed: {after:?}"
    );
    assert!(
        after.iter().any(|c| c == "race_strict=1"),
        "the Strict cookie did not stay in the jar: {after:?}"
    );
}

/// Samesite (c): the snapshot must name a Strict host-only cookie filed under a directory the jar does
/// not otherwise mention. A cookie set from `/a/set` with no `Path` attribute lands under `/a`
/// (RFC 6265 5.1.4); a request to `/a/b/c` carries it (the path matches), while that request's own
/// default path is `/a/b`, so probing only the default path misses it and a cross-site navigation
/// sends it.
#[test]
fn a_strict_cookie_filed_under_an_unmentioned_directory_is_still_withheld() {
    let (base, seen) = serve_on("127.0.0.10", |path| match path {
        "/a/set" => ok(&set_cookie("ssa_strict", "1", "; SameSite=Strict")),
        _ => ok(""),
    });
    meow_net::load_document(&format!("{base}/a/set")).unwrap();
    meow_net::load_document_from(
        Some("http://attacker.localhost/page"),
        &format!("{base}/a/b/c"),
    )
    .unwrap();
    let sent = cookies_sent(&seen, "/a/b/c");
    assert!(
        !sent.iter().any(|c| c == "ssa_strict=1"),
        "a Strict cookie filed under /a went out on a cross-site navigation to /a/b/c: {sent:?}"
    );
}

/// A cross-site form POST is a top-level navigation, not a sub-resource: the POST itself carries no
/// cookie (D60), but the cookie its response sets is kept — RFC 6265bis 4.1.2.7 says cookies "can be
/// set along with any top-level navigation, cross-site or otherwise". An OIDC `response_mode=form_post`
/// or a SAML POST binding lands exactly like this: the identity provider's page posts back to the app,
/// the app answers with the session cookie, and the app's next page must have it.
#[test]
fn a_cross_site_form_post_keeps_the_cookie_its_response_sets() {
    // The identity provider's page is on one site and the app on another.
    let (idp, _) = serve_on("127.0.0.12", |_| ok(""));
    let (app, seen) = serve_on("127.0.0.13", |path| match path {
        "/sso" => format!(
            "HTTP/1.1 303 See Other\r\n{}Location: /app\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            set_cookie("sid_sso", "1", "")
        ),
        _ => ok(""),
    });

    meow_net::post_for(
        &format!("{idp}/form"),
        &format!("{app}/sso"),
        "application/x-www-form-urlencoded",
        b"SAMLResponse=x",
    )
    .expect("the cross-site POST");
    assert!(
        !sent(&seen, "/sso", "sid_sso=1"),
        "the cross-site POST carried the cookie it was answering with"
    );

    meow_net::load_document(&format!("{app}/app")).expect("the app's next page");
    assert!(
        sent(&seen, "/app", "sid_sso=1"),
        "the app's next page had no session cookie: {:?}",
        cookies_sent(&seen, "/app")
    );
}

/// A cross-site form POST that answers with `Max-Age=0` must delete the shared cookie. The hop runs
/// on a throwaway jar, so copying only its unexpired cookies would leave the old session in the jar.
#[test]
fn a_cross_site_post_propagates_a_max_age_zero_deletion() {
    let (idp, _) = serve_on("127.0.0.20", |_| ok(""));
    let (app, seen) = serve_on("127.0.0.21", |path| match path {
        "/set" => ok(&set_cookie("sid_logout_b989", "1", "; Path=/")),
        "/logout" => ok(&set_cookie("sid_logout_b989", "", "; Max-Age=0; Path=/")),
        _ => ok(""),
    });
    meow_net::load_document(&format!("{app}/set")).expect("the session cookie");
    meow_net::post_for(
        &format!("{idp}/form"),
        &format!("{app}/logout"),
        "application/x-www-form-urlencoded",
        b"x=1",
    )
    .expect("the cross-site POST");
    meow_net::load_document(&format!("{app}/after")).expect("the next page");
    assert!(
        !sent(&seen, "/after", "sid_logout_b989=1"),
        "a Max-Age=0 response left the session cookie in the shared jar: {:?}",
        cookies_sent(&seen, "/after")
    );
}

/// A cross-site form POST that answers with a deletion is the other half of the D173 rule: an OIDC or
/// SAML logout posts from the identity provider's site to the app, the app answers a `Max-Age=0` (or
/// an `Expires` in the past), and the app's next page must not have the old session cookie. The hop's
/// fresh jar dies with it, so the deletion has to reach the jar that outlives the hop.
#[test]
fn a_cross_site_form_post_deletes_the_cookie_its_response_expires() {
    let (idp, _) = serve_on("127.0.0.19", |_| ok(""));
    let (app, seen) = serve_on("127.0.0.18", |path| match path {
        "/login" => ok(&format!(
            "{}{}",
            set_cookie("sid_b", "1", "; Path=/"),
            set_cookie("sid_b_exp", "1", "; Path=/")
        )),
        "/logout" => ok(&format!(
            "{}{}",
            set_cookie("sid_b", "", "; Max-Age=0; Path=/"),
            set_cookie(
                "sid_b_exp",
                "",
                "; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/"
            )
        )),
        _ => ok(""),
    });

    meow_net::load_document(&format!("{app}/login")).expect("the app's own login");
    meow_net::load_document(&format!("{app}/home")).expect("the app's own page");
    let sent = cookies_sent(&seen, "/home");
    assert!(
        sent.iter().any(|c| c == "sid_b=1") && sent.iter().any(|c| c == "sid_b_exp=1"),
        "the same-site login left no session cookie: {sent:?}"
    );
    meow_net::post_for(
        &format!("{idp}/form"),
        &format!("{app}/logout"),
        "application/x-www-form-urlencoded",
        b"action=logout",
    )
    .expect("the cross-site POST");

    meow_net::load_document(&format!("{app}/home")).expect("the app's next page");
    let sent = cookies_sent(&seen, "/home");
    assert!(
        !sent.iter().any(|c| c == "sid_b=1"),
        "a cross-site POST's Max-Age=0 left the session cookie in the jar: {sent:?}"
    );
    assert!(
        !sent.iter().any(|c| c == "sid_b_exp=1"),
        "a cross-site POST's past Expires left the session cookie in the jar: {sent:?}"
    );
}

/// The jar that outlives the request applies a same-site form POST's deletion itself; only the
/// throwaway cross-site hop needed the copy above, and this path must keep working.
#[test]
fn a_same_site_form_post_deletes_the_cookie_its_response_expires() {
    let (base, seen) = serve_on("127.0.0.20", |path| match path {
        "/login" => ok(&set_cookie("sid_post_del", "1", "; Path=/")),
        "/logout" => ok(&set_cookie("sid_post_del", "", "; Max-Age=0; Path=/")),
        _ => ok(""),
    });
    meow_net::load_document(&format!("{base}/login")).unwrap();
    meow_net::post_for(
        &format!("{base}/form"),
        &format!("{base}/logout"),
        "application/x-www-form-urlencoded",
        b"action=logout",
    )
    .unwrap();
    meow_net::load_document(&format!("{base}/me")).unwrap();
    assert!(
        !sent(&seen, "/me", "sid_post_del=1"),
        "a same-site POST's Max-Age=0 left the cookie in the jar"
    );
}

/// A deletion a cross-site form POST propagates may only name the responding site's own cookies.
/// `cookie_store`'s insert refuses a `Domain` that does not match the host it was received from; a
/// hand-removed key skipped that check, so any page could end another site's session (review of
/// ac8b4f6, blocker 1).
#[test]
fn a_cross_site_response_cannot_delete_another_sites_cookie() {
    // The bank sends its own session cookie and later says whether it came back.
    let (bank, seen) = serve_on("127.0.0.20", |path| match path {
        "/set" => ok(&set_cookie("sid_guard", "1", "; Path=/")),
        _ => ok(""),
    });
    // The hostile page's own site answers the form POST with a deletion naming the bank.
    let (hostile, _) = serve_on("127.0.0.21", |_| {
        ok(&set_cookie(
            "sid_guard",
            "",
            "; Max-Age=0; Domain=127.0.0.20; Path=/",
        ))
    });
    meow_net::load_document(&format!("{bank}/set")).expect("the bank's login");
    meow_net::post_for(
        "http://127.0.0.22/page",
        &format!("{hostile}/form"),
        "application/x-www-form-urlencoded",
        b"x=1",
    )
    .expect("the cross-site POST");
    meow_net::load_document(&format!("{bank}/check")).expect("the bank's next page");
    assert!(
        sent(&seen, "/check", "sid_guard=1"),
        "a cross-site response deleted another site's cookie: {:?}",
        cookies_sent(&seen, "/check")
    );
}

/// RFC 6265bis 5.2 judges the navigation as a whole: a link on A through a cross-site redirector and
/// back to A must not carry A's `SameSite=Strict` cookie on the way back, even though that last hop is
/// same-site with the initiator.
#[test]
fn a_chain_that_went_cross_site_keeps_withholding_strict_cookies_on_the_way_back() {
    let (base, seen) = serve_on("127.0.0.14", |path| match path {
        "/set" => ok(&set_cookie("ss_chain", "1", "; SameSite=Strict; Path=/")),
        _ => ok(""),
    });
    let back = format!("{base}/back");
    let (evil, _) = serve_on("127.0.0.15", move |_| {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {back}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
    });
    meow_net::load_document(&format!("{base}/set")).unwrap();
    let initiator = format!("{base}/page");
    meow_net::load_document_from(Some(&initiator), &format!("{evil}/go")).unwrap();
    let sent = cookies_sent(&seen, "/back");
    assert!(
        !sent.iter().any(|cookie| cookie == "ss_chain=1"),
        "a chain that went cross-site sent the Strict cookie on the way back: {sent:?}"
    );
    meow_net::load_document(&format!("{base}/after")).unwrap();
    let sent = cookies_sent(&seen, "/after");
    assert!(
        sent.iter().any(|cookie| cookie == "ss_chain=1"),
        "the withheld Strict cookie was not put back: {sent:?}"
    );
}

/// A Strict cookie filed without a `Path` attribute under a parent directory of the request is still
/// withheld: the snapshot must see every ancestor of the hop's path, not only its own directory.
#[test]
fn a_strict_cookie_under_a_parent_path_is_still_withheld() {
    let (base, seen) = serve_on("127.0.0.16", |path| match path {
        "/deep/x" => ok(&set_cookie("ss_deep", "1", "; SameSite=Strict")),
        _ => ok(""),
    });
    meow_net::load_document(&format!("{base}/deep/x")).unwrap();
    meow_net::load_document_from(
        Some("http://attacker.localhost/page"),
        &format!("{base}/deep/dir/page"),
    )
    .unwrap();
    let sent = cookies_sent(&seen, "/deep/dir/page");
    assert!(
        !sent.iter().any(|cookie| cookie == "ss_deep=1"),
        "the Strict cookie filed under /deep went out on a cross-site navigation: {sent:?}"
    );
}

/// A `SameSite=Strict` cookie's `Max-Age` counts from the response that set it, not from the
/// cross-site navigation that puts it back: the withhold and the restore hand the cookie over as the
/// object the jar holds. Parsing its `Set-Cookie` text again restarted the lifetime, so a cookie that
/// expired while a slow hop was out came back with a full one.
#[test]
fn a_cross_site_navigation_does_not_restart_a_strict_cookies_max_age() {
    let (base, seen) = serve_on("127.0.0.26", |path| match path {
        "/set" => ok(&set_cookie(
            "ss_max_age",
            "1",
            "; SameSite=Strict; Path=/; Max-Age=3",
        )),
        "/slow" => {
            thread::sleep(Duration::from_millis(3000));
            ok("")
        }
        _ => ok(""),
    });
    meow_net::load_document(&format!("{base}/set")).expect("the Strict cookie");
    // One and a half seconds into its three-second lifetime.
    thread::sleep(Duration::from_millis(1500));
    meow_net::load_document_from(
        Some("http://attacker.localhost/page"),
        &format!("{base}/slow"),
    )
    .expect("the cross-site navigation");
    // Past the cookie's own expiry (T+3), before a restarted one (T+1.5+3).
    thread::sleep(Duration::from_millis(600));
    meow_net::load_document(&format!("{base}/check")).expect("the next page");
    assert!(
        !sent(&seen, "/check", "ss_max_age=1"),
        "a cross-site navigation restarted the Strict cookie's Max-Age: {:?}",
        cookies_sent(&seen, "/check")
    );
}

/// A hop that withheld a Strict cookie must not put its old value back over one another request
/// rotated while the hop was in flight.
#[test]
fn a_slow_hop_does_not_put_a_withheld_cookie_back_over_a_newer_one() {
    use std::sync::mpsc::channel;

    let listener = TcpListener::bind("127.0.0.17:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let (arrived_tx, arrived_rx) = channel::<()>();
    let (release_tx, release_rx) = channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let log = log.clone();
            let arrived = arrived_tx.clone();
            let release = release_rx.clone();
            thread::spawn(move || {
                let mut raw = Vec::new();
                let mut buf = [0u8; 1024];
                while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => raw.extend_from_slice(&buf[..read]),
                    }
                }
                let head = String::from_utf8_lossy(&raw).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let response = match path.as_str() {
                    "/set" => ok(&set_cookie("ss_rot", "1", "; SameSite=Strict; Path=/")),
                    "/slow" => {
                        let _ = arrived.send(());
                        let _ = release.lock().unwrap().recv();
                        ok("")
                    }
                    "/rotate" => ok(&set_cookie("ss_rot", "2", "; SameSite=Strict; Path=/")),
                    _ => ok(""),
                };
                log.lock().unwrap().push(head);
                stream.write_all(response.as_bytes()).ok();
            });
        }
    });
    meow_net::load_document(&format!("{base}/set")).unwrap();
    let hop = {
        let base = base.clone();
        thread::spawn(move || {
            meow_net::load_document_from(
                Some("http://attacker.localhost/page"),
                &format!("{base}/slow"),
            )
            .unwrap()
        })
    };
    arrived_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the cross-site hop started");
    meow_net::load_document(&format!("{base}/rotate")).unwrap();
    let _ = release_tx.send(());
    hop.join().unwrap();
    meow_net::load_document(&format!("{base}/check")).unwrap();
    let sent = cookies_sent(&seen, "/check");
    assert!(
        sent.iter().any(|cookie| cookie == "ss_rot=2"),
        "the hop's restore overwrote the rotated cookie: {sent:?}"
    );
    assert!(
        !sent.iter().any(|cookie| cookie == "ss_rot=1"),
        "the hop put its old cookie back: {sent:?}"
    );
}

/// A cross-site form POST is the one request that carries the destination's `SameSite=None` cookies:
/// an OIDC `form_post` or a SAML POST binding needs its correlation cookie on the POST itself, and
/// `SameSite=None` is a site saying "send me on a cross-site request". Nothing else moves: no `Lax`
/// (let alone `Strict`) cookie rides along, and a sub-resource from the same page carries neither,
/// because D60 still holds for every request but the POST. The app answers over https: a `None` cookie
/// must carry `Secure`, and a jar never sends a `Secure` cookie over http.
#[test]
fn a_cross_site_form_post_carries_only_the_same_site_none_cookies() {
    // The identity provider (A) and the app (B) are different sites.
    let (a, _) = serve_on("127.0.0.15", |_| ok(""));
    let (b, port, seen) = serve_tls("127.0.0.16", |path| match path {
        "/login" => ok(&format!(
            "{}{}",
            set_cookie("ssp_none", "1", "; SameSite=None; Secure; Path=/"),
            set_cookie("ssp_lax", "1", "; SameSite=Lax; Path=/")
        )),
        _ => ok(""),
    });
    accept_fixture("127.0.0.16", port, &b);
    // B sets both cookies on a load of its own.
    meow_net::load_document(&format!("{b}/login")).expect("the site's own load");

    meow_net::post_for(
        &format!("{a}/form"),
        &format!("{b}/sso"),
        "application/x-www-form-urlencoded",
        b"SAMLResponse=x",
    )
    .expect("the cross-site POST");
    let sent = cookies_sent(&seen, "/sso");
    assert!(
        sent.iter().any(|c| c == "ssp_none=1"),
        "the cross-site POST did not carry the SameSite=None cookie: {sent:?}"
    );
    assert!(
        !sent.iter().any(|c| c == "ssp_lax=1"),
        "the cross-site POST carried the Lax cookie: {sent:?}"
    );

    subresource(&format!("{a}/page"), &format!("{b}/pixel"));
    let sent = cookies_sent(&seen, "/pixel");
    assert!(
        !sent.iter().any(|c| c == "ssp_none=1" || c == "ssp_lax=1"),
        "a cross-site sub-resource carried a cookie: {sent:?}"
    );
}
