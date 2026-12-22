//! Getting bytes: a URL over HTTP(S), or a local file, plus decoding bytes to text with the
//! document's declared encoding (R22) — but no HTML and no stdout.

mod cache;
mod cookie_persist;
mod disk_cache;
pub use cookie_persist::{COOKIE_FILE, save_cookies_now, set_cookie_dir};
pub use disk_cache::set_cache_dir;
mod document_cookie;
pub use document_cookie::{MAX_SCRIPT_COOKIE_BYTES, document_cookie, set_document_cookie};
mod encoding;
mod error;
mod hsts;

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use blitz_traits::net::Url;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme,
    StreamOwned,
};
use ureq::unversioned::transport::{
    Buffers, ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout,
    TcpConnector, Transport, TransportAdapter,
};

pub use encoding::decode;
pub use hsts::{hsts_known, hsts_seed};
pub use provider::repair_root_absolute;
mod inflight;
mod provider;
mod site;
pub use site::site_of;
mod ws;
pub use ws::{WS_MAX_MESSAGE, WsIncoming, WsSocket, ws_connect, ws_target};

pub use error::NetError;
pub use inflight::{inflight, wait_until_quiet};
pub use provider::{MeowNetProvider, decode_data_url, oversized_image};

/// The whole process's network totals, as [`net_stats`] reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetStats {
    /// Response body bytes read from the network.
    pub bytes: u64,
    /// Requests that went to the network: one per redirect hop and one per conditional
    /// revalidation.
    pub requests: u64,
    /// Responses the HTTP cache served without a request.
    pub cache_hits: u64,
}

/// What this process has spent on the network so far: every response body it read, every request it
/// sent, and every answer the HTTP cache gave without one. The counters are process-wide and never
/// reset, so a shell can print one line for its whole run.
///
/// `bytes` counts what ureq hands back, not always what the wire carried: the workspace builds ureq
/// 3.6 with its default features (the `ureq` line in `Cargo.toml` adds `cookies` to them), so its
/// `gzip` support is on and ureq asks for and transparently inflates gzip. A gzipped response
/// therefore counts its decompressed size, and brotli is not enabled at all. A body that fails
/// mid-transfer counts the bytes that arrived before the error, so a failed page read is not free.
pub fn net_stats() -> NetStats {
    NetStats {
        bytes: NET_BYTES.load(Ordering::Relaxed),
        requests: NET_REQUESTS.load(Ordering::Relaxed),
        cache_hits: NET_CACHE_HITS.load(Ordering::Relaxed),
    }
}

static NET_BYTES: AtomicU64 = AtomicU64::new(0);
static NET_REQUESTS: AtomicU64 = AtomicU64::new(0);
static NET_CACHE_HITS: AtomicU64 = AtomicU64::new(0);

/// How many cookies one site (one host) may leave in the jar, and how many bytes of names and values
/// they may add up to. The count is the smallest of Chrome's per-domain limits (180) and the byte budget
/// is half of ureq's own 64 KiB response-header cap — so a single `Set-Cookie` line can be wider than the
/// whole budget and the "one cookie over the budget" rule below is reachable — while still far more than a
/// real site sets. The point is that a server which answers with thousands of `Set-Cookie` headers cannot
/// grow this process without bound (S4).
const MAX_COOKIES: usize = 180;
const MAX_COOKIE_BYTES: usize = 32 << 10;

/// A cookie's identity in the jar, plus the site (host) that set it: name, domain and path exactly as
/// [`cap_key`] gives them.
type CookieKey = (String, String, String, String);

/// The order the shared agent's jar accepted cookies in, and the same for the agent that serves an
/// accepted host (D81). Both jars outlive a request, so a cap applied per response needs to know which
/// cookie went in first; each entry is dropped by the trim that removes its cookie. Every insert into
/// either jar must go through [`cap_cookies`]: the cross-site hop snapshot walks the jar through this
/// order, so a cookie the order does not name is silently left out of the hop's cookies.
static SHARED_COOKIE_ORDER: Mutex<VecDeque<CookieKey>> = Mutex::new(VecDeque::new());
static ACCEPTED_COOKIE_ORDER: Mutex<VecDeque<CookieKey>> = Mutex::new(VecDeque::new());

// How many times [`cap_cookies`] walked the whole acceptance order on this thread — a test
// instrument, not state the browser keeps: the cap should be two walks, and a test holds that count
// instead of a wall clock (D176). Per thread, so tests running in parallel cannot see each other.
#[cfg(test)]
thread_local! {
    static ORDER_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many `jar.get` probes one [`hop_cookie_snapshot`] made on this thread (033ffbc review 2:
    /// the snapshot must not cost one probe per path in the jar). A count, not a wall clock.
    static COOKIE_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many per-index `VecDeque::remove` calls [`cap_cookies`] made on this thread. Each one shifts
    /// the tail, so a response naming thousands of cookies paid a quadratic shift under the jar lock;
    /// the cap must build the order in one pass instead (review carried-over item).
    static ORDER_REMOVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many jar entries one [`hop_cookie_snapshot`] visited on this thread (b98910f review: it
    /// walked every site's cookie on every hop). A count, not a wall clock.
    static JAR_ENTRIES_VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many TLS client configurations [`client_config`] built on this thread: one per (host, port)
    /// is the point of the cache, and a test holds that count instead of a handshake log (D224).
    static TLS_CONFIGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How long a fetch may spend establishing a connection. This is fetch policy, not a tunable.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a fetch may take end to end, body included. This is fetch policy, not a tunable.
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

/// How many redirects a request follows before it gives up. ureq follows none on its own (D73); the
/// loop in [`send`] follows this many, matching the browser default, so a redirect loop is bounded.
const MAX_REDIRECTS: usize = 20;

/// How many body bytes a fetch will hold in memory. This is fetch policy, not a tunable: a page
/// above it is refused whole with [`NetError::BodyTooLarge`], which names the URL and the limit.
/// ureq's own `read_to_vec` caps at 10 MiB — below real pages — and its overflow error names the
/// limit but not the URL, so this crate sets both.
pub const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

/// How many body bytes a download may be when it streams to a file ([`document_from`]). The page cap
/// above is for a body held in memory; a streamed one is not, so the window R23 fixes does not
/// apply — this cap only stops a server filling the disk a page chose to save into.
pub const MAX_DOWNLOAD_BYTES: usize = 256 * 1024 * 1024;

/// How long one streamed download may spend receiving its body. The download request clears the agent's
/// `timeout_global` — 30 s cut every file slower than about 8 MiB/s — and this total body budget takes
/// its place: [`MAX_DOWNLOAD_BYTES`] in 30 minutes is about 146 KiB/s, slow but real, so a transfer that
/// keeps making progress finishes. A body that stops arriving still ends, at this bound.
const DOWNLOAD_BODY_TIMEOUT: Duration = Duration::from_secs(30 * 60);

// R23 fixes the cap in a 16-64 MiB window; assert it at compile time so an out-of-range edit fails
// the build rather than only a test.
const _: () = assert!(MAX_BODY_BYTES >= 16 << 20 && MAX_BODY_BYTES <= 64 << 20);

/// What every request says this build is (D52): a browser-shaped prefix, so a server that varies
/// on `User-Agent` hands us the normal page, then our own name and version, so a server log says which
/// build asked. Set on the agent, which also puts it on a proxy `CONNECT` where a per-request header
/// cannot reach. `navigator.userAgent` in a page reports this same string (D77).
pub const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (X11; Linux x86_64) meowrust/",
    env!("CARGO_PKG_VERSION")
);

/// The one language we ask for: the UI has no other, and a server that varies on `Accept-Language`
/// then has a value to vary on instead of a guess.
const ACCEPT_LANGUAGE: &str = "en";

/// What a request is for, which decides its `Accept` (D52). Nothing on the wire names a
/// destination, so the call site states the kind it is making.
#[derive(Clone, Copy)]
pub(crate) enum Accept {
    /// A document: a top-level navigation, or a form post.
    Document,
    /// An image, or anything else only an image decoder can use.
    Image,
    /// A stylesheet.
    Stylesheet,
    /// Everything else: a script, a font, or a sub-resource whose URL says nothing.
    Any,
}

impl Accept {
    /// The value, most wanted first and `*/*` last, as Fetch's own defaults put it.
    pub(crate) fn value(self) -> &'static str {
        match self {
            Accept::Document => "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            Accept::Image => "image/*,*/*;q=0.8",
            Accept::Stylesheet => "text/css,*/*;q=0.8",
            Accept::Any => "*/*",
        }
    }
}

/// The `Accept` for a sub-resource. Blitz's `Request` has no destination field, so the URL's extension
/// is the only signal there is: `.css` and the image extensions are what a page's `<link>` and `<img>`
/// name, and anything else gets `*/*`, which is also what a script wants.
pub(crate) fn accept_for_url(url: &str) -> Accept {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let ext = path.rsplit_once('.').map_or("", |(_, ext)| ext);
    if [
        "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "svg",
    ]
    .iter()
    .any(|image| ext.eq_ignore_ascii_case(image))
    {
        Accept::Image
    } else if ext.eq_ignore_ascii_case("css") {
        Accept::Stylesheet
    } else {
        Accept::Any
    }
}

static AGENT: OnceLock<ureq::Agent> = OnceLock::new();

/// The reason an http sub-resource of an https document is not fetched, or `None` when it is not a mix
/// (S5). One place, so the provider Blitz uses and the script loader `meow-js` uses cannot drift.
pub(crate) fn mixed_content_refusal(doc_url: Option<&str>, url: &str) -> Option<String> {
    site::mixed_content(doc_url, url).then(|| {
        format!("http sub-resource refused: the document is https ({url} would be plain http)")
    })
}

/// A request refused before it is made, named the way the provider's own refusals are.
pub(crate) fn refused(url: &str, why: String) -> NetError {
    NetError::Io {
        path: url.to_owned(),
        source: std::io::Error::other(why),
    }
}

/// How much of the initiating page a request may name in its `Referer`: the page's `Referrer-Policy`
/// response header, carried on its next navigation. The default is what a browser sends when a page
/// names no policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReferrerPolicy {
    /// Never send one.
    NoReferrer,
    /// The full address on the page's own origin, nothing cross-origin.
    SameOrigin,
    /// The origin alone, on every request.
    Origin,
    /// The full address on the page's own origin, the origin alone otherwise.
    OriginWhenCrossOrigin,
    /// As [`OriginWhenCrossOrigin`](Self::OriginWhenCrossOrigin), and nothing on an https-to-http hop.
    #[default]
    StrictOriginWhenCrossOrigin,
}

impl ReferrerPolicy {
    /// The response header's policy: comma-separated tokens, unknown ones skipped, the last one this
    /// build knows wins; no header, or none of the policies below, is the default.
    pub fn parse(header: Option<&str>) -> Self {
        header
            .into_iter()
            .flat_map(|value| value.split(','))
            .filter_map(|token| match token.trim().to_ascii_lowercase().as_str() {
                "no-referrer" => Some(Self::NoReferrer),
                "same-origin" => Some(Self::SameOrigin),
                "origin" => Some(Self::Origin),
                "origin-when-cross-origin" => Some(Self::OriginWhenCrossOrigin),
                "strict-origin-when-cross-origin" => Some(Self::StrictOriginWhenCrossOrigin),
                _ => None,
            })
            .next_back()
            .unwrap_or_default()
    }

    /// The header token of this policy, which [`parse`](Self::parse) reads back.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NoReferrer => "no-referrer",
            Self::SameOrigin => "same-origin",
            Self::Origin => "origin",
            Self::OriginWhenCrossOrigin => "origin-when-cross-origin",
            Self::StrictOriginWhenCrossOrigin => "strict-origin-when-cross-origin",
        }
    }
}

/// The `Referer` a request made from the page at `initiator` carries under `policy`: the value the
/// `Referer` header sends and `document.referrer` exposes. See [`referer_for`] for the rules.
pub fn referrer_value(
    initiator: Option<&str>,
    target: &str,
    policy: ReferrerPolicy,
) -> Option<String> {
    referer_for(initiator, target, policy)
}

/// The `Referer` a request made from the page at `initiator` carries under `policy`: the full page URL
/// when the request stays on the page's own origin, the origin alone (`https://host/`) when it crosses
/// origins, and nothing when the policy says so — the default `strict-origin-when-cross-origin` also
/// sends nothing when an https page asks for http, so a hotlink rule, a POST-CSRF check or an
/// analytics gate sees the branch it expects. The fragment and any userinfo never travel.
fn referer_for(initiator: Option<&str>, target: &str, policy: ReferrerPolicy) -> Option<String> {
    let initiator = initiator?;
    let from = Url::parse(initiator).ok()?;
    let to = Url::parse(target).ok()?;
    let page_origin = site::origin(initiator)?;
    let origin_only = format!("{page_origin}/");
    let same_origin = site::origin(target).as_deref() == Some(page_origin.as_str());
    match policy {
        ReferrerPolicy::NoReferrer => return None,
        ReferrerPolicy::Origin => return Some(origin_only),
        ReferrerPolicy::SameOrigin if !same_origin => return None,
        ReferrerPolicy::OriginWhenCrossOrigin if !same_origin => return Some(origin_only),
        ReferrerPolicy::StrictOriginWhenCrossOrigin if !same_origin => {
            // A downgrade from https to anything else would hand the address to a plain connection.
            return (from.scheme() != "https" || to.scheme() == "https").then_some(origin_only);
        }
        _ => {}
    }
    let mut url = from;
    url.set_fragment(None);
    if !url.username().is_empty() {
        let _ = url.set_username("");
        let _ = url.set_password(None);
    }
    Some(url.to_string())
}

/// The shared agent. Built once so later fetches skip TLS setup.
fn agent() -> &'static ureq::Agent {
    AGENT.get_or_init(|| {
        let (connect, total) = shared_timeouts();
        build_agent(connect, total)
    })
}

/// The `(connect, total)` timeouts the shared agent is built with, so a test can hold the policy
/// numbers themselves and not only a fetch that was given shorter ones.
fn shared_timeouts() -> (Duration, Duration) {
    (CONNECT_TIMEOUT, TOTAL_TIMEOUT)
}

/// The agent for a request made on behalf of the document at `doc_url`: the shared one (with the cookie
/// jar) for the document's own site, a fresh agent with its own empty jar for any other site, so a
/// third-party request sends no cookies and keeps none (D30). `Agent` is a cheap handle.
// shortcut: a third-party request gets a new agent, so it neither reuses connections nor TLS sessions;
// pool them in a second, jar-clearing agent if third-party subresources turn out to be many.
fn agent_for(doc_url: Option<&str>, url: &str) -> (ureq::Agent, bool) {
    let first_party = site::same_site(doc_url, url);
    // D81: an accepted server is fetched by the agent with its own jar — but only a first-party
    // request may use that jar. A third-party request keeps its own empty jar (D30); the certificate
    // exception is the connector's business, for every agent (D170).
    let accepted = accepted_host(url);
    if first_party {
        let agent = if accepted {
            accepted_agent().clone()
        } else {
            agent().clone()
        };
        (agent, true)
    } else {
        (build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT), false)
    }
}

/// A certificate the user accepted from the certificate page (D81), for this run only (T5): in memory,
/// never written down. It names the server *and* the end-entity certificate that failure showed, as a
/// SHA-256: the exception is for the certificate the user looked at, not for whatever that server
/// presents next (D170). Keyed by host *and port*: the exception is for the server the user was shown,
/// not for every service on that machine, so accepting `https://dev.test:8443` says nothing about
/// `https://dev.test` (a different server, with its own certificate). What another origin does not get
/// from it is this browser's *cookies*: the accepted host's agent has its own jar, so a third-party
/// request to it carries none of the first-party session, and the request is a sub-resource of the
/// including page either way. It does get the connection unverified for that one certificate, which is
/// what "Continue anyway" said; a script from the accepted server then runs in the including page's
/// origin (T5), as it does in Firefox. Only the shell adds an entry, and only from a click on the
/// interstitial's own "Continue anyway": a page cannot reach this.
static ACCEPTED_CERTIFICATES: Mutex<Vec<Accepted>> = Mutex::new(Vec::new());

#[derive(Clone, PartialEq, Eq)]
struct Accepted {
    host: String,
    port: u16,
    /// The SHA-256 of the end-entity certificate the certificate page showed.
    fingerprint: [u8; 32],
}

// The certificate the handshake this thread is running refused, for the error it is about to return:
// the end-entity certificate the certificate page is about, which belongs to one handshake and not to the
// server (D170). Per thread rather than a field on the verifier — the client configuration is cached per
// (host, port) (D224), so a cell inside it would let two connections to one host report each other's
// certificate.
thread_local! {
    static REFUSED: std::cell::RefCell<Option<[u8; 32]>> = const { std::cell::RefCell::new(None) };
}

/// The certificate this thread's handshake refused, taken so the next error cannot inherit it.
fn take_refused() -> Option<[u8; 32]> {
    REFUSED.with(|slot| slot.borrow_mut().take())
}

/// A refused handshake, with the certificate this crate's verifier refused folded in beside rustls's
/// own failure: the certificate page names that certificate, and "Continue anyway" binds to it
/// (D170). It sits where rustls's error sits, so what the page reads is unchanged.
#[derive(Debug)]
struct HandshakeRefusal {
    fingerprint: [u8; 32],
    /// The failed handshake as the connector received it; rustls's error is inside.
    inner: std::io::Error,
}

impl std::fmt::Display for HandshakeRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

impl std::error::Error for HandshakeRefusal {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.inner)
    }
}

/// Every server accepted in this run, also after [`forget_certificates_under`] dropped its exception: what
/// it sent before that may still be arriving or in memory, and must not reach the disk.
static EVER_ACCEPTED: Mutex<Vec<(String, u16)>> = Mutex::new(Vec::new());

/// Whether `url`'s server had its certificate accepted at any time in this run.
fn ever_accepted(url: &str) -> bool {
    server_of(url).is_some_and(|server| {
        EVER_ACCEPTED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&server)
    })
}

/// Accept the certificate `fingerprint` for the server at `host`:`port`, until this process exits: the
/// one the certificate page showed. What "Continue anyway" on that page asks for, and nothing else
/// calls it. The fingerprint travels with the page, from the failure that filled it, so no other
/// request can change which certificate an acceptance is for (D170).
pub fn accept_certificate(host: &str, port: u16, fingerprint: &[u8; 32]) {
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() {
        return;
    }
    {
        let mut ever = EVER_ACCEPTED.lock().unwrap_or_else(|e| e.into_inner());
        let server = (host.clone(), port);
        if !ever.contains(&server) {
            ever.push(server);
        }
    }
    let mut accepted = ACCEPTED_CERTIFICATES
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let entry = Accepted {
        host,
        port,
        fingerprint: *fingerprint,
    };
    if !accepted.contains(&entry) {
        accepted.push(entry);
    }
}

/// Drop certificate exceptions that a newly learned HSTS entry covers (RFC 6797 12.1): once a host
/// asks for https only, the user has no recourse to its certificate error, even one accepted before
/// the entry was learned. Called by [`hsts`] when it inserts or widens an entry.
pub(crate) fn forget_certificates_under(host: &str, include_subdomains: bool) {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let suffix = format!(".{host}");
    let mut accepted = ACCEPTED_CERTIFICATES
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    accepted.retain(|entry| {
        !(entry.host == host
            || (include_subdomains
                && entry.host.len() > suffix.len()
                && entry.host.ends_with(&suffix)))
    });
    drop(accepted);
    // A configuration cached for a forgotten host may hold the session made under the accepted
    // certificate; drop it so the next connection builds a fresh one.
    if let Some(cache) = TLS_CONFIG_CACHE.get() {
        let mut known = cache.lock().unwrap_or_else(|e| e.into_inner());
        known.retain(|(entry_host, _), _| {
            let entry_host = entry_host.to_ascii_lowercase();
            !(entry_host == host
                || (include_subdomains
                    && entry_host.len() > suffix.len()
                    && entry_host.ends_with(&suffix)))
        });
    }
}

/// Whether the certificate error of `host`:`port` is accepted for this run. What that accepts is the
/// certificate the failure showed, and only it: [`pinned`] is the check the handshake itself makes.
pub fn certificate_accepted(host: &str, port: u16) -> bool {
    let host = host.trim().to_ascii_lowercase();
    ACCEPTED_CERTIFICATES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|accepted| accepted.host == host && accepted.port == port)
}

/// Whether the user accepted this exact end-entity certificate for this server: the one thing an
/// exception widens, which is why it holds a fingerprint and not the server alone (D170).
fn pinned(host: &str, port: u16, fingerprint: &[u8; 32]) -> bool {
    ACCEPTED_CERTIFICATES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|accepted| {
            accepted.host == host && accepted.port == port && accepted.fingerprint == *fingerprint
        })
}

/// The SHA-256 of a certificate's DER bytes: how an exception names the certificate it is for.
fn fingerprint(der: &[u8]) -> [u8; 32] {
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, der);
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_ref());
    out
}

/// Whether `url` names an accepted server, in the form the accepted set is keyed by.
fn accepted_host(url: &str) -> bool {
    server_of(url).is_some_and(|(host, port)| certificate_accepted(&host, port))
}

/// `url`'s host, lowercased, and port (the scheme's default when none is written): the server whose
/// certificate rustls verifies.
fn server_of(url: &str) -> Option<(String, u16)> {
    let uri: ureq::http::Uri = url.parse().ok()?;
    server_of_uri(&uri)
}

/// The server of a request's own URI, derived as [`server_of`] derives it from a URL, so the key the
/// handshake checks an exception against is the key an acceptance wrote.
fn server_of_uri(uri: &ureq::http::Uri) -> Option<(String, u16)> {
    let host = uri.host()?.to_ascii_lowercase();
    let port = uri.port_u16().or_else(|| match uri.scheme_str() {
        Some("https") => Some(443),
        Some("http") => Some(80),
        _ => None,
    })?;
    Some((host, port))
}

/// `url`'s host, lowercased: the name rustls verifies a certificate against.
fn host_of(url: &str) -> Option<String> {
    let uri: ureq::http::Uri = url.parse().ok()?;
    uri.host().map(str::to_ascii_lowercase)
}

/// The one agent an accepted host is fetched with. It verifies certificates like every other agent —
/// the exception is the accepted certificate's fingerprint, which the connector checks for any agent
/// (D170) — so what it is really for is its own jar (D81).
static ACCEPTED_AGENT: OnceLock<ureq::Agent> = OnceLock::new();

fn accepted_agent() -> &'static ureq::Agent {
    ACCEPTED_AGENT.get_or_init(|| build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT))
}

/// What a certificate failure says: which host, the address that failed, and rustls's own words for
/// why (an expired certificate, a name that does not match, an unknown issuer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertificateFailure {
    pub host: String,
    pub url: String,
    pub reason: String,
    /// The SHA-256 of the end-entity certificate the server presented: the certificate this page is
    /// about, and the one "Continue anyway" accepts (D170). `None` when the chain did not come through
    /// this crate's own connector, which is only a test's agent.
    pub fingerprint: Option<[u8; 32]>,
}

/// The certificate failure inside `err`, when that is what it is (D81). Only rustls's
/// `InvalidCertificate` counts: a bad protocol version or a closed connection is reported as a
/// connection error, because "Continue anyway" cannot help with either.
pub fn certificate_failure(err: &NetError) -> Option<CertificateFailure> {
    let NetError::Transport { url, source } = err else {
        return None;
    };
    let ureq::Error::Io(io) = source else {
        return None;
    };
    let inner = io.get_ref()?;
    // A refusal this crate's connector produced carries the certificate it refused (D170); a rustls
    // failure from anywhere else has none to name.
    let (tls_error, fingerprint) = match inner.downcast_ref::<HandshakeRefusal>() {
        Some(refusal) => (
            refusal.inner.get_ref()?.downcast_ref::<rustls::Error>()?,
            Some(refusal.fingerprint),
        ),
        None => (inner.downcast_ref::<rustls::Error>()?, None),
    };
    let rustls::Error::InvalidCertificate(problem) = tls_error else {
        return None;
    };
    Some(CertificateFailure {
        host: host_of(url)?,
        url: url.clone(),
        reason: problem.to_string(),
        fingerprint,
    })
}

/// Which cookie jar a request may use, and so which agent each redirect hop picks (D73). A redirect is
/// ordinary: the hop that lands picks its own jar, so a hop to another site carries none.
#[derive(Clone, Copy)]
enum Jar<'a> {
    /// A top-level request (a navigation, a typed `fetch`): the shared jar for whatever site the hop
    /// lands on. `agent_for`'s first-party decision does not apply — the target is the page.
    TopLevel,
    /// Made for the document at this URL: the shared jar on its site, a fresh one otherwise, and mixed
    /// content is judged against it on every hop.
    ForDocument(&'a str),
    /// No document at all: a fresh, cookie-less agent for every hop.
    Isolated,
    /// A page's cross-origin request (CORS): a fresh, cookie-less agent for every hop, with
    /// mixed content judged against the document and a public page kept off this machine and the
    /// local network on every hop.
    Credentialless(&'a str),
}

/// The per-request rules every redirect hop re-checks (D73): the jar it may use, and — for a page's
/// `fetch()` — that a hop may not leave the request's origin.
#[derive(Clone, Copy)]
struct Route<'a> {
    jar: Jar<'a>,
    same_origin: bool,
    /// The page that started the navigation, if one did: what the hop's `Referer` and the
    /// private-network rule see. `None` for a typed URL, a bookmark or a history move.
    initiator: Option<&'a str>,
    /// What the `SameSite=Strict` rule judges the navigation by: the page that started it, or, for
    /// a load that revisits a history entry the user moved to, how that entry was first reached
    /// (RFC 6265bis 5.2). Kept apart from `initiator`, which stays what the hop's `Referer` and the
    /// private-network rule see: the user's own reload is not a page's navigation, its
    /// `document.referrer` is empty, and it is not judged by the private-network rule.
    reached_via: Option<&'a str>,
    /// The document whose request this is, if any: what its `Referer` is taken from. `None` for a
    /// typed URL; a sub-resource, a form POST and a `fetch()` all name their page.
    referrer: Option<&'a str>,
    /// The policy the requesting page's `Referer` follows (`Referrer-Policy`).
    referrer_policy: ReferrerPolicy,
    /// A form POST the document made: a top-level navigation, not a sub-resource. A cross-site hop runs
    /// on a fresh agent, and what its response sets is copied into the shared jar (RFC 6265bis 4.1.2.7:
    /// cookies "can be set along with any top-level navigation, cross-site or otherwise"); a
    /// sub-resource's or a `fetch()`'s third-party response still sets nothing this browser will send.
    navigation: bool,
    /// The page's `img-src`, when the request is an image: every hop is judged by it before its
    /// request goes out, as mixed content is, so a redirect cannot carry the image to a URL the page
    /// could not have named.
    image_policy: Option<(&'a ScriptPolicy, &'a str)>,
    /// The page's `style-src`, when the request is a linked stylesheet: judged on every hop as
    /// `image_policy` is, so a redirect cannot carry the sheet to a URL the page could not have named.
    style_policy: Option<(&'a ScriptPolicy, &'a str)>,
    /// The page's `font-src`, when the request is a font a stylesheet names: judged on every hop as
    /// `image_policy` is, so a redirect cannot carry the font to a URL the page could not have named.
    font_policy: Option<(&'a ScriptPolicy, &'a str)>,
    /// The page's `form-action`, when the request is a form POST or a GET form's navigation: judged
    /// on every hop as `image_policy` is, so a redirect cannot carry the submitted body or query to
    /// a URL the policy refuses.
    form_policy: Option<(&'a ScriptPolicy, &'a str)>,
    /// The page's `worker-src`, when the request is a worker's script: judged on every hop as
    /// `image_policy` is, so a redirect cannot carry the worker to a URL the page's policy refuses.
    worker_policy: Option<(&'a ScriptPolicy, &'a str)>,
    /// The page's `frame-src`, when the request is an `<iframe>`'s document: judged on every hop as
    /// `image_policy` is, so a redirect cannot carry the frame to a URL the page's policy refuses.
    frame_policy: Option<(&'a ScriptPolicy, &'a str)>,
}

impl<'a> Route<'a> {
    /// A top-level request: the shared jar, and redirects may go anywhere.
    fn top() -> Route<'static> {
        Route::top_from(None)
    }

    /// A top-level navigation another page started: the shared jar, and a hop cross-site to the
    /// initiator withholds the hop site's `SameSite=Strict` cookies.
    fn top_from(initiator: Option<&'a str>) -> Route<'a> {
        Route::top_from_with_referrer(initiator, ReferrerPolicy::default())
    }

    /// [`top_from`](Self::top_from), carrying the starting page's `Referrer-Policy` on every hop.
    fn top_from_with_referrer(
        initiator: Option<&'a str>,
        referrer_policy: ReferrerPolicy,
    ) -> Route<'a> {
        Route {
            jar: Jar::TopLevel,
            same_origin: false,
            initiator,
            reached_via: initiator,
            referrer: initiator,
            referrer_policy,
            navigation: false,
            image_policy: None,
            style_policy: None,
            font_policy: None,
            form_policy: None,
            worker_policy: None,
            frame_policy: None,
        }
    }

    /// A sub-resource of the document at `doc`: its own site's jar, no cookies elsewhere.
    fn for_document(doc: &'a str) -> Route<'a> {
        Route {
            jar: Jar::ForDocument(doc),
            same_origin: false,
            initiator: None,
            reached_via: None,
            referrer: Some(doc),
            referrer_policy: ReferrerPolicy::default(),
            navigation: false,
            image_policy: None,
            style_policy: None,
            font_policy: None,
            form_policy: None,
            worker_policy: None,
            frame_policy: None,
        }
    }

    /// [`for_document`](Self::for_document) for an image: every hop is judged by the page's `img-src`
    /// before its request goes out.
    fn for_image(doc: &'a str, policy: &'a ScriptPolicy) -> Route<'a> {
        Route {
            image_policy: Some((policy, doc)),
            ..Route::for_document(doc)
        }
    }

    /// [`for_document`](Self::for_document) for a linked stylesheet: every hop is judged by the page's
    /// `style-src` before its request goes out.
    fn for_stylesheet(doc: &'a str, policy: &'a ScriptPolicy) -> Route<'a> {
        Route {
            style_policy: Some((policy, doc)),
            ..Route::for_document(doc)
        }
    }

    /// [`for_document`](Self::for_document) for a font a stylesheet names: every hop is judged by the
    /// page's `font-src` before its request goes out.
    fn for_font(doc: &'a str, policy: &'a ScriptPolicy) -> Route<'a> {
        Route {
            font_policy: Some((policy, doc)),
            ..Route::for_document(doc)
        }
    }

    /// [`for_document`](Self::for_document) for an `<iframe>`'s document: every hop is judged by the
    /// page's `frame-src` before its request goes out.
    fn for_frame(doc: &'a str, policy: &'a ScriptPolicy) -> Route<'a> {
        Route {
            frame_policy: Some((policy, doc)),
            ..Route::for_document(doc)
        }
    }

    /// A form POST the document at `doc` made: as [`for_document`](Self::for_document), but a top-level
    /// navigation — a cross-site hop's `Set-Cookie` is kept in the shared jar (D177).
    fn for_form_post(doc: &'a str, referrer_policy: ReferrerPolicy) -> Route<'a> {
        Route {
            jar: Jar::ForDocument(doc),
            same_origin: false,
            initiator: None,
            reached_via: None,
            referrer: Some(doc),
            referrer_policy,
            navigation: true,
            image_policy: None,
            style_policy: None,
            font_policy: None,
            form_policy: None,
            worker_policy: None,
            frame_policy: None,
        }
    }

    /// [`for_form_post`](Self::for_form_post), carrying the document's `form-action`: every hop is
    /// judged by it before its request goes out.
    fn for_form_post_with_policy(
        doc: &'a str,
        referrer_policy: ReferrerPolicy,
        policy: Option<&'a ScriptPolicy>,
    ) -> Route<'a> {
        Route {
            form_policy: policy.map(|policy| (policy, doc)),
            ..Route::for_form_post(doc, referrer_policy)
        }
    }

    /// [`for_fetch`](Self::for_fetch) for a worker's script: the page's origin on every hop, and every
    /// hop judged by the page's `worker-src` before its request goes out.
    fn for_worker(doc: &'a str, policy: &'a ScriptPolicy) -> Route<'a> {
        Route {
            worker_policy: Some((policy, doc)),
            ..Route::for_fetch(doc)
        }
    }

    /// A page's `fetch()`: as [`for_document`](Self::for_document), and a hop off its origin is an error.
    fn for_fetch(doc: &'a str) -> Route<'a> {
        Route {
            jar: Jar::ForDocument(doc),
            same_origin: true,
            initiator: None,
            reached_via: None,
            referrer: Some(doc),
            referrer_policy: ReferrerPolicy::default(),
            navigation: false,
            image_policy: None,
            style_policy: None,
            font_policy: None,
            form_policy: None,
            worker_policy: None,
            frame_policy: None,
        }
    }

    /// A page's cross-origin `fetch()`: no cookies on any hop, mixed content and the local
    /// network judged on every hop, and the page as the referrer. Redirects may leave the origin; the
    /// CORS check is made on the response the chain lands on.
    fn for_cors(doc: &'a str) -> Route<'a> {
        Route {
            jar: Jar::Credentialless(doc),
            same_origin: false,
            initiator: None,
            reached_via: None,
            referrer: Some(doc),
            referrer_policy: ReferrerPolicy::default(),
            navigation: false,
            image_policy: None,
            style_policy: None,
            font_policy: None,
            form_policy: None,
            worker_policy: None,
            frame_policy: None,
        }
    }

    /// No document at all: a fresh, cookie-less agent for every hop.
    fn isolated() -> Route<'static> {
        Route {
            jar: Jar::Isolated,
            same_origin: false,
            initiator: None,
            reached_via: None,
            referrer: None,
            referrer_policy: ReferrerPolicy::default(),
            navigation: false,
            image_policy: None,
            style_policy: None,
            font_policy: None,
            form_policy: None,
            worker_policy: None,
            frame_policy: None,
        }
    }
}

/// GETs `url` as a sub-resource of the document at `doc_url`: cookies only if it is the same site.
/// Same cap, timeouts, `Accept` by URL and error naming as [`fetch`]. (Scripts loaded by the page use
/// this.) Each redirect hop re-checks mixed content and re-picks the agent (D73), so a hop to another
/// site carries no cookie.
pub fn fetch_for(doc_url: &str, url: &str) -> Result<Vec<u8>, NetError> {
    fetch_for_with_referrer(doc_url, url, ReferrerPolicy::default())
}

/// [`fetch_for`], naming the document in `Referer` only as far as its `Referrer-Policy` allows.
pub fn fetch_for_with_referrer(
    doc_url: &str,
    url: &str,
    referrer_policy: ReferrerPolicy,
) -> Result<Vec<u8>, NetError> {
    let first_party = site::same_site(Some(doc_url), url);
    get_final(
        agent(),
        url,
        MAX_BODY_BYTES,
        Some(first_party),
        accept_for_url(url).value(),
        Route {
            referrer_policy,
            ..Route::for_document(doc_url)
        },
    )
    .map(|(loaded, _)| loaded.bytes)
}

/// The one place an agent is configured, so the test-only [`fetch_with_timeout`] agent cannot drift
/// from the shared one in anything but its timeouts.
fn build_agent(connect: Duration, total: Duration) -> ureq::Agent {
    agent_with_resolver(connect, total, PublicResolver::when_asked())
}

/// The agent for a cross-origin request of the page at `doc_url`: a public page's connects only to
/// addresses outside this machine and the local network ([`PublicResolver`]).
fn cross_origin_agent(doc_url: &str) -> ureq::Agent {
    if site::public_document(doc_url) {
        agent_with_resolver(CONNECT_TIMEOUT, TOTAL_TIMEOUT, PublicResolver::always())
    } else {
        build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT)
    }
}

/// `build_agent` with a resolver of the caller's choosing: the same connector chain, TLS
/// configuration and timeouts, so a test can drive it with an address list no real DNS returns (a
/// dead IPv6 address ahead of a listener on loopback). Test-only, like [`fetch_with_timeout`].
#[doc(hidden)]
pub fn agent_with_resolver(
    connect: Duration,
    total: Duration,
    resolver: impl ureq::unversioned::resolver::Resolver,
) -> ureq::Agent {
    // Building ureq's client also builds its TLS configuration, which is where the crypto provider is
    // first set up (F011 1): count it, so an exit cannot tear the process down inside it.
    let _inflight = inflight::InFlight::enter();
    ureq::Agent::with_parts(
        ureq::Agent::config_builder()
            .timeout_connect(Some(connect))
            .timeout_global(Some(total))
            // D73: redirects are followed by hand in `send`, so each hop re-runs the cookie/agent/mixed
            // content rules; ureq must not follow or collapse them into one `call()`.
            .max_redirects(0)
            // The status is judged here, not by ureq: `send` raises it for the document paths (R4), and a
            // page's `fetch()` keeps it as a response — and a status ureq turned into an error takes its
            // headers and body with it.
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build(),
        // D170: ureq's `TlsConfig` cannot take a certificate verifier of its own, but its connector
        // chain can: the same chain it builds by default (an HTTP `CONNECT` proxy when the
        // environment names one, then TCP, then rustls), with a verifier that also knows the
        // certificate the user accepted. SOCKS is not part of it: that connector is behind a feature
        // this workspace does not enable, as it is in ureq's own default. The TLS configuration is
        // ureq's default one.
        ().chain(ConnectProxyConnector::default())
            .chain(TcpConnector::default())
            .chain(PinnedTlsConnector)
            .chain(MarkLocal),
        resolver,
    )
}

/// The last link of every agent's connector chain: it notes whether the connection it is handed went
/// to an address on this machine or the local network. ureq resolves a name before it looks in its
/// pool, so a public page's request is judged on the name's address now; a connection already pooled
/// for that name may have been opened to a local address by a load nobody judged (a URL the user
/// typed, after the name was rebound). [`Marked::is_open`] answers "closed" for such a connection
/// while the thread makes a request for a public page ([`PublicOnly`]), so the pool passes it over
/// and the request opens a new connection, which the resolver judges.
#[derive(Debug)]
struct MarkLocal;

impl<In: Transport> Connector<In> for MarkLocal {
    type Out = Marked<In>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(inner) = chained else {
            return Ok(None);
        };
        // Through the environment's proxy the connection is to the proxy, which is the user's own
        // and resolves the target itself.
        let proxied = details
            .config
            .proxy()
            .is_some_and(|proxy| !proxy.is_no_proxy(details.uri));
        let local = !proxied && details.addrs.iter().any(|a| site::local_address(a.ip()));
        Ok(Some(Marked { inner, local }))
    }
}

/// A connection, with whether [`MarkLocal`] saw it opened to a local address.
#[derive(Debug)]
struct Marked<T> {
    inner: T,
    local: bool,
}

impl<T: Transport> Transport for Marked<T> {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.inner.transmit_output(amount, timeout)
    }

    fn maybe_await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.inner.maybe_await_input(timeout)
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.inner.await_input(timeout)
    }

    fn is_open(&mut self) -> bool {
        let refused = self.local && PUBLIC_ONLY.with(std::cell::Cell::get);
        !refused && self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}

/// TLS as ureq's own rustls connector does it, with one difference: a chain is also accepted when its
/// end-entity certificate is the one the user accepted for this server (D170). Nothing else about the
/// handshake is relaxed — the signature, the protocol and the rest of the chain are checked as usual,
/// so an accepted certificate still proves possession of its own key.
#[derive(Debug)]
struct PinnedTlsConnector;

impl<In: Transport> Connector<In> for PinnedTlsConnector {
    type Out = Either<In, PinnedTransport>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(transport) = chained else {
            return Ok(None);
        };
        // Only https, and only once: a chain that is already TLS stays as it is.
        if !details.needs_tls() || transport.is_tls() {
            return Ok(Some(Either::A(transport)));
        }
        // Never send an https request unwrapped: with no server to verify, there is no connection.
        let Some((host, port)) = server_of_uri(details.uri) else {
            return Err(ureq::Error::Tls("no host to verify"));
        };
        let config = client_config(&host, port, details.config.tls_config())?;
        // rustls wants the name bare: an IPv6 literal is written `[::1]` in a URI.
        let bare = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(&host);
        let name = ServerName::try_from(bare.to_owned())
            .map_err(|_| ureq::Error::Tls("rustls invalid dns name"))?;

        let mut conn = ClientConnection::new(config, name).map_err(tls_error)?;
        let mut sock = TransportAdapter::new(transport.boxed(), details.current_time.clone());
        // ureq's own connector measures this timeout from the start of the connection (`details.now`);
        // only the crate-private setter takes that origin, so this one starts a moment later.
        sock.set_timeout(details.timeout);
        if let Err(err) = conn.complete_io(&mut sock) {
            return Err(handshake_error(err, take_refused()));
        }

        Ok(Some(Either::B(PinnedTransport {
            buffers: LazyBuffers::new(
                details.config.input_buffer_size(),
                details.config.output_buffer_size(),
            ),
            stream: StreamOwned { conn, sock },
        })))
    }
}

/// Most TLS configurations kept for reuse, one per (host, port) this process talked to. Past the bound an
/// arbitrary entry goes, so a page that names many hosts cannot grow the map without limit.
const MAX_TLS_CONFIGS: usize = 64;

/// The configurations already built, by (host, port). rustls keeps its resumption cache and session
/// tickets inside a [`ClientConfig`], so one built per connection made every connection a full handshake
/// (D224). The accepted-certificate table is read during each handshake, so a reused configuration still
/// honours an acceptance made after it was built.
type ConfigCache = Mutex<HashMap<(String, u16), Arc<ClientConfig>>>;

/// The process-wide [`ConfigCache`].
static TLS_CONFIG_CACHE: OnceLock<ConfigCache> = OnceLock::new();

/// The rustls client configuration for one server: ureq's own (Mozilla's roots, no client certificate),
/// with [`PinnedVerifier`] in place of the stock verifier, built once per (host, port) and then reused.
fn client_config(
    host: &str,
    port: u16,
    tls: &ureq::tls::TlsConfig,
) -> Result<Arc<ClientConfig>, ureq::Error> {
    // A certificate the user accepted is a session this run must not resume: rustls does not run the
    // verifier again on resumption, so a MITM session stored while the pin was accepted would carry
    // the verified jar's cookies after the pin is revoked. That host gets a fresh, uncached config
    // with resumption off; every other host keeps the shared cache.
    let accepted = certificate_accepted(host, port);
    let cache = TLS_CONFIG_CACHE.get_or_init(Mutex::default);
    let key = (host.to_owned(), port);
    if !accepted {
        let known = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(config) = known.get(&key) {
            return Ok(config.clone());
        }
    }
    #[cfg(test)]
    TLS_CONFIGS.with(|built| built.set(built.get() + 1));
    let provider = tls
        .unversioned_rustls_crypto_provider()
        .clone()
        .or_else(|| rustls::crypto::CryptoProvider::get_default().cloned())
        .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
    let roots = root_store(tls);
    let verifier = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
        .build()
        .map_err(|err| ureq::Error::Io(std::io::Error::other(err)))?;
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(rustls::ALL_VERSIONS)
        .expect("all TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedVerifier {
            inner: verifier,
            host: host.to_owned(),
            port,
        }))
        .with_no_client_auth();
    config.enable_sni = tls.use_sni();
    if accepted {
        config.resumption = rustls::client::Resumption::disabled();
    }
    let config = Arc::new(config);
    if accepted {
        return Ok(config);
    }
    let mut known = cache.lock().unwrap_or_else(|e| e.into_inner());
    // The build ran outside the lock, so another thread may have stored this key meanwhile: its entry is
    // as good as this one, and keeping it is what makes both threads' connections resume.
    if known.len() >= MAX_TLS_CONFIGS
        && let Some(oldest) = known.keys().next().cloned()
    {
        known.remove(&oldest);
    }
    known.insert(key, config.clone());
    Ok(config)
}

/// A failed handshake as the request carries it: rustls's own failure, and the certificate this
/// connection's verifier refused when it left one (D170).
fn handshake_error(err: std::io::Error, fingerprint: Option<[u8; 32]>) -> ureq::Error {
    match fingerprint {
        Some(fingerprint) => ureq::Error::Io(std::io::Error::other(HandshakeRefusal {
            fingerprint,
            inner: err,
        })),
        None => ureq::Error::Io(err),
    }
}

/// The trust anchors a chain is checked against: Mozilla's roots, which is the configuration ureq
/// builds unless told otherwise. Nothing in this workspace names another set, so another one is a
/// configuration mistake rather than a run-time condition; `PlatformVerifier` is not a feature of
/// this build, and ureq panics on it in the same way.
fn root_store(tls: &ureq::tls::TlsConfig) -> RootCertStore {
    match tls.root_certs() {
        ureq::tls::RootCerts::WebPki => RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        },
        other => panic!("unsupported root certificates for the pinning verifier: {other:?}"),
    }
}

/// A rustls failure as the io error ureq's own connector produces, so [`certificate_failure`] still
/// recognises it.
fn tls_error(err: rustls::Error) -> ureq::Error {
    ureq::Error::Io(std::io::Error::other(err))
}

/// rustls's own verifier, plus the one exception the user may grant: a chain whose end-entity
/// certificate is the certificate that server's failure showed is accepted, and every other one is
/// refused exactly as before (D170).
#[derive(Debug)]
struct PinnedVerifier {
    inner: Arc<WebPkiServerVerifier>,
    host: String,
    port: u16,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let leaf = fingerprint(end_entity);
        if let Err(refusal) = self.inner.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        ) {
            if pinned(&self.host, self.port, &leaf) {
                return Ok(ServerCertVerified::assertion());
            }
            // The certificate page has to name this certificate, and the acceptance binds to it: the
            // connector puts it into the error this handshake already returns (D170).
            REFUSED.with(|slot| *slot.borrow_mut() = Some(leaf));
            return Err(refusal);
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

/// The TLS transport: the same shape ureq's rustls connector hands back, so pooling, timeouts and EOF
/// behave as they do for a verified connection.
struct PinnedTransport {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl Transport for PinnedTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let output = &self.buffers.output()[..amount];
        self.stream.write_all(output)?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let input = self.buffers.input_append_buf();
        let amount = self.stream.read(input)?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

impl std::fmt::Debug for PinnedTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PinnedTransport").finish()
    }
}

/// ureq's own resolver, with a failed lookup reported as [`ureq::Error::HostNotFound`]. ureq only
/// raises that when a lookup succeeds with zero addresses; a real NXDOMAIN fails inside
/// `to_socket_addrs` and surfaces as `Error::Io`, indistinguishable from a socket error. The only
/// `Io` this resolver can produce is that lookup failure (a timeout is `Error::Timeout`).
#[derive(Debug, Default)]
struct DnsResolver(ureq::unversioned::resolver::DefaultResolver);

impl ureq::unversioned::resolver::Resolver for DnsResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        #[cfg(test)]
        if let Some(addrs) = test_names::resolve(self, uri) {
            return Ok(addrs);
        }
        self.0
            .resolve(uri, config, timeout)
            .map_err(|err| match err {
                ureq::Error::Io(_) => ureq::Error::HostNotFound,
                other => other,
            })
    }
}

/// Names a unit test answers with an address of its own choosing, so a host that is public by its
/// name can resolve to this machine the way a rebound name does. Per thread, because ureq resolves on
/// the thread that makes the request, and test builds only.
#[cfg(test)]
mod test_names {
    use std::cell::RefCell;
    use std::net::{IpAddr, SocketAddr};

    use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};

    thread_local! {
        // bounded: a test names one or two hosts.
        static NAMES: RefCell<Vec<(String, IpAddr)>> = const { RefCell::new(Vec::new()) };
    }

    /// From now on, on this thread, `host` resolves to `ip` (the latest answer for a name wins, as a
    /// rebound name's does).
    pub(crate) fn answer(host: &str, ip: IpAddr) {
        NAMES.with(|names| names.borrow_mut().push((host.to_ascii_lowercase(), ip)));
    }

    pub(super) fn resolve(
        resolver: &impl Resolver,
        uri: &ureq::http::Uri,
    ) -> Option<ResolvedSocketAddrs> {
        let host = uri.host()?.to_ascii_lowercase();
        let ip = NAMES.with(|names| {
            names
                .borrow()
                .iter()
                .rev()
                .find(|(name, _)| *name == host)
                .map(|(_, ip)| *ip)
        })?;
        let port = uri
            .port_u16()
            .unwrap_or(if uri.scheme_str() == Some("https") {
                443
            } else {
                80
            });
        let mut addrs = resolver.empty();
        addrs.push(SocketAddr::new(ip, port));
        Some(addrs)
    }
}

/// [`DnsResolver`] that refuses a name resolving to this machine or the local network. The addresses
/// it returns are the ones connected to, so a name that answered a public address to
/// [`site::private_network_refusal`] and a local one now (DNS rebinding) reaches nothing. The
/// environment's HTTP proxy, resolved through here too, is the user's own and is let through.
///
/// A cross-origin agent refuses `always`. Every other agent refuses only while the request it makes
/// was made for a public page ([`PublicOnly`]): the shared agent keeps the cookie jar a page's own
/// requests need, so it cannot be swapped for another, and the same agent serves the user's typed
/// `localhost`, which must still connect.
#[derive(Debug, Default)]
struct PublicResolver {
    dns: DnsResolver,
    always: bool,
}

impl PublicResolver {
    fn always() -> PublicResolver {
        PublicResolver {
            dns: DnsResolver::default(),
            always: true,
        }
    }

    fn when_asked() -> PublicResolver {
        PublicResolver::default()
    }
}

impl ureq::unversioned::resolver::Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addrs = self.dns.resolve(uri, config, timeout)?;
        let judged = self.always || PUBLIC_ONLY.with(std::cell::Cell::get);
        let proxy = config.proxy().is_some_and(|proxy| proxy.uri() == uri);
        // Where a host answered decides whether its pages are public: any lookup that found it
        // outside marks it public, and only a top-level load's may mark it local. Behind a proxy the
        // proxy resolves the name and nothing is learned.
        if !proxy && let Some(host) = uri.host() {
            site::record_resolved(
                host,
                addrs.iter().map(|a| a.ip()),
                TOP_LEVEL.with(std::cell::Cell::get),
            );
        }
        if judged && !proxy && addrs.iter().any(|a| site::local_address(a.ip())) {
            return Err(ureq::Error::Io(std::io::Error::other(
                "a public page may not reach this machine or the local network",
            )));
        }
        Ok(addrs)
    }
}

thread_local! {
    /// Set while this thread makes a request for a public page ([`PublicOnly`]). ureq's blocking
    /// client resolves on the thread that makes the request, so the resolver sees the flag.
    static PUBLIC_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// Set while this thread makes one hop of a top-level load ([`TopLevel`]), so the resolver
    /// records where the host answered.
    static TOP_LEVEL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While it lives, the hop this thread makes is a top-level load's: the resolver records its host's
/// addresses. Dropping it puts back what was there.
struct TopLevel(bool);

impl TopLevel {
    fn enter(top_level: bool) -> TopLevel {
        TopLevel(TOP_LEVEL.with(|flag| flag.replace(top_level)))
    }
}

impl Drop for TopLevel {
    fn drop(&mut self) {
        TOP_LEVEL.with(|flag| flag.set(self.0));
    }
}

/// While it lives, every connection this thread opens through an agent of this crate is held to a
/// public page's limit: no address on this machine or the local network. Held around one hop of a
/// request made for a public document, so the page's own-host requests are judged by the address
/// dialled, as its cross-origin ones are. Dropping it puts back what was there.
struct PublicOnly(bool);

impl PublicOnly {
    fn enter(public: bool) -> PublicOnly {
        PublicOnly(PUBLIC_ONLY.with(|flag| flag.replace(public || flag.get())))
    }
}

impl Drop for PublicOnly {
    fn drop(&mut self) {
        PUBLIC_ONLY.with(|flag| flag.set(self.0));
    }
}

/// Names a ureq failure for `url`. A failed lookup stays `Transport { source: HostNotFound }` (see
/// [`DnsResolver`]) and a timeout `Transport { source: Timeout(_) }`; `Display` words both
/// distinctly and callers match on the ureq variant.
fn transport_error(url: &str, err: ureq::Error) -> NetError {
    let url = url.to_owned();
    match err {
        ureq::Error::StatusCode(status) => NetError::Status { url, status },
        source => NetError::Transport { url, source },
    }
}

/// What [`load`] read: the bytes, the `charset` label of a response's `Content-Type` header, which
/// outranks a `<meta>` declaration when decoding, the `Content-Type` itself, which says whether the
/// body is a page, an image or text, the `Content-Disposition` a top-level download decision
/// needs (a file read from disk has neither header), and the whole `Content-Security-Policy` a
/// document's scripts are held to ([`ScriptPolicy`]; `None` when the response carried none).
#[derive(Debug)]
pub struct Loaded {
    pub bytes: Vec<u8>,
    pub charset: Option<String>,
    pub content_type: Option<String>,
    pub content_disposition: Option<String>,
    /// The response's `Last-Modified` (nothing for a local file; a cache hit carries the date its
    /// stored response had): what `document.lastModified` reports.
    pub last_modified: Option<String>,
    pub csp: Option<String>,
    /// The response's `Referrer-Policy`, parsed: the next navigation this document starts sends what
    /// it allows. A local file carries the default (no header).
    pub referrer_policy: ReferrerPolicy,
    /// The final response's `Refresh` header, as sent: the shell parses it with the meta-refresh
    /// parser (an HTTP `Refresh` is the same instruction as `<meta http-equiv=refresh>`).
    pub refresh: Option<String>,
}

impl Loaded {
    /// The policy this document's scripts and requests must satisfy, or `None` when the response
    /// carried neither a `Content-Security-Policy` nor a `Referrer-Policy` that says something.
    pub fn script_policy(&self) -> Option<ScriptPolicy> {
        ScriptPolicy::of_response(self.csp.as_deref(), self.referrer_policy)
    }
}

/// Fetches `http://`/`https://` targets and reads anything else from disk.
pub fn load(target: &str) -> Result<Loaded, NetError> {
    if is_url(target) {
        get_shared(target, MAX_BODY_BYTES, Accept::Document.value())
    } else {
        read_file(target).map(|bytes| Loaded {
            bytes,
            charset: None,
            content_type: None,
            content_disposition: None,
            last_modified: None,
            csp: None,
            referrer_policy: ReferrerPolicy::default(),
            refresh: None,
        })
    }
}

/// A top-level document response as the wire gave it: the body, the final URL after redirects and
/// the status, including a 4xx/5xx status. A local file records its own `file:///…` URL as the final
/// URL, so the address it is shown under names the file. The caller decides whether an error status's
/// body is shown (a browser renders the server's own error page); [`load`] and [`fetch`] keep R4 and
/// still refuse a non-2xx. Transport failures and an oversized body are errors here too.
#[derive(Debug)]
pub struct DocumentResponse {
    pub loaded: Loaded,
    pub final_url: String,
    pub status: u16,
}

/// The document path: GET a top-level document without throwing away a 4xx/5xx body. A local file
/// has no status and is reported as 200, like [`load`]. First-party, like [`load`]: the shared
/// agent's cookie jar and HTTP cache both apply (D30, D40).
pub fn load_document(target: &str) -> Result<DocumentResponse, NetError> {
    load_document_from(None, target)
}

/// [`load_document`], told which page started the navigation. A navigation another site started (a
/// link, `location=`, a GET form or a redirect chain) must not carry this site's `SameSite=Strict`
/// cookies (RFC 6265bis 5.2); a typed URL, a bookmark or a history move has no initiator and the
/// site's own page names itself, so both send every cookie.
pub fn load_document_from(
    initiator: Option<&str>,
    target: &str,
) -> Result<DocumentResponse, NetError> {
    if is_url(target) {
        send(
            agent(),
            target,
            MAX_BODY_BYTES,
            Shape::get(),
            Some(true),
            Accept::Document.value(),
            Route::top_from(initiator),
        )
        .map(|raw| DocumentResponse {
            loaded: raw.body,
            final_url: raw.final_url,
            status: raw.status,
        })
    } else {
        // A restored file tab arrives as the file URL the session saved (D191); anything else is
        // already the path to read.
        let path = file_target_path(target);
        let read = match &path {
            Some(path) => load(path.to_string_lossy().as_ref()),
            None => load(target),
        };
        read.map(|loaded| DocumentResponse {
            loaded,
            final_url: path
                .as_deref()
                .or(Some(Path::new(target)))
                .and_then(file_url)
                .unwrap_or_else(|| target.to_owned()),
            status: 200,
        })
    }
}

/// A top-level GET after its headers, before its body: what a caller decides with, the body still on
/// the wire. [`document_from`] runs it through the same agent, redirect, HSTS, cookie and certificate
/// rules as [`load_document_from`]; [`read`](Self::read) is what that function does with the body, and
/// [`stream`](Self::stream) copies it to a writer in chunks, so a download is never held in memory.
pub struct FetchedDocument {
    pub status: u16,
    pub final_url: String,
    pub content_type: Option<String>,
    pub content_disposition: Option<String>,
    /// The response's `Last-Modified`, as sent or as stored: `document.lastModified` reports it verbatim.
    pub last_modified: Option<String>,
    pub csp: Option<String>,
    /// The response's `Referrer-Policy`, parsed: the next navigation this document starts sends what
    /// it allows.
    pub referrer_policy: ReferrerPolicy,
    pub refresh: Option<String>,
    charset: Option<String>,
    /// The URL that was asked for, which every error names (not the hop a redirect ended on).
    url: String,
    limit: usize,
    body: FetchedBody,
    /// The key and headers the cache would store this response under, held until the body is read:
    /// the same tail [`send_once`] runs for a subresource, and [`read`](Self::read) runs here.
    key: Option<cache::Key>,
    meta: Option<cache::Meta>,
    /// How many redirects the request followed: a redirected response belongs to another URL, so it
    /// is never stored (R5), and the entry this URL had is dropped.
    redirects: usize,
}

enum FetchedBody {
    /// The cached copy: the HTTP cache keeps neither status nor other headers, so a hit is a `200`
    /// with the body and date it stored.
    Cached(Arc<Vec<u8>>),
    /// The response body, not yet read.
    Live(ureq::Body),
}

impl FetchedDocument {
    /// The policy this document's scripts must satisfy, exactly as [`Loaded::script_policy`].
    pub fn script_policy(&self) -> Option<ScriptPolicy> {
        ScriptPolicy::of_response(self.csp.as_deref(), self.referrer_policy)
    }

    /// The charset label the response's `Content-Type` named, if any: what [`decode`] needs when the
    /// body is rendered.
    pub fn charset(&self) -> Option<&str> {
        self.charset.as_deref()
    }

    /// The same response with its body cap replaced, for a caller that streams a download (a large
    /// cap) and reads a page (the page cap) from the one response. The cap applies to the read or the
    /// stream that follows, never to the request itself.
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// The body, whole, at most the limit — what [`load_document_from`] reads. A body past the limit
    /// is refused with [`NetError::BodyTooLarge`]. Once it is read, the response goes through the
    /// cache tail [`send_once`] runs for a subresource: a storable first-hop `200` is stored, and
    /// anything else — a redirected, non-storable or failed answer — drops what the URL had.
    pub fn read(self) -> Result<Loaded, NetError> {
        let FetchedDocument {
            status,
            final_url,
            content_type,
            content_disposition,
            last_modified,
            csp,
            referrer_policy,
            refresh,
            charset,
            url,
            limit,
            body,
            key,
            meta,
            redirects,
        } = self;
        let mut loaded = Loaded {
            bytes: Vec::new(),
            charset,
            content_type,
            content_disposition,
            last_modified,
            csp,
            referrer_policy,
            refresh,
        };
        match body {
            FetchedBody::Cached(bytes) => {
                if bytes.len() > limit {
                    return Err(NetError::BodyTooLarge { url, limit });
                }
                loaded.bytes = bytes.as_ref().clone();
            }
            FetchedBody::Live(body) => {
                loaded.bytes = match read_body(&url, limit, body) {
                    Ok(bytes) => bytes,
                    Err(err) => {
                        // A body that never arrived is no page: the copy the URL had is gone with it.
                        if let Some(key) = &key {
                            cache::remove(key);
                        }
                        return Err(err);
                    }
                };
            }
        }
        if let Some(key) = key {
            match (&meta, status) {
                (Some(meta), 200)
                    if redirects == 0 && cache::storable(meta, loaded.bytes.len()) =>
                {
                    let hit = cache::Hit {
                        bytes: Arc::new(loaded.bytes.clone()),
                        charset: loaded.charset.clone(),
                        final_url,
                        content_type: loaded.content_type.clone(),
                        content_disposition: loaded.content_disposition.clone(),
                        csp: loaded.csp.clone(),
                        referrer_policy: loaded.referrer_policy,
                        last_modified: loaded.last_modified.clone(),
                    };
                    cache::store(key, hit, meta);
                }
                _ => cache::remove(&key),
            }
        }
        Ok(loaded)
    }

    /// The body into `out`, chunk by chunk, at most the limit, returning the bytes written. A body
    /// past the limit stops with [`NetError::BodyTooLarge`]; the chunks already written stay written.
    /// A set `stop` ends the stream at the next chunk with [`StreamError::Stopped`], so a shell's Esc
    /// reaches a transfer already in flight. A download is not the page a cached copy holds, so
    /// streaming it drops that copy.
    pub fn stream(self, out: &mut dyn Write, stop: &AtomicBool) -> Result<u64, StreamError> {
        let FetchedDocument {
            url,
            limit,
            body,
            key,
            ..
        } = self;
        let written = match body {
            FetchedBody::Cached(bytes) => {
                if bytes.len() > limit {
                    return Err(StreamError::Net(NetError::BodyTooLarge { url, limit }));
                }
                out.write_all(&bytes).map_err(StreamError::Write)?;
                Ok(bytes.len() as u64)
            }
            FetchedBody::Live(body) => {
                let mut reader = body.into_with_config().limit(limit as u64).reader();
                copy_body(&url, limit, &mut reader, out, stop)
            }
        };
        if let Some(key) = &key {
            cache::remove(key);
        }
        written
    }
}

/// Why [`FetchedDocument::stream`] stopped: the fetch or the cap (the errors
/// [`FetchedDocument::read`] gives), or the caller's own writer.
#[derive(Debug)]
pub enum StreamError {
    Net(NetError),
    Write(std::io::Error),
    /// The caller's stop flag was set while the body was still arriving: the stream ended at the
    /// next chunk, not as a failure of the transfer.
    Stopped,
}

impl std::fmt::Display for StreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StreamError::Net(err) => write!(f, "{err}"),
            StreamError::Write(err) => write!(f, "failed to write the download: {err}"),
            StreamError::Stopped => write!(f, "the download was stopped"),
        }
    }
}

impl std::error::Error for StreamError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StreamError::Net(err) => Some(err),
            StreamError::Write(err) => Some(err),
            StreamError::Stopped => None,
        }
    }
}

/// [`read`](FetchedDocument::read)'s and [`stream`](FetchedDocument::stream)'s body chunk: one
/// 16 KiB buffer at a time, so a body that dies mid-transfer is counted as far as it came instead of
/// costing nothing.
const BODY_CHUNK: usize = 16 * 1024;

/// A body read's `err`, as both body paths report it: the cap names the URL, and anything else is a
/// transport failure. ureq's own error names no URL.
fn body_error(url: &str, limit: usize, err: std::io::Error) -> NetError {
    match ureq::Error::from(err) {
        ureq::Error::BodyExceedsLimit(_) => NetError::BodyTooLarge {
            url: url.to_owned(),
            limit,
        },
        other => transport_error(url, other),
    }
}

/// Reads a buffered body one [`BODY_CHUNK`] at a time, counting every chunk as it arrives: a server
/// that promises a `Content-Length` and closes early is a transfer this process paid for, though the
/// load still fails. A body past `limit` stops with the same `BodyTooLarge` the streaming path gives.
fn read_body(url: &str, limit: usize, body: ureq::Body) -> Result<Vec<u8>, NetError> {
    let mut reader = body.into_with_config().limit(limit as u64).reader();
    let mut bytes = Vec::new();
    let mut buf = [0u8; BODY_CHUNK];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(bytes),
            Ok(read) => {
                NET_BYTES.fetch_add(read as u64, Ordering::Relaxed);
                bytes.extend_from_slice(&buf[..read]);
            }
            Err(err) => return Err(body_error(url, limit, err)),
        }
    }
}

/// Copies a streamed body to `out`, holding one chunk at a time. A body past `limit` is refused with
/// the same [`NetError::BodyTooLarge`] the buffered read gives, rather than ureq's own error, which
/// names no URL.
fn copy_body(
    url: &str,
    limit: usize,
    reader: &mut dyn Read,
    out: &mut dyn Write,
    stop: &AtomicBool,
) -> Result<u64, StreamError> {
    let mut buf = [0u8; BODY_CHUNK];
    let mut total = 0u64;
    loop {
        // Esc while the body is still arriving ends the stream at the next chunk; the temp file is
        // the download path's to remove (review of 43634cb).
        if stop.load(Ordering::Relaxed) {
            return Err(StreamError::Stopped);
        }
        let read = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => read,
            Err(err) => return Err(StreamError::Net(body_error(url, limit, err))),
        };
        NET_BYTES.fetch_add(read as u64, Ordering::Relaxed);
        out.write_all(&buf[..read]).map_err(StreamError::Write)?;
        total += read as u64;
    }
    Ok(total)
}

/// GET a top-level document and stop after its headers: the same request, redirects, cookies, HSTS
/// and certificate rules as [`load_document_from`], with the body unread. `target` is an `http://` or
/// `https://` URL; a local file is [`load_document`]'s business. A page's body is [`read`](FetchedDocument::read)
/// with [`MAX_BODY_BYTES`]; a saved one streams with [`MAX_DOWNLOAD_BYTES`].
pub fn document_from(initiator: Option<&str>, target: &str) -> Result<FetchedDocument, NetError> {
    document_from_with_limit(initiator, target, MAX_BODY_BYTES)
}

/// [`document_from`] with the body cap set to `limit` bytes, so a caller saving a download can allow
/// more than a page holds and a test can prove a smaller cap.
pub fn document_from_with_limit(
    initiator: Option<&str>,
    target: &str,
    limit: usize,
) -> Result<FetchedDocument, NetError> {
    document_start(
        agent(),
        initiator,
        None,
        target,
        limit,
        Some(true),
        true,
        None,
        ReferrerPolicy::default(),
        None,
    )
}

/// [`document_from`] for a top-level response that is streamed to a file if it turns out to be one: the
/// body cap is [`MAX_DOWNLOAD_BYTES`], and the request runs without the agent's `timeout_global` under
/// [`DOWNLOAD_BODY_TIMEOUT`] for its body, so a file slower than about 8 MiB/s still saves. The agent is
/// the shared one: its jar is the session the download has to carry.
pub fn document_download_from(
    initiator: Option<&str>,
    target: &str,
) -> Result<FetchedDocument, NetError> {
    document_download_from_with_referrer(initiator, target, ReferrerPolicy::default())
}

/// [`document_download_from`], carrying the starting page's `Referrer-Policy`: every hop of the
/// navigation sends the `Referer` that policy allows.
pub fn document_download_from_with_referrer(
    initiator: Option<&str>,
    target: &str,
    referrer_policy: ReferrerPolicy,
) -> Result<FetchedDocument, NetError> {
    document_download_from_with_referrer_and_policy(initiator, target, referrer_policy, None)
}

/// [`document_download_from_with_referrer`], carrying the submitting document's `form-action` for a
/// GET form, with the submitting document's own URL as the document it is judged against: every
/// redirect hop is judged by it before its request goes out, as a POST's hops are, so an allowed
/// action that answers 302 to a URL the policy refuses is never sent the form's query. The document
/// URL is its own argument, not `initiator`: a `data:` or `file:` page has no http(s) initiator, and
/// its policy still judges the form's hops.
pub fn document_download_from_with_referrer_and_policy(
    initiator: Option<&str>,
    target: &str,
    referrer_policy: ReferrerPolicy,
    form_policy: Option<(&ScriptPolicy, &str)>,
) -> Result<FetchedDocument, NetError> {
    document_start(
        agent(),
        initiator,
        None,
        target,
        MAX_DOWNLOAD_BYTES,
        Some(true),
        true,
        Some(DOWNLOAD_BODY_TIMEOUT),
        referrer_policy,
        form_policy,
    )
}

/// [`document_download_from_with_referrer_and_policy`] for a reload or a history move: the
/// `SameSite=Strict` rule judges the navigation by `reached_via`, the page the history entry was
/// first reached with (RFC 6265bis 5.2), while `initiator` stays the load's own for the `Referer`
/// and the private-network rule. A move names no initiator of its own, as a typed load does not.
pub fn document_download_revisiting(
    initiator: Option<&str>,
    reached_via: Option<&str>,
    target: &str,
    referrer_policy: ReferrerPolicy,
    form_policy: Option<(&ScriptPolicy, &str)>,
) -> Result<FetchedDocument, NetError> {
    document_start(
        agent(),
        initiator,
        reached_via,
        target,
        MAX_DOWNLOAD_BYTES,
        Some(true),
        true,
        Some(DOWNLOAD_BODY_TIMEOUT),
        referrer_policy,
        form_policy,
    )
}

/// [`document_from_with_limit`], where `retry` says whether a revalidated entry that has since gone
/// may be asked for again (P2-13, the same rule [`send_once`] follows).
#[allow(clippy::too_many_arguments)]
fn document_start(
    agent: &ureq::Agent,
    initiator: Option<&str>,
    reached_via: Option<&str>,
    target: &str,
    limit: usize,
    cache: Option<bool>,
    retry: bool,
    save: Option<Duration>,
    referrer_policy: ReferrerPolicy,
    form_policy: Option<(&ScriptPolicy, &str)>,
) -> Result<FetchedDocument, NetError> {
    let route = Route {
        // A GET form's hop is judged with the page that submitted it as the document, the same
        // `form-action` rule a POST's hops get.
        form_policy,
        // An ordinary load is judged by its initiator; a move or reload of a history entry passes
        // how that entry was first reached, without giving the load an initiator of its own.
        reached_via: reached_via.or(initiator),
        ..Route::top_from_with_referrer(initiator, referrer_policy)
    };
    let started = match send_start(
        agent,
        target,
        Shape::get(),
        cache,
        Accept::Document.value(),
        route,
        save,
    )? {
        Start::Cached(hit) => return fetched_from_hit(hit, target, limit),
        Start::Live(started) => started,
    };
    if let Some(key) = &started.key
        && started.validators.is_some()
        && started.status == 304
    {
        if let Some(hit) = cache::revalidated(key, &cache_meta(started.resp.headers())) {
            // The revalidated copy is judged like the fresh one: its bytes belong to the URL it came
            // from, and no hop of this request went there.
            if let Some(err) = cached_copy_refusal(&hit, route) {
                return Err(err);
            }
            return fetched_from_hit(hit, target, limit);
        }
        if retry {
            return document_start(
                agent,
                initiator,
                reached_via,
                target,
                limit,
                cache,
                false,
                save,
                referrer_policy,
                form_policy,
            );
        }
    }
    let meta = started
        .key
        .as_ref()
        .map(|_| cache_meta(started.resp.headers()));
    let redirects = started.redirects;
    let key = started.key;
    let body = started.resp.into_body();
    // ureq keeps any quotes around the label (`charset="utf-8"`); encoding_rs would reject them.
    let charset = body
        .charset()
        .map(|label| label.trim_matches(['"', '\'']).to_owned());
    Ok(FetchedDocument {
        status: started.status,
        final_url: started.final_url,
        content_type: started.content_type,
        content_disposition: started.content_disposition,
        last_modified: started.last_modified,
        csp: started.csp,
        referrer_policy: started.referrer_policy,
        refresh: started.refresh,
        charset,
        url: target.to_owned(),
        limit,
        body: FetchedBody::Live(body),
        key,
        meta,
        redirects,
    })
}

/// A cached response as a [`FetchedDocument`], held to `limit` as [`cached_response`] holds it.
fn fetched_from_hit(hit: cache::Hit, url: &str, limit: usize) -> Result<FetchedDocument, NetError> {
    if hit.bytes.len() > limit {
        return Err(NetError::BodyTooLarge {
            url: url.to_owned(),
            limit,
        });
    }
    Ok(FetchedDocument {
        status: 200,
        final_url: hit.final_url,
        content_type: hit.content_type,
        content_disposition: hit.content_disposition,
        // The stored copy carries the date its response did, so a reload does not report "now".
        last_modified: hit.last_modified,
        csp: hit.csp,
        referrer_policy: hit.referrer_policy,
        // The cache keeps no status and no headers: a hit carries no `Refresh`.
        refresh: None,
        charset: hit.charset,
        url: url.to_owned(),
        limit,
        body: FetchedBody::Cached(hit.bytes),
        // Already stored: reading it has nothing to file.
        key: None,
        meta: None,
        redirects: 0,
    })
}

/// The file a `file:///…` target names, `None` for a plain path.
fn file_target_path(target: &str) -> Option<PathBuf> {
    if !target
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"))
    {
        return None;
    }
    blitz_traits::net::Url::parse(target)
        .ok()?
        .to_file_path()
        .ok()
}

/// The address a file read records: the canonical `file:///…` URL of the file itself, so a launch on
/// a bare name (`meow-shell index.html`) records the file it opened instead of the host reading
/// `parse_entry` gives that name. `None` when no URL can name the file.
fn file_url(path: &Path) -> Option<String> {
    let absolute = std::fs::canonicalize(path).ok()?;
    blitz_traits::net::Url::from_file_path(absolute)
        .ok()
        .map(|url| url.to_string())
}

/// GETs `url` and returns the response body, erroring on any non-2xx status or an oversized body.
pub fn fetch(url: &str) -> Result<Vec<u8>, NetError> {
    get_shared(url, MAX_BODY_BYTES, Accept::Document.value()).map(|loaded| loaded.bytes)
}

/// Like [`fetch`] but with the connect and overall timeouts both set to `timeout`, so a test can
/// prove the timeout without waiting out [`TOTAL_TIMEOUT`]. Builds a fresh agent each call.
pub fn fetch_with_timeout(url: &str, timeout: Duration) -> Result<Vec<u8>, NetError> {
    get(
        &build_agent(timeout, timeout),
        url,
        MAX_BODY_BYTES,
        Accept::Document.value(),
    )
    .map(|loaded| loaded.bytes)
}

/// Like [`fetch`] but with the body cap set to `limit` bytes, so a test can prove [`MAX_BODY_BYTES`]
/// without a server sending 32 MiB. Production always reads with [`MAX_BODY_BYTES`].
pub fn fetch_with_limit(url: &str, limit: usize) -> Result<Vec<u8>, NetError> {
    get_shared(url, limit, Accept::Document.value()).map(|loaded| loaded.bytes)
}

/// A GET on the shared agent (cookie jar, HTTP cache).
fn get_shared(url: &str, limit: usize, accept: &str) -> Result<Loaded, NetError> {
    get_final(agent(), url, limit, Some(true), accept, Route::top()).map(|(loaded, _)| loaded)
}

/// A GET that neither uses nor fills the HTTP cache (the test agents with their own timeouts).
fn get(agent: &ureq::Agent, url: &str, limit: usize, accept: &str) -> Result<Loaded, NetError> {
    get_final(agent, url, limit, None, accept, Route::top()).map(|(loaded, _)| loaded)
}

/// File a stale cache copy under `url` whose bytes came from `final_url`, with `etag` as its
/// validator, for a test that needs an entry the current rules cannot produce: a response that came
/// through a redirect is not stored in the HTTP cache, so a live load can no longer leave a stale
/// copy filed under one URL and fetched through another. Not part of the browser's behaviour;
/// nothing in a normal run calls it.
#[doc(hidden)]
pub fn seed_stale_copy(url: &str, final_url: &str, etag: &str, body: &[u8]) {
    cache::store(
        cache::Key {
            site: site::partition_of(url),
            url: url.to_owned(),
            first_party: true,
        },
        cache::Hit {
            bytes: Arc::new(body.to_vec()),
            charset: None,
            final_url: final_url.to_owned(),
            content_type: Some("text/html".to_owned()),
            content_disposition: None,
            csp: None,
            referrer_policy: ReferrerPolicy::default(),
            last_modified: None,
        },
        &cache::Meta {
            cache_control: "no-cache".to_owned(),
            etag: Some(etag.to_owned()),
            ..cache::Meta::default()
        },
    );
}

/// POSTs `body` as a form submission made by the document at `doc_url` (S4). Same cap, timeouts,
/// status handling and error naming as [`post`], plus the two rules a cross-site POST needs: the shared
/// agent — and so the cookies the *target's* site stored — only when `url` is on the document's own
/// site, and an `Origin` header naming the submitting document's origin either way. A cross-site POST
/// therefore sends no cookies at all, which is the plain equivalent of the Lax default browsers apply
/// to a form POST, and the target can still see that no page of its own made the request.
pub fn post_for(
    doc_url: &str,
    url: &str,
    content_type: &str,
    body: &[u8],
) -> Result<(Loaded, String), NetError> {
    post_for_with_referrer_and_policy(
        doc_url,
        url,
        content_type,
        body,
        ReferrerPolicy::default(),
        None,
    )
}

/// [`post_for`], carrying the submitting document's `form-action` policy: each redirect hop is judged
/// before its request goes out, so a hop to an origin the policy refuses is never sent the body.
pub fn post_for_with_policy(
    doc_url: &str,
    url: &str,
    content_type: &str,
    body: &[u8],
    policy: Option<&ScriptPolicy>,
) -> Result<(Loaded, String), NetError> {
    post_for_with_referrer_and_policy(
        doc_url,
        url,
        content_type,
        body,
        ReferrerPolicy::default(),
        policy,
    )
}

/// [`post_for`], carrying the submitting document's `Referrer-Policy`: the POST's `Referer` follows
/// what the page allows.
pub fn post_for_with_referrer(
    doc_url: &str,
    url: &str,
    content_type: &str,
    body: &[u8],
    referrer_policy: ReferrerPolicy,
) -> Result<(Loaded, String), NetError> {
    post_for_with_referrer_and_policy(doc_url, url, content_type, body, referrer_policy, None)
}

/// [`post_for_with_referrer`], carrying the document's `form-action`: every redirect hop is judged by
/// it before its request goes out.
pub fn post_for_with_referrer_and_policy(
    doc_url: &str,
    url: &str,
    content_type: &str,
    body: &[u8],
    referrer_policy: ReferrerPolicy,
    policy: Option<&ScriptPolicy>,
) -> Result<(Loaded, String), NetError> {
    post_for_with_limit_and_referrer(
        doc_url,
        url,
        content_type,
        body,
        MAX_BODY_BYTES,
        referrer_policy,
        policy,
    )
}

/// Like [`post_for`] with the cap set to `limit` bytes for both bodies, so a test can prove it without
/// 32 MiB. Production always uses [`post_for`].
pub fn post_for_with_limit(
    doc_url: &str,
    url: &str,
    content_type: &str,
    body: &[u8],
    limit: usize,
) -> Result<(Loaded, String), NetError> {
    post_for_with_limit_and_referrer(
        doc_url,
        url,
        content_type,
        body,
        limit,
        ReferrerPolicy::default(),
        None,
    )
}

/// [`post_for_with_limit`], with the submitter's `Referrer-Policy` and (when the document has one) its
/// `form-action` policy.
fn post_for_with_limit_and_referrer(
    doc_url: &str,
    url: &str,
    content_type: &str,
    body: &[u8],
    limit: usize,
    referrer_policy: ReferrerPolicy,
    policy: Option<&ScriptPolicy>,
) -> Result<(Loaded, String), NetError> {
    if body.len() > limit {
        return Err(NetError::BodyTooLarge {
            url: url.to_owned(),
            limit,
        });
    }
    let origin = site::origin(doc_url);
    let mut origin_header: [(&str, &str); 1] = [("origin", "")];
    let mut shape = Shape::post(content_type, body);
    if let Some(origin) = &origin {
        origin_header[0] = ("origin", origin.as_str());
        shape = shape.headers(&origin_header);
    }
    // D73: the jar is picked per hop against `doc_url`, so a POST — or a redirect of one — to another
    // site carries no cookie, and a 307/308 that keeps the method keeps that rule. A form POST is a
    // navigation, though, so what a cross-site hop's response sets is kept (D177).
    send(
        agent(),
        url,
        limit,
        shape,
        None,
        Accept::Document.value(),
        Route::for_form_post_with_policy(doc_url, referrer_policy, policy),
    )
    .and_then(|raw| raw.success(url))
}

/// Like [`get`], also returning the URL the body came from after redirects. `cache` is `Some(true)`
/// for a first-party request (it used the cookie jar) and `Some(false)` for a cookie-less one, which
/// the HTTP cache keeps apart (D40); `None` bypasses the cache. `accept` is the request's `Accept`,
/// and the cache path below sends it on any request it makes.
fn get_final(
    agent: &ureq::Agent,
    url: &str,
    limit: usize,
    cache: Option<bool>,
    accept: &str,
    route: Route<'_>,
) -> Result<(Loaded, String), NetError> {
    send(agent, url, limit, Shape::get(), cache, accept, route).and_then(|raw| raw.success(url))
}

/// The headers every request carries, whatever its body state is: what this caller can use, and the
/// one language we have. Generic over ureq's builder so the GET and POST paths cannot drift.
fn with_common_headers<B>(
    request: ureq::RequestBuilder<B>,
    accept: &str,
) -> ureq::RequestBuilder<B> {
    request
        .header("accept", accept)
        .header("accept-language", ACCEPT_LANGUAGE)
}

/// The response headers the HTTP cache reads, copied before the body is consumed.
fn cache_meta(headers: &ureq::http::HeaderMap) -> cache::Meta {
    let one = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.trim().to_owned())
    };
    let all = |name: &str| {
        headers
            .get_all(name)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .collect::<Vec<_>>()
            .join(", ")
    };
    cache::Meta {
        cache_control: all("cache-control"),
        expires: one("expires"),
        date: one("date"),
        age: one("age"),
        etag: one("etag"),
        last_modified: one("last-modified"),
        vary: Some(all("vary")).filter(|v| !v.is_empty()),
    }
}

/// A stored response as if it had just come off the wire, held to the caller's size limit. The cache
/// keeps no status and no headers but the response's date, so a hit is a `200` with its body and that
/// date: the document paths never read the rest, and a page's `fetch()` bypasses the cache rather than
/// be told a body has no headers.
fn cached_response(hit: cache::Hit, url: &str, limit: usize) -> Result<Raw, NetError> {
    if hit.bytes.len() > limit {
        return Err(NetError::BodyTooLarge {
            url: url.to_owned(),
            limit,
        });
    }
    Ok(Raw {
        status: 200,
        headers: Vec::new(),
        body: Loaded {
            bytes: hit.bytes.as_ref().clone(),
            charset: hit.charset,
            content_type: hit.content_type,
            content_disposition: hit.content_disposition,
            // The stored copy carries the date its response did, so a reload does not report "now".
            last_modified: hit.last_modified,
            csp: hit.csp,
            referrer_policy: hit.referrer_policy,
            // The cache keeps no status and no headers: a hit carries no `Refresh`.
            refresh: None,
        },
        final_url: hit.final_url,
        redirects: 0,
    })
}

/// What a document's `Content-Security-Policy` says about its scripts (S13). One header value holds
/// one or more policies separated by commas, and every policy that mentions `script-src` (else
/// `default-src`) must allow a script for it to run: that intersection is the spec's rule, and it is
/// what stops a second, looser policy from opening what the first one closed.
///
/// Only the sources this build can judge take part: `'none'`, `'self'`, `'unsafe-inline'`,
/// `'nonce-…'`, a scheme (`https:`, `data:`, `blob:`), a host (with an optional scheme, a `*.`
/// subdomain wildcard and a path) and `*`. A token it cannot judge (`'report-sample'`, a bare path)
/// is ignored, as a browser ignores an invalid source expression; a directive left with no source is
/// an empty source list, which matches nothing — the fail-closed choice "a CSP directive with no
/// judgeable source restricts everything". Only a directive absent from the policy says nothing.
/// `script-src-attr` falls back to `script-src`, then `default-src`, only when it is absent; so do
/// `style-src-elem` and `style-src-attr` over `style-src`, `font-src` over `default-src`,
/// `worker-src` and `frame-src` over `child-src` and then `default-src`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptPolicy {
    /// One entry per policy in the header. Empty means "nothing here restricts any resource".
    policies: Vec<Policy>,
    /// The response's `Referrer-Policy`: what every request the document makes may say about it. Kept
    /// here because this is what already travels from the response to each of those requests.
    referrer: ReferrerPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Policy {
    /// `None` when this policy names neither `script-src` nor `default-src`; a list left with no
    /// judgeable source is `Some(empty)` and refuses every script.
    sources: Option<Vec<Source>>,
    /// The same for `style-src-elem`, falling back to `style-src` then `default-src`: whether the
    /// document's own `<style>` blocks and linked stylesheets run. `None` only when none of the three
    /// is named; a list left with no judgeable source refuses every style.
    style_sources: Option<Vec<Source>>,
    /// The same for `style-src-attr`, falling back to `style-src` then `default-src`: whether the
    /// document's `style=` attributes apply. CSP3 judges an attribute by this list, separately from
    /// the `<style>` element list, so a page that pins `style-src-attr 'none'` keeps its blocks and
    /// loses its attributes. `None` only when none of the three is named.
    style_attr_sources: Option<Vec<Source>>,
    /// The same for `img-src`, falling back to `default-src`: whether the images the document names
    /// may be fetched. `None` only when neither directive is named; a list left with no judgeable
    /// source refuses every image.
    image_sources: Option<Vec<Source>>,
    /// The same for `font-src`, falling back to `default-src`: whether the fonts the document's
    /// stylesheets name may be fetched. `None` only when neither directive is named; a list left with
    /// no judgeable source refuses every font.
    font_sources: Option<Vec<Source>>,
    /// The same for `worker-src`, falling back to `child-src` and then `default-src`: whether a
    /// worker's script may be started. `None` only when none of the three is named; a list left with
    /// no judgeable source refuses every worker.
    worker_sources: Option<Vec<Source>>,
    /// The same for `frame-src`, falling back to `child-src` and then `default-src`: whether the
    /// document an `<iframe>` names may be fetched. `None` only when none of the three is named; a
    /// list left with no judgeable source refuses every frame.
    frame_sources: Option<Vec<Source>>,
    /// The same for `form-action`, which has no `default-src` fallback: whether a form may be submitted
    /// to a URL. `None` only when the directive is absent; a list left with no URL source refuses
    /// every submit.
    form_sources: Option<Vec<Source>>,
    /// The same for `script-src-attr`, falling back to `script-src` and then `default-src` when it is
    /// absent: whether the document's inline `on…=` handlers run. CSP3 judges a handler by this list,
    /// separately from the `<script>` element list, so a page that pins `script-src-attr 'none'` keeps
    /// its scripts and loses its handlers.
    attr_sources: Option<Vec<Source>>,
    /// Whether the attribute list names a hash source: CSP3 makes one suppress `'unsafe-inline'` there
    /// too, and no handler text can match it through this build's element-only hash check.
    attr_has_hash: bool,
    /// The same for `connect-src`, falling back to `default-src`: whether a `fetch`, XHR or beacon may
    /// leave for a URL. `None` when neither directive is named; a list that names only tokens this
    /// build cannot judge refuses every target, and so does an empty one.
    connect_sources: Option<Vec<Source>>,
    /// The same for `script-src`, falling back to `default-src` — not `script-src-elem`, which CSP3
    /// never consults for `eval`: whether a string-to-code path may run. `None` only when neither
    /// directive is named; a list without `'unsafe-eval'` refuses every path.
    eval_sources: Option<Vec<Source>>,
    /// The hash sources this policy names, with their decoded digests. A hash allows exactly the inline
    /// script whose text digests to it (CSP3).
    hashes: Vec<HashSource>,
    /// A hash source is listed, even one whose value cannot be decoded: CSP3 makes a hash source
    /// suppress `'unsafe-inline'` whether or not it can match.
    has_hash: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    /// `'none'`: matches nothing at all.
    Nothing,
    /// `'self'`: the document's own origin.
    SameOrigin,
    /// `'unsafe-inline'`: an inline `<script>` (or an inline handler) counts as allowed.
    Inline,
    /// `'unsafe-eval'`: a string-to-code path (`eval`, the `Function` constructors) may run. It
    /// matches no URL; [`ScriptPolicy::allows_eval`] is what reads it.
    UnsafeEval,
    /// `*`: any `http:`/`https:` URL (a `data:` or `blob:` script still needs its own source).
    AnyHttp,
    /// `'strict-dynamic'`: a modifier, not a source. When listed, CSP3 ignores the host, scheme,
    /// `'self'` and `'unsafe-inline'` expressions, so only a nonce (or a hash) admits a script and a
    /// parser-inserted script without one is refused.
    StrictDynamic,
    /// `'nonce-…'`: the base64 value a `<script nonce>` must equal exactly.
    Nonce(String),
    /// `https:` and the like: any URL with that scheme.
    Scheme(String),
    /// `example.com`, `https://example.com:8443`, `*.example.com/lib/`.
    Host {
        scheme: Option<String>,
        host: String,
        /// The port the source names, when it names one: `None` allows any.
        port: Option<u16>,
        /// The path the source names, from its `/` on: `None` allows any. A trailing `/` makes it a
        /// prefix of the URL's path; without one the two must be equal (CSP3).
        path: Option<String>,
        wildcard: bool,
    },
}

impl ScriptPolicy {
    /// The policy a header value holds. Empty (or whitespace-only) input gives a policy that
    /// restricts nothing.
    pub fn parse(header: &str) -> Self {
        let policies = header
            .split(',')
            .map(Policy::parse)
            .filter(|policy| {
                policy.sources.is_some()
                    || policy.attr_sources.is_some()
                    || policy.style_sources.is_some()
                    || policy.style_attr_sources.is_some()
                    || policy.image_sources.is_some()
                    || policy.font_sources.is_some()
                    || policy.worker_sources.is_some()
                    || policy.frame_sources.is_some()
                    || policy.form_sources.is_some()
                    || policy.connect_sources.is_some()
            })
            .collect();
        Self {
            policies,
            referrer: ReferrerPolicy::default(),
        }
    }

    /// What a document's response headers say about the requests it makes, or `None` when they say
    /// nothing: its `Content-Security-Policy` and its `Referrer-Policy`.
    fn of_response(csp: Option<&str>, referrer: ReferrerPolicy) -> Option<Self> {
        let policy = Self {
            referrer,
            ..csp.map(Self::parse).unwrap_or_default()
        };
        (policy != Self::default()).then_some(policy)
    }

    /// What a request the document makes may name in its `Referer`.
    pub fn referrer(&self) -> ReferrerPolicy {
        self.referrer
    }

    /// The intersection of two policies: every script must satisfy both. Used where a response header
    /// and a `<meta http-equiv="Content-Security-Policy">` both declare one; either side may be empty,
    /// and an empty policy adds no restriction. The `Referrer-Policy` is the response's, `self`'s.
    pub fn intersect(&self, other: &Self) -> Self {
        Self {
            referrer: self.referrer,
            policies: self
                .policies
                .iter()
                .chain(&other.policies)
                .cloned()
                .collect(),
        }
    }

    /// Whether this policy names any directive this build judges at all: false for an empty header and
    /// for one whose directives this build does not implement (`object-src`, `report-uri`). A directive
    /// it implements with no judgeable source still restricts, so it answers true. A policy that names
    /// only `img-src`, `font-src`, `worker-src`, `frame-src` or `form-action` answers true even though
    /// it restricts no script.
    pub fn restricts(&self) -> bool {
        !self.policies.is_empty()
    }

    /// Whether an inline `<script>` runs under every policy. `nonce` is the element's `nonce`
    /// attribute, when it has one.
    pub fn allows_inline(&self, nonce: Option<&str>) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_inline(nonce))
    }

    /// Whether the document's inline `on…=` handlers run under every policy. CSP3 judges a handler by
    /// `script-src-attr` (falling back to `script-src`, then `default-src`), which is a different list
    /// from the one [`allows_inline`](Self::allows_inline) reads: a page that pins its handlers keeps its
    /// `<script>` elements.
    pub fn allows_inline_handler(&self) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_inline_handler())
    }

    /// Whether a string-to-code path — `eval`, the `Function` constructors, a timer given a string —
    /// may run under every policy. CSP3 grants it only with `'unsafe-eval'` in `script-src`, or in
    /// `default-src` where that list stands in for it; `script-src-elem` and `script-src-attr` never
    /// grant it. A policy that names neither list restricts nothing.
    pub fn allows_eval(&self) -> bool {
        self.policies.iter().all(|policy| policy.allows_eval())
    }

    /// Whether an inline `<script>` whose text is `text` runs under every policy: a nonce or a listed
    /// hash authorises it, and either one suppresses `'unsafe-inline'` (CSP3). Inline `on…=` attributes
    /// keep [`allows_inline`](Self::allows_inline): a handler is not an element's script text.
    pub fn allows_inline_script(&self, text: &str, nonce: Option<&str>) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_inline_script(text, nonce))
    }

    /// Whether the document's own `<style>` block runs under every policy: CSP3 judges a block by
    /// `style-src-elem` (falling back to `style-src`, then `default-src`). `nonce` is the `<style>`
    /// element's `nonce` attribute, when it has one. A `style=` attribute is
    /// [`allows_style_attribute`](Self::allows_style_attribute); linked stylesheets are not covered
    /// here; Blitz's net provider loads those.
    pub fn allows_inline_style(&self, nonce: Option<&str>) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_inline_style(nonce))
    }

    /// Whether the document's `style=` attributes apply under every policy. CSP3 judges an attribute
    /// by `style-src-attr` (falling back to `style-src`, then `default-src`), a different list from
    /// the one [`allows_inline_style`](Self::allows_inline_style) reads: a nonce or a hash never
    /// authorises an attribute, only `'unsafe-inline'` does.
    pub fn allows_style_attribute(&self) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_style_attribute())
    }

    /// Whether an image the document names may be fetched under every policy: `img-src`, falling back
    /// to `default-src`. A policy that names neither restricts nothing; a list left with no judgeable
    /// source refuses every image, and a listed source other than `'none'`/`'self'`/a host/scheme (an
    /// inline keyword, a nonce) matches no URL, as CSP3 has it.
    pub fn allows_image(&self, document: &str, url: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_image(document, url))
    }

    /// Whether a font the document's stylesheets name may be fetched from `url` under every policy:
    /// `font-src`, falling back to `default-src`. A policy that names neither restricts nothing; a
    /// list left with no judgeable source refuses every font, as the image rule does.
    pub fn allows_font(&self, document: &str, url: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_font(document, url))
    }

    /// Whether a worker's script at `url` may be started by the document at `document` under every
    /// policy: `worker-src`, falling back to `child-src` and then `default-src`. A policy naming none
    /// of the three restricts nothing; a list left with no judgeable source refuses every worker.
    pub fn allows_worker(&self, document: &str, url: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_worker(document, url))
    }

    /// Whether the document an `<iframe>` names at `url` may be fetched by the document at
    /// `document` under every policy: `frame-src`, falling back to `child-src` and then
    /// `default-src`. A policy naming none of the three restricts nothing; a list left with no
    /// judgeable source refuses every frame.
    pub fn allows_frame(&self, document: &str, url: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_frame(document, url))
    }

    /// Whether a linked stylesheet at `url` may be fetched by the document at `document`, under every
    /// policy: `style-src-elem`, falling back to `style-src` then `default-src`. `'self'` admits the
    /// document's own origin, a listed host or scheme its URLs, and a policy naming none of the three
    /// directives restricts nothing; a list left with no judgeable source refuses every sheet, as the
    /// image rule does.
    pub fn allows_stylesheet(&self, document: &str, url: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_stylesheet(document, url))
    }

    /// Whether a script at `url` may be fetched and run by the document at `document`, under every
    /// policy. `nonce` is the element's `nonce` attribute, when it has one: a nonce the policy names
    /// authorises the script on its own, whatever its URL (CSP3), and under `'strict-dynamic'` it is the
    /// only thing that does. Both URLs are strings: this crate reads them with the same
    /// `ureq::http::Uri` the request path does, so a policy compares what the request will.
    pub fn allows_external(&self, document: &str, url: &str, nonce: Option<&str>) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_external(document, url, nonce))
    }

    /// Whether a request from the document at `document` to `url` may leave, under every policy's
    /// `connect-src` (falling back to `default-src`). This is the one judgement `fetch`, XHR and a
    /// beacon ask before they start; a policy naming neither directive judges nothing and allows it.
    pub fn allows_connect(&self, document: &str, url: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_connect(document, url))
    }

    /// Whether a script the page's own script adds (not parser-inserted) may be fetched and run at
    /// `url` under every policy. CSP3: `'strict-dynamic'` admits exactly those, whatever their URL —
    /// it is what tells the browser to trust the scripts a trusted script creates. A parser-inserted
    /// script is still held to [`allows_external`](Self::allows_external).
    pub fn allows_added_external(&self, document: &str, url: &str, nonce: Option<&str>) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_added_external(document, url, nonce))
    }

    /// Whether a module the page's admitted module scripts import (statically or with `import()`) may
    /// be fetched from `url`, under every policy. CSP3: the module graph inherits its root's nonce,
    /// so a policy with a nonce (or `'strict-dynamic'`) admits it whatever its URL, as it admitted
    /// the root; otherwise its URL must match the script sources.
    pub fn allows_module_import(&self, document: &str, url: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_module_import(document, url))
    }

    /// Whether a form may be submitted to `action` by the document at `document`, under every policy.
    /// `form-action` has no `default-src` fallback, so a policy that names only `default-src` allows
    /// every action. Both URLs are strings, read the way the request path reads them.
    pub fn allows_form_action(&self, document: &str, action: &str) -> bool {
        self.policies
            .iter()
            .all(|policy| policy.allows_form_action(document, action))
    }
}

/// The sources one script list names, the hashes it names and whether it names any: `None` only
/// when the directive is absent. A list whose every token this build ignores (`'report-sample'`, a
/// bare path) or that is empty is `Some(empty)` — a restriction that matches nothing, as CSP3's
/// empty source list is. A hash-only list is a restriction too: it admits only the inline script it
/// hashes and refuses external ones.
fn script_list(raw: Option<&[&str]>) -> (Option<Vec<Source>>, Vec<HashSource>, bool) {
    let Some(raw) = raw else {
        return (None, Vec::new(), false);
    };
    let mut has_hash = false;
    let mut hashes = Vec::new();
    let mut recognised: Vec<Source> = Vec::new();
    for token in raw {
        // A hash source allows exactly the inline script whose text digests to it. One whose value is
        // not base64 is that source ignored; it still suppresses `'unsafe-inline'` (CSP3).
        if let Some(hash) = HashSource::parse(token) {
            has_hash = true;
            hashes.push(hash);
            continue;
        }
        if is_hash_source(token) {
            has_hash = true;
            continue;
        }
        if let Some(source) = Source::parse(token) {
            recognised.push(source);
        }
    }
    (Some(recognised), hashes, has_hash)
}

impl Policy {
    fn parse(text: &str) -> Self {
        let mut list: Option<Vec<&str>> = None;
        let mut elem: Option<Vec<&str>> = None;
        let mut attr: Option<Vec<&str>> = None;
        let mut style: Option<Vec<&str>> = None;
        let mut style_elem: Option<Vec<&str>> = None;
        let mut style_attr: Option<Vec<&str>> = None;
        let mut form: Option<Vec<&str>> = None;
        let mut images: Option<Vec<&str>> = None;
        let mut fonts: Option<Vec<&str>> = None;
        let mut workers: Option<Vec<&str>> = None;
        let mut frames: Option<Vec<&str>> = None;
        let mut children: Option<Vec<&str>> = None;
        let mut connect: Option<Vec<&str>> = None;
        let mut fallback: Option<Vec<&str>> = None;
        for directive in text.split(';') {
            let mut parts = directive.split_whitespace();
            let Some(name) = parts.next() else {
                continue;
            };
            let rest: Vec<&str> = parts.collect();
            match name.to_ascii_lowercase().as_str() {
                // CSP3: a directive that appears more than once uses the first occurrence, so a later
                // `script-src *` cannot reopen what `script-src 'none'` closed. `script-src` wins over
                // `default-src`, and an empty one is a directive with no source at all: nothing matches,
                // rather than "not mentioned". The style element and attribute variants have the same
                // shape over `style-src` and `default-src`.
                "script-src" if list.is_none() => list = Some(rest),
                // CSP3's element and attribute variants: each governs its own kind of script and falls
                // back to `script-src`, then `default-src`, when it is absent.
                "script-src-elem" if elem.is_none() => elem = Some(rest),
                "script-src-attr" if attr.is_none() => attr = Some(rest),
                "style-src" if style.is_none() => style = Some(rest),
                "style-src-elem" if style_elem.is_none() => style_elem = Some(rest),
                "style-src-attr" if style_attr.is_none() => style_attr = Some(rest),
                "img-src" if images.is_none() => images = Some(rest),
                "font-src" if fonts.is_none() => fonts = Some(rest),
                // CSP3: a worker's script is held by `worker-src`, falling back to `child-src`, then
                // `default-src`; the first occurrence of each wins as it does for the rest.
                "worker-src" if workers.is_none() => workers = Some(rest),
                // CSP3: an `<iframe>`'s document is held by `frame-src`, falling back to `child-src`,
                // then `default-src`, the same chain a worker's script takes.
                "frame-src" if frames.is_none() => frames = Some(rest),
                "child-src" if children.is_none() => children = Some(rest),
                // `form-action` has no `default-src` fallback: a policy that names only `default-src`
                // says nothing about a submit, as CSP3 has it.
                "form-action" if form.is_none() => form = Some(rest),
                "connect-src" if connect.is_none() => connect = Some(rest),
                "default-src" if fallback.is_none() => fallback = Some(rest),
                _ => {}
            }
        }
        // The element list governs `<script>` elements and external scripts; the attribute list governs
        // inline `on…=` handlers. Each names its own directive, falling back to `script-src` and then
        // `default-src`; neither falls back to the other.
        let elem_raw = elem.or(list.clone()).or(fallback.clone());
        let script_raw = list.or(fallback.clone());
        let attr_raw = attr.clone().or(script_raw.clone());
        // The style element list governs `<style>` blocks and linked stylesheets; the style attribute
        // list governs `style=` attributes. Each names its own directive, falling back to `style-src`
        // and then `default-src`; neither falls back to the other.
        let style_elem_raw = style_elem.or(style.clone()).or(fallback.clone());
        let style_attr_raw = style_attr.or(style).or(fallback.clone());
        let image_raw = images.or(fallback.clone());
        let font_raw = fonts.or(fallback.clone());
        // `worker-src` wins over `child-src`, which wins over `default-src`; a frame takes the same
        // chain, so `child-src` stands in for both where neither names its own directive.
        let worker_raw = workers.or(children.clone()).or(fallback.clone());
        let frame_raw = frames.or(children).or(fallback.clone());
        let connect_raw = connect.or(fallback);
        if elem_raw.is_none()
            && attr_raw.is_none()
            && style_elem_raw.is_none()
            && style_attr_raw.is_none()
            && image_raw.is_none()
            && font_raw.is_none()
            && worker_raw.is_none()
            && frame_raw.is_none()
            && form.is_none()
            && connect_raw.is_none()
        {
            return Self {
                sources: None,
                attr_sources: None,
                attr_has_hash: false,
                style_sources: None,
                style_attr_sources: None,
                image_sources: None,
                font_sources: None,
                worker_sources: None,
                frame_sources: None,
                form_sources: None,
                connect_sources: None,
                eval_sources: None,
                hashes: Vec::new(),
                has_hash: false,
            };
        }
        let (sources, hashes, has_hash) = script_list(elem_raw.as_deref());
        let (attr_sources, _, attr_has_hash) = script_list(attr_raw.as_deref());
        let (eval_sources, _, _) = script_list(script_raw.as_deref());
        Self {
            sources,
            attr_sources,
            attr_has_hash,
            style_sources: style_elem_raw.as_deref().map(url_sources),
            style_attr_sources: style_attr_raw.as_deref().map(url_sources),
            image_sources: image_raw.as_deref().map(url_sources),
            font_sources: font_raw.as_deref().map(url_sources),
            worker_sources: worker_raw.as_deref().map(url_sources),
            frame_sources: frame_raw.as_deref().map(url_sources),
            form_sources: form.as_deref().map(form_sources_of),
            connect_sources: connect_raw.as_deref().map(connect_sources),
            eval_sources,
            hashes,
            has_hash,
        }
    }

    fn allows_inline(&self, nonce: Option<&str>) -> bool {
        let Some(sources) = &self.sources else {
            return true;
        };
        if nonce_matches(sources, nonce) {
            return true;
        }
        // CSP3: a nonce or hash source, and `'strict-dynamic'`, make the browser ignore `'unsafe-inline'`
        // — the strict policy `'nonce-R' 'unsafe-inline' 'strict-dynamic' https:` runs only its nonced
        // scripts, not every inline one a response happened to carry.
        let ignored = self.has_hash
            || self.strict_dynamic()
            || sources
                .iter()
                .any(|source| matches!(source, Source::Nonce(_)));
        !ignored && sources.contains(&Source::Inline)
    }

    /// Whether a string-to-code path may run under this policy: `'unsafe-eval'` in the `script-src`
    /// list (or in `default-src` where it stands in for it), and nothing else.
    fn allows_eval(&self) -> bool {
        self.eval_sources
            .as_ref()
            .is_none_or(|sources| sources.contains(&Source::UnsafeEval))
    }

    /// Whether the document's inline `on…=` handlers run: CSP3 judges a handler by the
    /// `script-src-attr` list alone, where a nonce, a hash or `'strict-dynamic'` makes `'unsafe-inline'`
    /// inert as it does for an element, and a list left with no judgeable source refuses every handler.
    fn allows_inline_handler(&self) -> bool {
        let Some(sources) = &self.attr_sources else {
            return true;
        };
        let ignored = self.attr_has_hash
            || sources
                .iter()
                .any(|source| matches!(source, Source::Nonce(_) | Source::StrictDynamic));
        !ignored && sources.contains(&Source::Inline)
    }

    /// [`allows_inline`](Self::allows_inline) for a `<script>` element's text: a nonce or a hash that
    /// the text digests to authorises it, and either suppresses `'unsafe-inline'`. A policy that names
    /// no script source at all still allows it, as before.
    fn allows_inline_script(&self, text: &str, nonce: Option<&str>) -> bool {
        let Some(sources) = &self.sources else {
            return true;
        };
        if nonce_matches(sources, nonce) {
            return true;
        }
        if self.hashes.iter().any(|hash| hash.matches(text)) {
            return true;
        }
        // Same suppression as `allows_inline`: a listed hash, a nonce or `'strict-dynamic'` makes the
        // browser ignore `'unsafe-inline'`, so a policy that lists both runs only the hashed scripts.
        let ignored = self.has_hash
            || self.strict_dynamic()
            || sources
                .iter()
                .any(|source| matches!(source, Source::Nonce(_)));
        !ignored && sources.contains(&Source::Inline)
    }

    /// Whether a `<style>` block runs under this policy: a nonce on the style element (or, in a
    /// browser, its text's hash), or `'unsafe-inline'` when no nonce or hash is listed.
    /// `style_sources` is the element list, `None` only when none of `style-src-elem`, `style-src`
    /// and `default-src` is named; a list left with no source refuses every inline style, as CSP3's
    /// empty source list does.
    fn allows_inline_style(&self, nonce: Option<&str>) -> bool {
        let Some(sources) = &self.style_sources else {
            return true;
        };
        if nonce_matches(sources, nonce) {
            return true;
        }
        // CSP3: a nonce or hash source makes `'unsafe-inline'` inert here too (the hash was dropped
        // from the list by `style_sources`, which is what makes a hashed style refuse rather than let
        // every inline style through).
        let ignored = sources
            .iter()
            .any(|source| matches!(source, Source::Nonce(_)));
        !ignored && sources.contains(&Source::Inline)
    }

    /// Whether a `style=` attribute applies under this policy: judged by `style_attr_sources`.
    /// A nonce or hash never authorises an attribute — a hash has already removed `'unsafe-inline'`
    /// from the list in `url_sources`, and a listed nonce makes it inert here as it does for a block
    /// — so only `'unsafe-inline'` allows it. `None` only when none of `style-src-attr`, `style-src`
    /// and `default-src` is named; a list left with no judgeable source refuses every attribute.
    fn allows_style_attribute(&self) -> bool {
        let Some(sources) = &self.style_attr_sources else {
            return true;
        };
        let ignored = sources
            .iter()
            .any(|source| matches!(source, Source::Nonce(_)));
        !ignored && sources.contains(&Source::Inline)
    }

    /// Whether an image at `url` may be fetched by the document at `document`: `img-src`, with the
    /// `default-src` fallback already applied at parse time. `None` only when neither directive is
    /// named; a list left with no judgeable source refuses every image.
    fn allows_image(&self, document: &str, url: &str) -> bool {
        let Some(sources) = &self.image_sources else {
            return true;
        };
        let document = Parts::of(document);
        let url = Parts::of(url);
        sources.iter().any(|source| source.matches(&document, &url))
    }

    /// Whether a font at `url` may be fetched by the document at `document`: `font-src`, with the
    /// `default-src` fallback already applied at parse time. `None` only when neither directive is
    /// named; a list left with no judgeable source refuses every font.
    fn allows_font(&self, document: &str, url: &str) -> bool {
        let Some(sources) = &self.font_sources else {
            return true;
        };
        let document = Parts::of(document);
        let url = Parts::of(url);
        sources.iter().any(|source| source.matches(&document, &url))
    }

    /// Whether a worker's script at `url` may be started by the document at `document`: `worker-src`,
    /// with the `child-src`/`default-src` fallback already applied at parse time. `None` only when
    /// none of the three is named; a list left with no judgeable source refuses every worker.
    fn allows_worker(&self, document: &str, url: &str) -> bool {
        let Some(sources) = &self.worker_sources else {
            return true;
        };
        let document = Parts::of(document);
        let url = Parts::of(url);
        sources.iter().any(|source| source.matches(&document, &url))
    }

    /// Whether the document an `<iframe>` names at `url` may be fetched by the document at
    /// `document`: `frame-src`, with the `child-src`/`default-src` fallback already applied at parse
    /// time. `None` only when none of the three is named; a list left with no judgeable source
    /// refuses every frame.
    fn allows_frame(&self, document: &str, url: &str) -> bool {
        let Some(sources) = &self.frame_sources else {
            return true;
        };
        let document = Parts::of(document);
        let url = Parts::of(url);
        sources.iter().any(|source| source.matches(&document, &url))
    }

    /// Whether a linked stylesheet at `url` may be fetched by the document at `document`:
    /// `style-src-elem`, with the `style-src`/`default-src` fallback already applied at parse time.
    /// This is the URL half of the list `allows_inline_style` reads; `None` only when none of the
    /// three directives is named, and a list left with no judgeable source refuses every sheet.
    fn allows_stylesheet(&self, document: &str, url: &str) -> bool {
        let Some(sources) = &self.style_sources else {
            return true;
        };
        let document = Parts::of(document);
        let url = Parts::of(url);
        sources.iter().any(|source| source.matches(&document, &url))
    }

    fn allows_external(&self, document: &str, url: &str, nonce: Option<&str>) -> bool {
        let Some(sources) = &self.sources else {
            return true;
        };
        // A nonce authorises the script on its own (CSP3), whatever its URL.
        if nonce_matches(sources, nonce) {
            return true;
        }
        // With `'strict-dynamic'`, host, scheme, `'self'` and `'unsafe-inline'` are ignored: a script
        // without the nonce is refused, which is what a parser-inserted one without the nonce is.
        if self.strict_dynamic() {
            return false;
        }
        let document = Parts::of(document);
        let url = Parts::of(url);
        sources.iter().any(|source| source.matches(&document, &url))
    }

    /// [`allows_external`](Self::allows_external) for a script the page's own script added: under
    /// `'strict-dynamic'` such a script is admitted (CSP3), where a parser-inserted one without the
    /// nonce is refused. Without strict-dynamic this is exactly the parser rule.
    fn allows_added_external(&self, document: &str, url: &str, nonce: Option<&str>) -> bool {
        if self.strict_dynamic() {
            return true;
        }
        self.allows_external(document, url, nonce)
    }

    /// [`ScriptPolicy::allows_module_import`] under this policy.
    fn allows_module_import(&self, document: &str, url: &str) -> bool {
        let inherits = self.sources.as_ref().is_some_and(|sources| {
            sources
                .iter()
                .any(|s| matches!(s, Source::Nonce(_) | Source::StrictDynamic))
        });
        inherits || self.allows_external(document, url, None)
    }

    fn strict_dynamic(&self) -> bool {
        self.sources
            .as_ref()
            .is_some_and(|sources| sources.contains(&Source::StrictDynamic))
    }

    /// Whether a form may be submitted to `action` under this policy. No `form-action` directive means
    /// nothing is restricted; otherwise the action has to match a listed source — `'none'` matches
    /// nothing, `'self'` the document's own origin, a scheme its scheme, a host its host and path, and
    /// `*` any `http(s)` URL.
    fn allows_form_action(&self, document: &str, action: &str) -> bool {
        let Some(sources) = &self.form_sources else {
            return true;
        };
        let document = Parts::of(document);
        let action = Parts::of(action);
        sources
            .iter()
            .any(|source| source.matches(&document, &action))
    }

    /// Whether a request to `url` may leave under this policy's `connect-src` or `default-src`
    /// fallback: no directive is no restriction, and an empty list refuses every target. `'self'` and
    /// a host source compare the way they do for a script's URL.
    fn allows_connect(&self, document: &str, url: &str) -> bool {
        let Some(sources) = &self.connect_sources else {
            return true;
        };
        let document = Parts::of(document);
        let url = Parts::of(url);
        sources.iter().any(|source| source.matches(&document, &url))
    }
}

/// Whether `nonce` equals a `'nonce-…'` source in `sources`. The comparison is exact: a nonce is base64
/// and almost always mixed-case.
fn nonce_matches(sources: &[Source], nonce: Option<&str>) -> bool {
    nonce.is_some_and(|nonce| {
        sources
            .iter()
            .any(|source| matches!(source, Source::Nonce(listed) if listed == nonce))
    })
}

/// The sources a `style-src`/`style-src-elem`/`style-src-attr` or `img-src` list names. A token this
/// build ignores leaves the list shorter; a list left empty — an empty directive, or one naming only
/// `'report-sample'`/a path — is
/// a restriction with no matching source, as CSP3's empty source list is. A nonce or hash source
/// makes `'unsafe-inline'` inert (CSP3), as it does for scripts, so a list that names one of them
/// does not carry `Inline`; this build cannot match a style's text to its hash, so a hashed inline
/// style is refused rather than every inline style being allowed. `'strict-dynamic'` is a script
/// modifier and is ignored here.
fn url_sources(raw: &[&str]) -> Vec<Source> {
    let has_hash = raw.iter().any(|token| is_hash_source(token));
    let mut sources: Vec<Source> = raw
        .iter()
        .filter_map(|token| Source::parse(token))
        .filter(|source| !matches!(source, Source::StrictDynamic))
        .collect();
    if has_hash {
        sources.retain(|source| !matches!(source, Source::Inline));
    }
    sources
}

/// The sources a `form-action` list names. Only a source that can match a URL counts: a nonce, a
/// hash and `'unsafe-inline'` are about inline scripts, and `'strict-dynamic'` is a script modifier.
/// A list left with no URL source — an empty directive, or one naming only those — restricts every
/// submit, as CSP3's empty source list does. There is no `default-src` fallback: `form-action` has
/// none.
fn form_sources_of(raw: &[&str]) -> Vec<Source> {
    raw.iter()
        .filter_map(|token| Source::parse(token))
        .filter(|source| {
            !matches!(
                source,
                Source::Inline | Source::Nonce(_) | Source::StrictDynamic
            )
        })
        .collect()
}

/// The sources a `connect-src` list names, or its `default-src` fallback. A list that names only
/// tokens this build cannot judge — a modifier, a nonce, an unknown host — still forbids every
/// fetch: no source in it can match a URL, and a policy that allows anything says `*`. Only an
/// absent directive is no restriction, which the caller passes as `None`.
fn connect_sources(raw: &[&str]) -> Vec<Source> {
    raw.iter()
        .filter_map(|token| Source::parse(token))
        .filter(|source| {
            matches!(
                source,
                Source::Nothing
                    | Source::SameOrigin
                    | Source::AnyHttp
                    | Source::Scheme(_)
                    | Source::Host { .. }
            )
        })
        .collect()
}

/// Whether `token` is a `'sha256-…'`, `'sha384-…'` or `'sha512-…'` hash source. The algorithm keyword is
/// case-insensitive; the base64 value after it is not. A token that looks like one but whose value does
/// not decode still suppresses `'unsafe-inline'`; it just never matches.
fn is_hash_source(token: &str) -> bool {
    let token = token.trim();
    let Some(body) = token
        .strip_prefix('\'')
        .and_then(|token| token.strip_suffix('\''))
    else {
        return false;
    };
    let lower = body.to_ascii_lowercase();
    ["sha256-", "sha384-", "sha512-"]
        .iter()
        .any(|algorithm| lower.starts_with(algorithm) && lower.len() > algorithm.len())
}

/// One `'sha256-…'` (or SHA-384/512) source with its decoded digest. The digest is the SHA-2 the TLS
/// stack already carries; no second hash is brought in.
#[derive(Clone, Debug, PartialEq, Eq)]
struct HashSource {
    algorithm: HashAlgorithm,
    digest: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HashAlgorithm {
    Sha256,
    Sha384,
    Sha512,
}

impl HashSource {
    /// `'sha256-…'` into its algorithm and digest, or `None` when the value is not base64. A source
    /// that cannot be decoded is ignored (CSP3); the rest of the list still stands.
    fn parse(token: &str) -> Option<Self> {
        let body = token.trim().strip_prefix('\'')?.strip_suffix('\'')?;
        let (algorithm, value) = body.split_once('-')?;
        let algorithm = match algorithm.to_ascii_lowercase().as_str() {
            "sha256" => HashAlgorithm::Sha256,
            "sha384" => HashAlgorithm::Sha384,
            "sha512" => HashAlgorithm::Sha512,
            _ => return None,
        };
        Some(Self {
            algorithm,
            digest: decode_hash(value)?,
        })
    }

    fn matches(&self, text: &str) -> bool {
        use aws_lc_rs::digest::{SHA256, SHA384, SHA512, digest};
        let bytes = text.as_bytes();
        let digest = match self.algorithm {
            HashAlgorithm::Sha256 => digest(&SHA256, bytes),
            HashAlgorithm::Sha384 => digest(&SHA384, bytes),
            HashAlgorithm::Sha512 => digest(&SHA512, bytes),
        };
        digest.as_ref() == self.digest.as_slice()
    }
}

/// The digest bytes a hash source spells, in any of the base64 spellings a generator emits: standard
/// or URL-safe, padded or not.
fn decode_hash(given: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD]
        .into_iter()
        .find_map(|engine| engine.decode(given).ok())
}

impl Source {
    fn parse(token: &str) -> Option<Self> {
        let token = token.trim();
        match token.to_ascii_lowercase().as_str() {
            "'none'" => return Some(Self::Nothing),
            "'self'" => return Some(Self::SameOrigin),
            "'unsafe-inline'" => return Some(Self::Inline),
            "'unsafe-eval'" => return Some(Self::UnsafeEval),
            "'strict-dynamic'" => return Some(Self::StrictDynamic),
            "*" => return Some(Self::AnyHttp),
            _ => {}
        }
        // `'nonce-…'`: the prefix is case-insensitive, the value is not — a nonce is base64 and almost
        // always mixed-case, and lowercasing the policy's copy refused every nonced script on a page
        // that names its nonce (6079b2b review 1).
        if let Some(prefix) = token.get(..7)
            && prefix.eq_ignore_ascii_case("'nonce-")
            && let Some(nonce) = token.get(7..).and_then(|rest| rest.strip_suffix('\''))
        {
            return Some(Self::Nonce(nonce.to_owned()));
        }
        // A scheme source: `https:`, `data:`, `blob:`, `ws:`, `chrome-extension:`. CSP3's scheme
        // grammar is ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ), so a scheme may carry `-`, `+`, `.`
        // and digits after its first letter; one without a leading letter is not a scheme source, and
        // a token like `chrome-extension:` must not fall through to the host grammar.
        if let Some(scheme) = token.to_ascii_lowercase().strip_suffix(':') {
            let mut chars = scheme.chars();
            let well_formed = matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
            return well_formed.then(|| Self::Scheme(scheme.to_owned()));
        }
        let (scheme, authority) = match token.split_once("://") {
            Some((scheme, rest)) => (Some(scheme.to_ascii_lowercase()), rest),
            None => (None, token),
        };
        let (target, path) = match authority.split_once('/') {
            Some((target, path)) => (target, Some(format!("/{path}"))),
            None => (authority, None),
        };
        let (host, port) = match target.split_once(':') {
            // A `*` or an empty port-part names no port: any port matches.
            Some((host, "*" | "")) => (host, None),
            Some((host, port)) => (host, Some(port.parse::<u16>().ok()?)),
            None => (target, None),
        };
        let wildcard = authority.starts_with("*.");
        // A host-part of exactly `*` is CSP3's host wildcard: any host under the source's scheme
        // (`https://*` names every https host). `*` alone is `AnyHttp`, matched before this. Test it
        // before stripping `*.`, so `*.*` does not strip down to `*` and admit every host: CSP3's
        // host-part is `"*" / [ "*." ] 1*host-char *( "." 1*host-char )`, so a bare `*` is the only
        // wildcard host and `*.*` is invalid.
        if host == "*" {
            return Some(Self::Host {
                scheme,
                host: "*".to_owned(),
                port,
                path,
                wildcard: false,
            });
        }
        // One `*.` prefix at most: a token like `*.*.example.com` keeps its second `*` and then fails
        // the host grammar below, instead of widening to a wildcard for `example.com`.
        let host = host.strip_prefix("*.").unwrap_or(host).to_ascii_lowercase();
        // CSP3's host grammar: one or more labels of letters, digits and `-`, joined by dots. A
        // single-label host (`intranet`) and an IPv4 address are hosts too — the old rule that a
        // host needed a dot or was `localhost` dropped `http://intranet:8080` as an unknown token,
        // and a connect-src list that named only it refused every fetch. A quoted keyword this
        // build does not know (`'report-sample'`) and a path source (`/js/`) fail the grammar and are
        // ignored, leaving the list shorter; a list left with no source restricts, as CSP3's empty
        // source list does. A host that fails the grammar but passed the old rule is not ignored: it
        // becomes a `Nothing` below, so its list stays a restriction.
        let host_ok = !host.is_empty()
            && host.split('.').all(|label| {
                !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        if !host_ok {
            // A host the old rule accepted (any host with a dot, or `localhost`) was a source then, so
            // its list was a restriction. `None` here would make a list of such tokens unjudgeable,
            // and for script, style, img and form that is fail-open: `script-src
            // https://my_cdn.example.com` would run every script. It is a `Nothing` instead — a
            // source that matches no URL — so the list blocks, as Chrome's does when it ignores an
            // invalid source and is left with an empty list.
            let old_rule =
                !host.is_empty() && (wildcard || host.contains('.') || host == "localhost");
            return old_rule.then_some(Self::Nothing);
        }
        Some(Self::Host {
            scheme,
            host: host.to_owned(),
            port,
            path,
            wildcard,
        })
    }

    fn matches(&self, document: &Parts, url: &Parts) -> bool {
        match self {
            // A nonce and `'unsafe-inline'` are about inline scripts, not URLs, and `'strict-dynamic'`
            // is a modifier the caller reads: none of them matches a URL by itself. `'unsafe-eval'` is
            // about string-to-code, which no URL is judged by.
            Self::Nothing
            | Self::Inline
            | Self::UnsafeEval
            | Self::StrictDynamic
            | Self::Nonce(_) => false,
            Self::AnyHttp => matches!(url.scheme.as_deref(), Some("http" | "https")),
            // CSP3's scheme-part matching allows the secure upgrade: `http:` also matches `https:`,
            // the other way round never matches.
            Self::Scheme(scheme) => {
                url.scheme.as_deref() == Some(scheme.as_str())
                    || (scheme.as_str() == "http" && url.scheme.as_deref() == Some("https"))
            }
            Self::SameOrigin => same_origin(document, url),
            Self::Host {
                scheme,
                host,
                port,
                path: source_path,
                wildcard,
            } => {
                let Some(url_host) = url.host.as_deref() else {
                    return false;
                };
                let host_ok = if host.as_str() == "*" {
                    // A bare `*` host-part (`https://*`) names every host under the source's scheme.
                    true
                } else if *wildcard {
                    // CSP3 6.7.2.10: `*.` keeps the dot, so `*.example.com` is the suffix
                    // `.example.com`; the bare host is not a wildcard match.
                    url_host.ends_with(&format!(".{host}"))
                } else {
                    url_host == host
                };
                // A source with a scheme follows CSP3's scheme-part matching — `http:` matches the
                // https upgrade, `https:` does not match http — where a source without one matches
                // the document's own scheme or that upgrade.
                let scheme_ok = match scheme {
                    Some(scheme) => {
                        url.scheme.as_deref() == Some(scheme.as_str())
                            || (scheme.as_str() == "http" && url.scheme.as_deref() == Some("https"))
                    }
                    None => url.scheme == document.scheme || url.scheme.as_deref() == Some("https"),
                };
                // A source that names no port allows any; one that names the scheme's default
                // (`:443` for https) matches a URL that writes it and one that leaves it out.
                let port_ok = port.is_none_or(|port| url.effective_port() == Some(port));
                // CSP3: a source path ending in `/` is a prefix of the URL's path, anything else
                // must equal it. A source that names no path allows any.
                let path_ok = source_path.as_deref().is_none_or(|source_path| {
                    url.path.as_deref().is_some_and(|url_path| {
                        if source_path.ends_with('/') {
                            url_path.starts_with(source_path)
                        } else {
                            url_path == source_path
                        }
                    })
                });
                host_ok && scheme_ok && port_ok && path_ok
            }
        }
    }
}

/// The parts of a URL a policy compares: its scheme, host, port and path. Read with `ureq::http::Uri`,
/// which is how this crate reads a URL everywhere else.
#[derive(Default)]
struct Parts {
    scheme: Option<String>,
    host: Option<String>,
    port: Option<u16>,
    path: Option<String>,
}

impl Parts {
    fn of(url: &str) -> Self {
        if let Ok(uri) = ureq::http::Uri::try_from(url) {
            return Self {
                scheme: uri.scheme_str().map(str::to_owned),
                host: uri
                    .host()
                    .map(|host| host.trim_matches(['[', ']']).to_ascii_lowercase())
                    .filter(|host| !host.is_empty()),
                port: uri.port_u16(),
                path: Some(uri.path().to_owned()),
            };
        }
        // A `data:` or `blob:` URL is not an `http::Uri`; the URL parser names its scheme (and its host,
        // when it has one), so a policy's `data:` source can match it.
        let Ok(parsed) = blitz_traits::net::Url::parse(url) else {
            return Self::default();
        };
        Self {
            scheme: Some(parsed.scheme().to_owned()),
            host: parsed.host_str().map(str::to_ascii_lowercase),
            port: parsed.port(),
            path: Some(parsed.path().to_owned()),
        }
    }

    fn effective_port(&self) -> Option<u16> {
        self.port.or(match self.scheme.as_deref() {
            Some("https") => Some(443),
            Some("http") => Some(80),
            _ => None,
        })
    }
}

/// Whether two URLs share an origin: scheme, host and effective port. A `file:` page's origin is
/// opaque on the web, so `'self'` never matches one — as a browser has it.
fn same_origin(a: &Parts, b: &Parts) -> bool {
    let Some(a_scheme) = a.scheme.as_deref() else {
        return false;
    };
    if a_scheme == "file" {
        return false;
    }
    // CSP3: `'self'` on an http origin matches the same host over https when each side runs on its
    // scheme's default port — the upgrade HSTS or a redirect makes. The reverse never matches.
    let upgrade = a_scheme == "http" && b.scheme.as_deref() == Some("https");
    if a_scheme != b.scheme.as_deref().unwrap_or_default() && !upgrade {
        return false;
    }
    let ports_match = a.effective_port() == b.effective_port()
        || (upgrade && a.effective_port() == Some(80) && b.effective_port() == Some(443));
    a.host == b.host && ports_match
}

/// Whether `domain` is a public suffix: a name shared by unrelated sites, which no single site
/// may set a cookie for (`co.uk`, `github.io`). `psl` embeds Mozilla's list at compile time, so
/// the check needs no runtime file or network (S3, F012).
fn is_public_suffix(domain: &str) -> bool {
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    !domain.is_empty() && psl::suffix_str(&domain) == Some(domain.as_str())
}

/// The strings cookie_store files a cookie under — name, domain, path — read from a `Set-Cookie`
/// value and the request URL, and whether the value named a `Domain` attribute at all (`false` for a
/// host-only cookie, which is filed under the request's own host).
///
/// R1: the attributes are read with the parser the jar's setter uses (`cookie`, which
/// `cookie_store` calls) and normalised the way it normalises them, because a hand-written scan is a
/// second parser that can disagree. It did: `Domain =co.uk` (the attribute name with a space before
/// the `=`) is stored as a suffix cookie, and the old scan read no `Domain` at all, so the drop
/// removed nothing and the cookie went to another site.
///
/// `named_domain` matters to the public-suffix rule, which may only touch a cookie whose `Domain`
/// attribute claims a shared suffix: a host-only cookie filed under a name that is itself a suffix is
/// the site's own and must stay.
fn cap_key(set_cookie: &str, url: &str) -> Option<(String, String, String, bool)> {
    let parsed = cookie::Cookie::parse(set_cookie).ok()?;
    // cookie_store stores `idna::domain_to_ascii(cookie.domain().trim())`: lowercased ASCII, no
    // leading dot. Without a `Domain` attribute it files the cookie under the request's host.
    let named = parsed.domain();
    let domain = match named {
        Some(domain) => domain.trim_start_matches('.').to_ascii_lowercase(),
        None => ureq::http::Uri::try_from(url)
            .ok()?
            .host()?
            .to_ascii_lowercase(),
    };
    if domain.is_empty() {
        return None;
    }
    // cookie_store uses the attribute's path when it starts with `/`, else RFC 6265 5.1.4's
    // default path from the request URL. Match both exactly so `jar.remove` finds the entry.
    let path = parsed
        .path()
        .filter(|path| path.starts_with('/'))
        .map(str::to_owned)
        .unwrap_or_else(|| default_path(url));
    Some((parsed.name().to_owned(), domain, path, named.is_some()))
}

/// Whether this `Set-Cookie` claims a public suffix in its `Domain` attribute — a cookie no single
/// site may set. A host-only cookie is not one, even when the request's own host is a suffix.
fn claims_public_suffix(set_cookie: &str, url: &str) -> bool {
    cap_key(set_cookie, url).is_some_and(|(_, domain, _, named)| named && is_public_suffix(&domain))
}

/// RFC 6265 5.1.4's default path when `Set-Cookie` has no `Path` attribute.
fn default_path(url: &str) -> String {
    let path = ureq::http::Uri::try_from(url)
        .map(|uri| uri.path().to_owned())
        .unwrap_or_default();
    match path.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(last) => path[..last].to_owned(),
    }
}

/// How many directory prefixes [`path_candidates`] probes for one request. A page names the path, and
/// `"/".repeat(60_000)` used to get one owned string per directory — about 1.8 GiB in one call, plus
/// tens of thousands of jar lookups under the shared lock (ffb41b2 review B1).
const MAX_PATH_PROBES: usize = 32;

/// Every path a cookie sent to `url` can have been filed under without a `Path` attribute: the
/// request's own path, then the directories above it from the root down (`/`, `/a`, `/a/b`). RFC 6265
/// 5.1.4 gives a cookie the *setting* URL's default path, so a request to `/a/b/c` can carry one
/// filed at `/a`, which the request's own default path (`/a/b`) does not name (Samesite c).
fn path_candidates(url: &str) -> Vec<String> {
    let path = ureq::http::Uri::try_from(url)
        .map(|uri| uri.path().to_owned())
        .unwrap_or_default();
    let mut paths = vec![path.clone(), "/".to_owned()];
    // shortcut: a cookie filed more than MAX_PATH_PROBES directories deep with no `Path` attribute is
    // not probed. That is the same kind of miss as the (c) gap, not a hole: a site nesting that deep
    // names its `Path`, and a prefix is a slice of the one path string, never a copy per level.
    for (at, _) in path.match_indices('/').skip(1).take(MAX_PATH_PROBES) {
        paths.push(path[..at].to_owned());
    }
    paths
}

/// `host` and each parent domain above it (`x.example.com`, `example.com`, `com`); an IP address is its
/// own only domain. Every jar entry a `Set-Cookie` from `host` can replace by its `Domain` attribute is
/// filed under one of these — the domain key the jar uses is always `host` or a suffix of it.
fn parent_domains(host: &str) -> Vec<String> {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return vec![host.to_owned()];
    }
    let mut domains = Vec::new();
    let mut rest = host;
    loop {
        domains.push(rest.to_owned());
        match rest.split_once('.') {
            Some((_, parent)) if !parent.is_empty() => rest = parent,
            _ => break,
        }
    }
    domains
}

/// The cookies already in the jar that a `Set-Cookie` from a server on `url` can replace. A browser keeps
/// a host-only cookie and a `Domain=` cookie of the same name apart, but `cookie_store` 0.22.1 files
/// both under one `(domain, path, name)` key: a hop on `x.example.com` that sets `Domain=example.com`
/// overwrites the apex's host-only cookie of that name, a refused `__Host-` value clobbers the valid one
/// before it is dropped, and a non-https response overwrites a `Secure` cookie the jar never defends.
/// ureq stores every `Set-Cookie` inside `call()`, so the value being replaced is available only before
/// the request: this captures each cookie filed under `host` or a parent of it, as the `Set-Cookie`
/// string that files it again, keyed the way [`cap_key`] keys the header that would replace it.
/// `order` is the accepting agent's own key list ([`SHARED_COOKIE_ORDER`] or [`ACCEPTED_COOKIE_ORDER`]):
/// a jar that outlives a request records every accepted cookie there as `(site, name, domain, path)`,
/// so the walk visits only the keys filed under this host's domains instead of every site's cookie
/// (b98910f review). A fresh agent's jar dies with the response and has no order; it holds only what
/// that hop carried, so the whole-jar walk is the whole story there.
fn hop_cookie_snapshot(
    agent: &ureq::Agent,
    url: &str,
    order: Option<&Mutex<VecDeque<CookieKey>>>,
) -> Vec<((String, String, String), String)> {
    let Some(host) = host_of(url) else {
        return Vec::new();
    };
    let domains = parent_domains(&host);
    // The order is taken before the jar, as `cap_cookies` does: a snapshot and a cap running on two
    // threads must not wait for each other's locks in opposite orders.
    let Some(order) = order else {
        let jar = agent.cookie_jar_lock();
        return whole_jar_snapshot(&jar, url, &domains);
    };
    let order = order.lock().unwrap_or_else(|e| e.into_inner());
    let jar = agent.cookie_jar_lock();
    // A cookie with no `Path` attribute is filed under its setting URL's default path, which its string
    // no longer names; the walk only sees one filed under a default this request can carry
    // (KNOWN_ISSUES). The order knows the stored path, so the same rule is applied here.
    let paths = path_candidates(url);
    let mut snapshot = Vec::new();
    // One entry per jar key: after another site re-files a cookie, the order can still hold the
    // previous site's key beside the new one.
    let mut seen: HashSet<(&str, &str, &str)> = HashSet::new();
    // The order's key is the jar's own: (site, name, domain, path). Only a key this host or a parent
    // of it owns can be replaced by its response; every other site's is not this hop's business.
    for key in order.iter() {
        if !domains.contains(&key.2) {
            continue;
        }
        if !seen.insert((key.1.as_str(), key.2.as_str(), key.3.as_str())) {
            continue;
        }
        #[cfg(test)]
        JAR_ENTRIES_VISITED.with(|visited| visited.set(visited.get() + 1));
        let Some(hit) = jar.get(&key.2, &key.3, &key.1) else {
            continue;
        };
        let raw = hit.to_string();
        let Ok(parsed) = cookie::Cookie::parse(raw.as_str()) else {
            continue;
        };
        let named_path = parsed.path().is_some_and(|path| path.starts_with('/'));
        if !named_path && !paths.contains(&key.3) {
            continue;
        }
        snapshot.push(((key.1.clone(), key.2.clone(), key.3.clone()), raw));
    }
    snapshot
}

/// Every stored cookie, probed against the domains and paths this request can carry: the snapshot for
/// an agent with no acceptance order, whose jar holds only what that response's hop carried. `iter`
/// yields the stored cookie but not its key, so each key is read back with a bounded `get` probe
/// (033ffbc review 2): a cookie whose `Domain=` names another site is passed over, the cookie's own
/// `Path` names the key's path, and one that names none is probed only under this request's default
/// paths.
fn whole_jar_snapshot(
    jar: &ureq::CookieJar<'_>,
    url: &str,
    domains: &[String],
) -> Vec<((String, String, String), String)> {
    // (Set-Cookie string, name, its own Path attribute if any, its own Domain attribute if any): the
    // cookie as the jar re-reads it.
    let mut stored: Vec<(String, String, Option<String>, Option<String>)> = Vec::new();
    for cookie in jar.iter() {
        #[cfg(test)]
        JAR_ENTRIES_VISITED.with(|visited| visited.set(visited.get() + 1));
        let raw = cookie.to_string();
        let Ok(parsed) = cookie::Cookie::parse(raw.as_str()) else {
            continue;
        };
        let name = parsed.name().to_owned();
        let path = parsed
            .path()
            .filter(|path| path.starts_with('/'))
            .map(str::to_owned);
        let domain = parsed
            .domain()
            .map(|domain| domain.trim_start_matches('.').to_ascii_lowercase());
        stored.push((raw, name, path, domain));
    }
    // A cookie with no `Path` attribute is filed under its setting URL's default path, which its string
    // no longer names: the request's own path and each directory above it are the defaults a cookie
    // this request can carry was filed under.
    let mut paths = path_candidates(url);
    // A response may also replace a pathless cookie by naming the path it is filed under, which can be
    // any directory this site's own cookies state explicitly — so those paths are probed too, or the
    // snapshot misses the cookie and `restore_clobbered_cookies` cannot put back what the response
    // overwrote (fd56c7b review). Only this site's cookies count: a `Domain=` cookie names its owner,
    // but a host-only one hides it, so the site is confirmed by one probe per domain — the only way,
    // since ureq's jar `Cookie` exposes no domain or path. Bounded by the per-site cookie cap.
    for (raw, name, own, named) in &stored {
        let Some(path) = own else { continue };
        let ours = match named.as_deref() {
            Some(domain) => domains.iter().any(|parent| parent.as_str() == domain),
            None => domains.iter().any(|domain| {
                #[cfg(test)]
                COOKIE_PROBES.with(|probes| probes.set(probes.get() + 1));
                jar.get(domain, path, name)
                    .map(|cookie| cookie.to_string())
                    .as_deref()
                    == Some(raw.as_str())
            }),
        };
        if ours {
            paths.push(path.clone());
        }
    }
    paths.sort_unstable();
    paths.dedup();
    let mut snapshot = Vec::new();
    for (raw, name, own, named_domain) in &stored {
        // A cookie whose `Domain=` names another site cannot be replaced by this response.
        let probe_domains: Vec<&String> = match named_domain {
            Some(domain) if domains.contains(domain) => vec![domain],
            Some(_) => continue,
            None => domains.iter().collect(),
        };
        let candidates: &[String] = match own {
            Some(path) => std::slice::from_ref(path),
            None => &paths,
        };
        for domain in probe_domains {
            for path in candidates {
                #[cfg(test)]
                COOKIE_PROBES.with(|probes| probes.set(probes.get() + 1));
                let hit = jar.get(domain, path, name);
                if hit.map(|cookie| cookie.to_string()).as_deref() == Some(raw.as_str()) {
                    snapshot.push(((name.clone(), domain.clone(), path.clone()), raw.clone()));
                }
            }
        }
    }
    snapshot
}

/// The URL a snapshot cookie is filed from: its own host and a path whose RFC 6265 5.1.4 default is its
/// stored path (a trailing `/` makes the default the directory itself), so `cookie_store` keys the value
/// exactly where it was, and restoring it can never plant it on another host.
fn restore_uri(domain: &str, path: &str) -> Option<ureq::http::Uri> {
    let mut path = path.to_owned();
    if !path.ends_with('/') {
        path.push('/');
    }
    format!("http://{domain}{path}").parse().ok()
}

/// Give a navigation hop's throwaway agent the destination site's `SameSite=None` cookies (D193). An
/// OIDC `form_post` or a SAML POST binding needs its correlation cookie on the cross-site POST
/// itself, and `SameSite=None` is a site saying "send me on exactly such a request" — so that one
/// setting is the hop's to carry. Nothing else moves: a `Lax` or `Strict` cookie stays behind (the
/// hop is cross-site), no other site's cookie comes along, and the copies live only in the hop's jar,
/// which dies with the hop; `file_hop_cookies` files the response's own headers, so they are never
/// refiled under the navigation's URL.
///
/// Each cookie is filed again under its own key's domain and path ([`restore_uri`]), never the
/// destination's: the snapshot probes a parent domain's cookies too, and a host-only one carries no
/// `Domain=` in its text, so parsing it against the destination's URL made it host-only for the
/// *destination* — sent to a subdomain with no claim to it, and filed there for good by
/// [`file_hop_cookies`] (review of ae55e9c).
fn carry_same_site_none(agent: &ureq::Agent, cookies: &[((String, String, String), String)]) {
    let mut jar = agent.cookie_jar_lock();
    for (key, raw) in cookies {
        let is_none = cookie::Cookie::parse(raw.as_str())
            .is_ok_and(|cookie| cookie.same_site() == Some(cookie::SameSite::None));
        if !is_none {
            continue;
        }
        let Some(target) = restore_uri(&key.1, &key.2) else {
            continue;
        };
        if let Ok(cookie) = ureq::Cookie::parse(raw.clone(), &target) {
            let _ = jar.insert(cookie, &target);
        }
    }
}

/// Give this hop's own agent the cookies the shared jar would send on this request, except the
/// `SameSite=Strict` ones a cross-site hop withholds — the one cookie rule `cookie_store` 0.22.1
/// does not apply itself (S-samesite). `snapshot` is the pre-request jar ([`hop_cookie_snapshot`]),
/// whose text still names each cookie's setting because [`keep_cookie_attributes`] filed it again.
/// The shared jar is never mutated: a same-site request running while this hop is called still sees
/// every cookie, and the hop's own jar applies the rest of the jar's rules (domain, path, `Secure`,
/// expiry) when it builds the `Cookie` header, so the hop sends what the shared jar would less the
/// Strict ones. Each cookie is filed under its own key's domain and path ([`restore_uri`]), never
/// the destination's; the copies die with the hop.
fn carry_hop_cookies(agent: &ureq::Agent, snapshot: &[((String, String, String), String)]) {
    let mut jar = agent.cookie_jar_lock();
    for (key, raw) in snapshot {
        let Ok(parsed) = cookie::Cookie::parse(raw.as_str()) else {
            continue;
        };
        if parsed.same_site() == Some(cookie::SameSite::Strict) {
            continue;
        }
        let Some(target) = restore_uri(&key.1, &key.2) else {
            continue;
        };
        if let Ok(cookie) = ureq::Cookie::parse(raw.clone(), &target) {
            let _ = jar.insert(cookie, &target);
        }
    }
}

/// File a navigation hop's response into the jar that outlives the hop (D173). A top-level
/// navigation's response may set cookies for its own site (RFC 6265bis 4.1.2.7), and the hop's jar
/// dies with the hop. `into` is the shared jar, or an accepted host's own (D81, D177). ureq filed the
/// response's `Set-Cookie` inside `call()`; each header is filed again here through `into`'s own
/// `insert`, so the jar's rules run on it: a `Domain=` that does not domain-match the responding host
/// is refused (a hop cannot name another site's cookie), a public suffix is refused, and a
/// `Max-Age=0` or past `Expires` expires the cookie the header names — which is how a site it does
/// not host ends the user's session there (an OIDC or SAML logout posts back from the identity
/// provider's site), and the hop's own jar could not carry that out. A refused header — a `__Host-`
/// one without its prefix's attributes, a public suffix, a `Secure` cookie over http — is put back by
/// the restore that follows, exactly as for a same-site response.
///
/// The copies [`carry_same_site_none`] put in the hop's jar are never read here, so they cannot be
/// refiled under the navigation's URL and widened to the destination's host (D207, review of
/// ae55e9c). A response cookie whose text happens to equal a carried one is filed under its own key;
/// the old exact-string skip dropped it (review of 048ecee, data loss).
fn file_hop_cookies(into: &ureq::Agent, url: &str, headers: &ureq::http::HeaderMap) {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return;
    };
    let mut jar = into.cookie_jar_lock();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        // A hop on its own jar files by hand, so the drop in `send` never sees these: a `Secure` cookie
        // a plain channel names is ignored whole (RFC 6265bis 5.6), as it is on the shared jar.
        if secure_over_insecure(value, url) {
            continue;
        }
        // Saved cookies outlive the run: the jar keeps this string, so a `Max-Age` is made absolute.
        if let Ok(cookie) = ureq::Cookie::parse(cookie_persist::absolute_expiry(value), &uri) {
            let _ = jar.insert(cookie, &uri);
        }
    }
}

/// Put back the cookie a `Set-Cookie` replaced when it must not have. A value the prefix, public-suffix,
/// `SameSite=None` or channel rule refuses is ignored, not an instruction to delete the cookie it
/// replaced; a response over http leaves a `Secure` cookie alone ("leave secure cookies alone", 6265bis
/// 5.4); and a `Domain=` cookie must not replace a host-only one of the same name, which a browser
/// keeps as a separate cookie. ureq
/// filed each of these inside `call()`, under cookie_store's shared `(domain, path, name)` key, before
/// the drops above removed the entry — so the snapshot entry for the key is filed back here, before the
/// cap counts it. The last `Set-Cookie` for a key is the one the jar kept; an accepted value the response
/// also set under that key is the newer one and wins.
fn restore_clobbered_cookies(
    agent: &ureq::Agent,
    headers: &ureq::http::HeaderMap,
    url: &str,
    snapshot: &[((String, String, String), String)],
) {
    let https = ureq::http::Uri::try_from(url)
        .ok()
        .and_then(|uri| {
            uri.scheme_str()
                .map(|scheme| scheme.eq_ignore_ascii_case("https"))
        })
        .unwrap_or(false);
    let mut last: Vec<((String, String, String), &str)> = Vec::new();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        let Some((name, domain, path, _)) = cap_key(value, url) else {
            continue;
        };
        let key = (name, domain, path);
        match last.iter_mut().find(|(seen, _)| seen == &key) {
            Some(slot) => slot.1 = value,
            None => last.push((key, value)),
        }
    }
    let mut jar = agent.cookie_jar_lock();
    for (key, value) in last {
        let Some((_, raw)) = snapshot.iter().find(|(stored, _)| stored == &key) else {
            continue;
        };
        let Ok(old) = cookie::Cookie::parse(raw.as_str()) else {
            continue;
        };
        let Ok(new) = cookie::Cookie::parse(value) else {
            continue;
        };
        let refused_prefix = !prefixed_cookie_is_allowed(value);
        let refused_suffix = claims_public_suffix(value, url);
        let refused_none = insecure_none(value);
        let refused_channel = secure_over_insecure(value, url);
        let secure_clobber = !https && old.secure().unwrap_or(false);
        let host_only_clobber = old.domain().is_none() && new.domain().is_some();
        if !(refused_prefix
            || refused_suffix
            || refused_none
            || refused_channel
            || secure_clobber
            || host_only_clobber)
        {
            continue;
        }
        let Some(target) = restore_uri(&key.1, &key.2) else {
            continue;
        };
        if let Ok(cookie) = ureq::Cookie::parse(raw.clone(), &target) {
            let _ = jar.insert(cookie, &target);
        }
    }
}

/// File this response's `Secure`, `SameSite` and `HttpOnly` cookies again. ureq hands a response's
/// cookies to `cookie_store` through its `From<Cookie> for RawCookie`, which keeps only the name, value,
/// domain, path and expiry: `HttpOnly` is lost too, and `document.cookie` must hide exactly those
/// cookies from the page and refuse a script's write over one (Script cookies use the real jar).
/// `Secure` and `SameSite` are dropped on the way into the jar, so the jar sends a
/// `Secure` cookie over http (S-c) and cannot tell a `SameSite=Strict` cookie from any other for the
/// cross-site withholding in `send_once` (S-samesite). The jar's own `Cookie::parse` — the path
/// [`restore_clobbered_cookies`] files with — keeps both, so a kept value is filed through it here: the
/// next hop's snapshot can then see the flag and the setting, and both rules have something to act on.
/// A value one of the refusal rules turned away — a prefix the name does not satisfy, a public suffix,
/// a `SameSite=None` without `Secure`, a `Secure` cookie from a plain channel — is not filed again,
/// which would undo the drop.
fn keep_cookie_attributes(agent: &ureq::Agent, headers: &ureq::http::HeaderMap, url: &str) {
    let Ok(uri) = ureq::http::Uri::try_from(url) else {
        return;
    };
    let mut jar = agent.cookie_jar_lock();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        let Ok(parsed) = cookie::Cookie::parse(value) else {
            continue;
        };
        if parsed.secure() != Some(true)
            && parsed.same_site().is_none()
            && parsed.http_only() != Some(true)
        {
            continue;
        }
        let refused_suffix = claims_public_suffix(value, url);
        if refused_suffix || !prefixed_cookie_is_allowed(value) || insecure_none(value) {
            continue;
        }
        if secure_over_insecure(value, url) {
            continue;
        }
        // Saved cookies outlive the run: the jar keeps this string, so a `Max-Age` is made absolute.
        if let Ok(cookie) = ureq::Cookie::parse(cookie_persist::absolute_expiry(value), &uri) {
            let _ = jar.insert(cookie, &uri);
        }
    }
}

/// Whether a `Set-Cookie` value satisfies the rules for the prefix its name carries (RFC 6265bis
/// 4.1.3), `true` for a name with no prefix. A `__Host-` cookie must carry `Secure`, must not carry a
/// `Domain` attribute, and must carry `Path=/`; a `__Secure-` cookie must carry `Secure`. The prefix
/// itself is case-sensitive, as the spec spells it, and the attributes are read with the jar's own
/// parser so this cannot disagree with what ureq files.
fn prefixed_cookie_is_allowed(set_cookie: &str) -> bool {
    let Ok(parsed) = cookie::Cookie::parse(set_cookie) else {
        // A value the jar's own parser cannot read: if it names a prefix, it cannot be shown to satisfy
        // the rule and is refused; anything else is left to ureq.
        let name = set_cookie.split('=').next().unwrap_or("").trim();
        return !(name.starts_with("__Host-") || name.starts_with("__Secure-"));
    };
    let name = parsed.name();
    let secure = parsed.secure().unwrap_or(false);
    if let Some(rest) = name.strip_prefix("__Host-") {
        return !rest.is_empty()
            && secure
            && parsed.domain().is_none()
            && parsed.path() == Some("/");
    }
    if let Some(rest) = name.strip_prefix("__Secure-") {
        return !rest.is_empty() && secure;
    }
    true
}

/// The cookie-prefix rules: a `Set-Cookie` that its own prefix does not allow is removed from the jar,
/// so it is neither stored nor sent. A site that names its session cookie `__Host-session` relies on the
/// browser refusing everything else under that name, and the rule exists precisely so a host which can
/// set a cookie for a *shared parent domain* — a sibling subdomain, or any host the domain serves —
/// cannot plant or overwrite it. ureq stores every `Set-Cookie` inside `call()`, so the refused one is
/// taken out here, before the next hop or request can send it: the same shape as the public-suffix check
/// below. A cookie with no prefix, or one that satisfies its prefix, is left exactly as it is.
fn drop_prefixed_cookies(agent: &ureq::Agent, headers: &ureq::http::HeaderMap, url: &str) {
    let mut jar = agent.cookie_jar_lock();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        if prefixed_cookie_is_allowed(value) {
            continue;
        }
        let Some((name, domain, path, _)) = cap_key(value, url) else {
            continue;
        };
        jar.remove(&domain, &path, &name);
    }
}

/// Whether a `Set-Cookie` is a `SameSite=None` cookie without `Secure`. RFC 6265bis 5.6 says a browser
/// must ignore such a header outright: `None` is the setting that asks for the cookie on a cross-site
/// request, and `Secure` is the one thing keeping it off a plain http connection.
fn insecure_none(set_cookie: &str) -> bool {
    cookie::Cookie::parse(set_cookie).is_ok_and(|cookie| {
        cookie.same_site() == Some(cookie::SameSite::None) && cookie.secure() != Some(true)
    })
}

/// Whether a response's URL is a secure context for the cookie rules: https, or http on loopback — a
/// `localhost` name, or a loopback address — the rule a page's own script write already reads in
/// [`document_cookie::secure_context`], so the response path and the script path agree. A URL that
/// cannot be read is not secure: a cookie refused there cannot be sent by mistake, and nothing here
/// fails a request.
fn secure_channel(url: &str) -> bool {
    ureq::http::Uri::try_from(url).is_ok_and(|uri| document_cookie::secure_context(&uri))
}

/// Whether a `Set-Cookie` names `Secure` while the response that carried it arrived over a channel that
/// is not a secure context. RFC 6265bis 5.6 ignores such a header whole: `Secure` is what keeps a
/// cookie off a plain http connection, and one planted from there would ride the host's https requests
/// later (cookie fixation). Read with the jar's own parser, as the prefix rules are.
fn secure_over_insecure(set_cookie: &str, url: &str) -> bool {
    cookie::Cookie::parse(set_cookie).is_ok_and(|cookie| cookie.secure() == Some(true))
        && !secure_channel(url)
}

/// A `Secure` cookie a plain http response names is ignored whole (RFC 6265bis 5.6), so it is taken out
/// of the jar before anything can file it again or count it: ureq stored it inside `call()`, before
/// `send` saw the response, and [`keep_cookie_attributes`] would file the flag back. It runs before
/// [`restore_clobbered_cookies`] so an http response that overwrote a cookie still has the jar's own
/// value put back: the drop removes the attacker's header, not the cookie the jar held.
fn drop_insecure_secure_cookies(agent: &ureq::Agent, headers: &ureq::http::HeaderMap, url: &str) {
    let mut jar = agent.cookie_jar_lock();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        if !secure_over_insecure(value, url) {
            continue;
        }
        let Some((name, domain, path, _)) = cap_key(value, url) else {
            continue;
        };
        jar.remove(&domain, &path, &name);
    }
}

/// The `SameSite=None` rule: ureq stores every `Set-Cookie` inside `call()`, so a `None` cookie without
/// `Secure` is taken back out here, before the next hop or request can send it — the same shape as the
/// prefix and public-suffix checks. The header itself is ignored whole, so nothing it named stays.
fn drop_insecure_none_cookies(agent: &ureq::Agent, headers: &ureq::http::HeaderMap, url: &str) {
    let mut jar = agent.cookie_jar_lock();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        if !insecure_none(value) {
            continue;
        }
        let Some((name, domain, path, _)) = cap_key(value, url) else {
            continue;
        };
        jar.remove(&domain, &path, &name);
    }
}

/// ureq copies every `Set-Cookie` into the agent's jar inside `call()`, before `send` sees the
/// response, and its jar has no public-suffix check. Remove what it just stored when the
/// cookie's `Domain` names a public suffix (S3): otherwise a cookie set by `evil.co.uk` for
/// `co.uk` is sent to `bank.co.uk`, and one set by `attacker.github.io` for `github.io` is
/// sent to `victim.github.io`.
fn drop_public_suffix_cookies(agent: &ureq::Agent, headers: &ureq::http::HeaderMap, url: &str) {
    let mut jar = agent.cookie_jar_lock();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        let Some((name, domain, path, named)) = cap_key(value, url) else {
            continue;
        };
        if named && is_public_suffix(&domain) {
            jar.remove(&domain, &path, &name);
        }
    }
}

/// ureq copies every `Set-Cookie` into the agent's jar inside `call()`, before `send` sees the
/// response, and its jar has no size limit: a site that answers with thousands of cookies grows this
/// process without bound (S4). Keep what one site (one host) may leave in the jar inside
/// [`MAX_COOKIES`] and [`MAX_COOKIE_BYTES`], dropping the oldest accepted cookies first as a browser
/// does — except a cookie that is itself over the whole byte budget, which can never fit and is
/// dropped on its own rather than emptying the jar around it. Other hosts' cookies are left alone:
/// the cap is per site, and the shared agent's jar holds many sites. The response itself is never
/// failed for this. Two walks of the acceptance order per response — the duplicate clean-up and the
/// live-cookie pass — not one per cookie (D176); the order and the jar are both held under one lock
/// while this runs, so its cost is every first-party request's wait.
fn cap_cookies(
    agent: &ureq::Agent,
    headers: &ureq::http::HeaderMap,
    url: &str,
    order: Option<&'static Mutex<VecDeque<CookieKey>>>,
) {
    // The two shared agents keep their jars across requests, so their acceptance order lives beside them
    // (ureq's jar exposes no creation time and iterates in hash order, so the order has to be remembered
    // here). A fresh agent's jar dies with that one response, so this response's own header order is the
    // whole story. Shortcut: `Max-Age`/`Expires` stay ureq's business; nothing here schedules a removal.
    let mut fresh = VecDeque::new();
    let mut held;
    let order: &mut VecDeque<CookieKey> = match order {
        Some(shared) => {
            held = shared.lock().unwrap_or_else(|e| e.into_inner());
            &mut held
        }
        None => &mut fresh,
    };
    // One site, not one host (2b1e974 review 2): `a.evil.test` and `b.evil.test` can both set cookies
    // for `evil.test`, so counting them apart let a page with wildcard DNS grow the one jar for its site
    // by 180 cookies per subdomain. `site_of` is the registrable domain — an IP or a single-label host is
    // its own site — so every host under it shares the cap.
    let site = site::site_of(url);
    if site.is_empty() {
        return;
    }
    // The response's own keys first, in one walk of the headers: a cookie this response names twice is
    // its later value, and takes the newest place once — the earlier setting is dropped here rather
    // than by a lookup in the order for every line (D176).
    let mut placed: Vec<Option<CookieKey>> = Vec::new();
    let mut at: HashMap<CookieKey, usize> = HashMap::new();
    for value in headers
        .get_all(ureq::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        // A `Secure` cookie a plain channel names is ignored whole (RFC 6265bis 5.6), so it never takes
        // a place in the order or counts against the site's cap.
        if secure_over_insecure(value, url) {
            continue;
        }
        let Some((name, domain, path, _)) = cap_key(value, url) else {
            continue;
        };
        let key = (site.clone(), name, domain, path);
        if let Some(earlier) = at.insert(key.clone(), placed.len()) {
            placed[earlier] = None;
        }
        placed.push(Some(key));
    }
    let incoming: Vec<CookieKey> = placed.into_iter().flatten().collect();
    // One walk of the order takes those keys out of where they were, so the append below is the newest
    // acceptance; the order holds other sites' cookies, which a page's own response cannot reorder.
    let coming: HashSet<&CookieKey> = incoming.iter().collect();
    #[cfg(test)]
    ORDER_PASSES.with(|passes| passes.set(passes.get() + 1));
    order.retain(|seen| !coming.contains(seen));
    order.extend(incoming);

    let mut jar = agent.cookie_jar_lock();
    // One walk of the order rebuilds it without this site's dead cookies (expired, deleted, dropped as
    // a public suffix) and records the site's live ones — their place and their size — so the cap below
    // is arithmetic on that list rather than a rescan per cookie removed (D176).
    #[cfg(test)]
    ORDER_PASSES.with(|passes| passes.set(passes.get() + 1));
    let mut kept: VecDeque<CookieKey> = VecDeque::with_capacity(order.len());
    let mut live: Vec<(usize, usize)> = Vec::new();
    for key in order.drain(..) {
        if key.0 != site {
            kept.push_back(key);
            continue;
        }
        let Some(cookie) = jar.get(&key.2, &key.3, &key.1) else {
            continue;
        };
        live.push((kept.len(), cookie.name().len() + cookie.value().len()));
        kept.push_back(key);
    }

    // The cap: a cookie bigger than the whole byte budget can never fit and goes on its own, then the
    // oldest ones, until the site is inside both limits.
    let mut count = live.len();
    let mut bytes: usize = live.iter().map(|(_, size)| size).sum();
    let mut dropped = vec![false; live.len()];
    for (i, (_, size)) in live.iter().enumerate() {
        if count <= MAX_COOKIES && bytes <= MAX_COOKIE_BYTES {
            break;
        }
        if *size > MAX_COOKIE_BYTES {
            dropped[i] = true;
            count -= 1;
            bytes -= size;
        }
    }
    let mut remove_at: Vec<usize> = Vec::new();
    for (i, (at, size)) in live.iter().enumerate() {
        if count <= MAX_COOKIES && bytes <= MAX_COOKIE_BYTES {
            break;
        }
        if !dropped[i] {
            remove_at.push(*at);
            count -= 1;
            bytes -= size;
        }
    }
    remove_at.extend(
        live.iter()
            .zip(&dropped)
            .filter(|(_, dropped)| **dropped)
            .map(|((at, _), _)| *at),
    );
    // One pass keeps the survivors where the walk put them and takes each dropped cookie out of the
    // jar as its key goes by. Removing by index shifted the tail for every cookie dropped, under the
    // jar lock, so a response naming thousands paid a quadratic shift (review carried-over item).
    remove_at.sort_unstable();
    let mut dropped_at = remove_at.into_iter().peekable();
    let mut at = 0;
    kept.retain(|key| {
        let dropped = dropped_at.next_if_eq(&at).is_some();
        at += 1;
        if dropped {
            jar.remove(&key.2, &key.3, &key.1);
        }
        !dropped
    });
    *order = kept;
}

/// One request: a GET, or a POST when `shape.post` is `(content type, body)`, with `shape.headers` set.
/// A GET with `cache` set goes through the HTTP cache (D40): a fresh stored copy is returned without a
/// request, a stale one is revalidated with its `ETag`/`Last-Modified` and a `304` returns the stored
/// body, and a cacheable `200` is stored. The response comes back whole — status and headers included —
/// so a page's `fetch()` can report them; [`Raw::success`] turns a non-2xx into an error for the
/// document paths. Every request carries the agent's [`USER_AGENT`], the caller's `accept` and
/// `Accept-Language` (see [`with_common_headers`]), and advertises only the content encoding ureq was
/// built to decode.
fn send(
    agent: &ureq::Agent,
    url: &str,
    limit: usize,
    shape: Shape<'_>,
    cache: Option<bool>,
    accept: &str,
    route: Route<'_>,
) -> Result<Raw, NetError> {
    send_once(agent, url, limit, shape, cache, accept, route, true)
}

/// The cached answer a request may be served without, or the final hop's answer before its body is
/// read: what [`send_once`] and [`document_from_with_limit`] both start from. Not boxed: clippy's
/// variant-size lint would trade the stack value of one call for a heap allocation on every request.
#[allow(clippy::large_enum_variant)]
enum Start {
    Cached(cache::Hit),
    Live(Started),
}

/// A request that reached its final hop, with the status and the headers both callers need already
/// read. The body is still on the wire; the cache bookkeeping stays for [`send_once`]'s tail.
struct Started {
    resp: ureq::http::Response<ureq::Body>,
    status: u16,
    headers: Vec<(String, String)>,
    content_type: Option<String>,
    content_disposition: Option<String>,
    /// The response's `Last-Modified`, as sent: what `document.lastModified` reports.
    last_modified: Option<String>,
    refresh: Option<String>,
    csp: Option<String>,
    /// The final response's `Referrer-Policy`, parsed: the next navigation started from this document
    /// sends what it allows.
    referrer_policy: ReferrerPolicy,
    final_url: String,
    key: Option<cache::Key>,
    validators: Option<(Option<String>, Option<String>)>,
    redirects: usize,
    was_post: bool,
}

/// The request [`send_once`] makes before it reads the body: HSTS, cookies, redirects and the
/// certificate rules all run here, so the buffered document path and the streaming one cannot drift.
#[allow(clippy::too_many_arguments)]
fn send_start(
    agent: &ureq::Agent,
    url: &str,
    shape: Shape<'_>,
    cache: Option<bool>,
    accept: &str,
    route: Route<'_>,
    save: Option<Duration>,
) -> Result<Start, NetError> {
    // F011 (1): everything below runs inside the network — DNS, the TLS handshake, the body — and a
    // process that tears down here aborts in aws-lc-rs, so the exit path counts on this guard.
    let _inflight = inflight::InFlight::enter();
    // S-hsts: a host that has asked for https only is reached over https, so an `http://` URL for it —
    // typed, linked, or the target of a redirect — is upgraded here, in the one funnel every request is
    // built from, before the cache is consulted or anything goes out. Only the scheme changes, and
    // without a live entry nothing changes at all: there is no fallback to http anywhere.
    let requested = url;
    let upgraded = hsts::upgrade(requested);
    let url = upgraded.as_deref().unwrap_or(url);
    let key = match (&shape.post, cache) {
        (None, Some(first_party)) => Some(cache::Key {
            // P2-14: the top-level site that asked. A document's sub-resource belongs to the document's
            // site, a navigation to its own, and an isolated request to none.
            site: match route.jar {
                Jar::TopLevel => site::partition_of(url),
                Jar::ForDocument(doc) => site::partition_of(doc),
                Jar::Isolated => site::NO_DOCUMENT_PARTITION.to_owned(),
                Jar::Credentialless(doc) => site::partition_of(doc),
            },
            url: url.to_owned(),
            first_party,
        }),
        _ => None,
    };
    // F5: mixed content is judged before the cache is asked. The cache key ignores the scheme (a site's
    // `http://` and `https://` URLs share a first-party entry), so a script cached while the user was on
    // an http page would otherwise be served to an https document without ever reaching the check in the
    // hop loop below.
    let mixed = |target: &str| match route.jar {
        Jar::ForDocument(doc) | Jar::Credentialless(doc) => {
            mixed_content_refusal(Some(doc), target)
        }
        _ => None,
    };
    if let Some(why) = mixed(url) {
        return Err(refused(url, why));
    }
    // A top-level navigation a page starts is judged here, before the cache is asked, by the address
    // its target host answers from — the same rule the page's own requests get, and the same one every
    // redirect hop is held to below. A name rebound to this machine since the page loaded therefore
    // lands nothing, and the refusal names the reason for the page the shell draws.
    if matches!(route.jar, Jar::TopLevel)
        && let Some(why) = route
            .initiator
            .and_then(|doc| site::private_network_refusal(doc, url))
    {
        return Err(refused(url, why));
    }
    // `form-action` is judged before the cache is asked too, as mixed content is: a stored copy
    // must not serve a GET form for a URL the submitting page's policy refuses. The variant is the
    // one the shell reads as a form refusal (like the hop loop's), so the page on screen stays.
    if let Some((policy, doc)) = route.form_policy
        && !policy.allows_form_action(doc, url)
    {
        return Err(NetError::Refused {
            url: url.to_owned(),
            reason: "refused by the page's form-action".to_owned(),
        });
    }
    // The origin a `fetch()` must stay on, if it is one: the *document's*, not the request's, so a
    // request that leaves it is refused here — before the cache is asked and before anything is sent —
    // even when the caller forgot to compare (S1/B1). Every redirect hop is held to it below. A
    // request with no origin of its own (`data:`, `blob:`) is not compared: it is no other site's.
    // It is compared on the URL as the page named it, before the upgrade above: an HSTS upgrade keeps
    // the host and port and changes only the scheme, so the request still lands where the page asked,
    // and comparing the upgraded URL would refuse an http page its own fetch the moment its host
    // became https-only.
    let origin = match route.jar {
        Jar::ForDocument(doc) if route.same_origin => site::origin(doc),
        _ if route.same_origin => site::origin(requested),
        _ => None,
    };
    if let Some(origin) = &origin
        && let Some(request) = site::origin(requested)
        && request != *origin
    {
        return Err(refused(
            url,
            "a fetch() may not leave the document's origin".to_owned(),
        ));
    }
    let mut validators = None;
    if let Some(key) = &key {
        match cache::lookup(key) {
            cache::Lookup::Fresh(hit) => {
                // The stored response may itself have come from a URL a hop reached — a redirect,
                // or an https upgrade — and the hops it never took are judged here instead.
                if let Some(err) = cached_copy_refusal(&hit, route) {
                    return Err(err);
                }
                NET_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
                return Ok(Start::Cached(hit));
            }
            cache::Lookup::Stale {
                etag,
                last_modified,
            } => validators = Some((etag, last_modified)),
            cache::Lookup::Miss => {}
        }
    }
    // Whether the original request was a POST (a 301/302/303 turns it into a GET, but the cached
    // copies are still invalidated below).
    let was_post = shape.post.is_some();
    let mut current = url.to_owned();
    let mut shape = shape;
    let mut redirects = 0usize;
    // S-samesite: once any hop was cross-site to the initiator, the navigation stays cross-site for
    // the rest of its chain (RFC 6265bis 5.2 judges it as a whole).
    let mut cross_site_chain = false;
    let resp = loop {
        // `img-src`: an image that was allowed at the URL the page named is judged again on every
        // hop, so a redirect cannot carry it to a URL the policy refuses.
        if let Some((policy, doc)) = route.image_policy
            && !policy.allows_image(doc, &current)
        {
            return Err(refused(&current, "refused by the page's img-src".into()));
        }
        // `style-src`: a linked stylesheet is judged the same way on every hop, so a redirect cannot
        // carry the sheet to a URL the page could not have named.
        if let Some((policy, doc)) = route.style_policy
            && !policy.allows_stylesheet(doc, &current)
        {
            return Err(refused(&current, "refused by the page's style-src".into()));
        }
        // `font-src`: a font is judged the same way on every hop, so a redirect cannot carry it to a
        // URL the page could not have named.
        if let Some((policy, doc)) = route.font_policy
            && !policy.allows_font(doc, &current)
        {
            return Err(refused(&current, "refused by the page's font-src".into()));
        }
        // `worker-src`: a worker's script is judged the same way on every hop, so a redirect cannot
        // carry the worker to a URL the page could not have named.
        if let Some((policy, doc)) = route.worker_policy
            && !policy.allows_worker(doc, &current)
        {
            return Err(refused(&current, "refused by the page's worker-src".into()));
        }
        // `frame-src`: an `<iframe>`'s document is judged the same way on every hop, so a redirect
        // cannot carry the frame to a URL the page could not have named.
        if let Some((policy, doc)) = route.frame_policy
            && !policy.allows_frame(doc, &current)
        {
            return Err(refused(&current, "refused by the page's frame-src".into()));
        }
        // `form-action`: a form POST's every hop is judged by the submitting document's policy, so a
        // redirect cannot carry the submitted body to a URL the policy refuses. The queue-time check
        // in the shell covers the action the form named, not the hops it redirects to.
        if let Some((policy, doc)) = route.form_policy
            && !policy.allows_form_action(doc, &current)
        {
            return Err(NetError::Refused {
                url: current.clone(),
                reason: "refused by the page's form-action".to_owned(),
            });
        }
        // S-samesite: a navigation another site started does not carry this site's `SameSite=Strict`
        // cookies (RFC 6265bis 5.2), the one cookie rule the jar does not apply itself. The check
        // covers the navigation as a whole: a chain that went cross-site stays cross-site for its
        // later hops, even when one comes back to the initiator's own site. `reached_via`, not
        // `initiator`: a reload after a move asks how the entry was first reached, and nothing judges
        // that reload's `Referer` or its address by it.
        cross_site_chain |= route
            .reached_via
            .is_some_and(|reached_via| !site::same_site(Some(reached_via), &current));
        let cross_site_hop = cross_site_chain;
        // A top-level navigation a page starts is judged on every hop, as the page's own requests
        // are: a rebound name is refused by the address it answers from, and a redirect cannot carry
        // the navigation to a URL the page could not have named. The check sits above the choice of
        // jar because a hop that keeps this site's cookies or takes the accepted-host agent is still
        // the page's navigation, and behind a proxy the hop's own name is the only thing judged at
        // all (the proxy resolves it, and the connection is to the proxy). The user's own navigation
        // names no initiator and is never judged, so a typed `localhost` still connects.
        if matches!(route.jar, Jar::TopLevel)
            && let Some(why) = route
                .initiator
                .and_then(|doc| site::private_network_refusal(doc, &current))
        {
            return Err(refused(&current, why));
        }
        // The agent for this hop — a top-level request keeps the one it was given (the shared jar), a
        // document-scoped one re-picks against that document for the hop's own site, and an isolated one
        // is a fresh, cookie-less agent every time (D73) — and, with it, the acceptance order that jar
        // keeps. The order belongs to the *agent*, not to the route (2b1e974 review 1): a first-party
        // sub-resource and a page's own `fetch()` reach the same long-lived jar as a top-level load, so
        // keying the order by route left every cookie they set uncounted and a page that fetched itself
        // in a loop grew the jar without bound. Only an agent whose jar outlives the request has an
        // order; a fresh agent's jar dies with this response, so its own header order is the whole story.
        let (hop, order) = match route.jar {
            // A hop cross-site to the initiator withholds this site's `SameSite=Strict` cookies, and
            // does it in a jar of its own: taking them out of the shared jar and putting them back
            // would hide them from a same-site request that ran while this hop was called.
            Jar::TopLevel if cross_site_hop => {
                let order = if accepted_host(&current) {
                    &ACCEPTED_COOKIE_ORDER
                } else {
                    &SHARED_COOKIE_ORDER
                };
                (build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT), Some(order))
            }
            // D81: the user accepted this host's certificate, so the one agent that does not verify
            // certificates serves it — and every other host keeps the agent it was given.
            Jar::TopLevel if accepted_host(&current) => {
                (accepted_agent().clone(), Some(&ACCEPTED_COOKIE_ORDER))
            }
            // A top-level request keeps the agent it was given; the hop was already judged above.
            Jar::TopLevel => (agent.clone(), Some(&SHARED_COOKIE_ORDER)),
            Jar::ForDocument(doc) => {
                if let Some(why) = mixed_content_refusal(Some(doc), &current) {
                    return Err(refused(&current, why));
                }
                let (hop, first_party) = agent_for(Some(doc), &current);
                let order = first_party.then(|| {
                    if accepted_host(&current) {
                        &ACCEPTED_COOKIE_ORDER
                    } else {
                        &SHARED_COOKIE_ORDER
                    }
                });
                (hop, order)
            }
            // A fresh, cookie-less agent for this hop; the certificate exception the user granted is
            // the connector's business, so it still applies (D170).
            Jar::Isolated => (build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT), None),
            // A cross-origin request carries no cookies on any hop, and every hop is judged as the
            // first was: mixed content, and a public page reaching this machine or the local network.
            Jar::Credentialless(doc) => {
                if let Some(why) = mixed_content_refusal(Some(doc), &current) {
                    return Err(refused(&current, why));
                }
                if let Some(why) = site::private_network_refusal(doc, &current) {
                    return Err(refused(&current, why));
                }
                (cross_origin_agent(doc), None)
            }
        };
        // A form POST is a top-level navigation, so a cross-site hop's response may still set cookies
        // for its site (RFC 6265bis 4.1.2.7) even though the hop itself carried none (D60). The hop's
        // fresh jar dies with it, so what it filed is copied into the jar that outlives it — the shared
        // jar, or an accepted host's own (D81) — and the rules below run there under that jar's order
        // (D177). A sub-resource's or a `fetch()`'s third-party response keeps D30's rule: `navigation`
        // is only set by the form POST's route.
        let navigation_hop = route.navigation && order.is_none();
        // A hop on an agent of its own files its response into the jar that outlives it: the shared
        // jar, or — when the user accepted the hop host's certificate — the accepted host's own jar,
        // so the unverified server cannot plant a cookie in the jar verified connections use.
        let own_jar_hop = cross_site_hop && matches!(route.jar, Jar::TopLevel);
        let accepted_navigation = navigation_hop && accepted_host(&current);
        let filing = if navigation_hop {
            if accepted_navigation {
                accepted_agent()
            } else {
                crate::agent()
            }
        } else if own_jar_hop {
            if accepted_host(&current) {
                accepted_agent()
            } else {
                agent
            }
        } else {
            &hop
        };
        let order = if navigation_hop {
            Some(if accepted_navigation {
                &ACCEPTED_COOKIE_ORDER
            } else {
                &SHARED_COOKIE_ORDER
            })
        } else {
            order
        };
        // Snapshot before `call()` overwrites any cookie: a refused prefix, a non-https overwrite of a
        // Secure one, or a `Domain=` cookie replacing a host-only one must leave the old value alone,
        // and by this point the jar still holds it.
        let saved = hop_cookie_snapshot(filing, &current, order);
        // D60's cross-site hop starts with an empty jar; the one exception is the site's own
        // `SameSite=None` cookies, which exist to be sent on a cross-site request like this POST
        // (D193). They go into the hop's jar under their own domains, which dies with the hop, and
        // `file_hop_cookies` files only the response's own headers, so they are never refiled under
        // this URL (D207).
        if navigation_hop {
            carry_same_site_none(&hop, &saved);
        } else if own_jar_hop {
            // S-samesite: the shared jar is not mutated to withhold this site's `SameSite=Strict`
            // cookies; this hop's own jar carries every cookie the jar would send except those, so a
            // same-site request that runs while the hop is called still sees the whole shared jar.
            carry_hop_cookies(&hop, &saved);
        }
        // The `Referer` this hop sends: taken from the page that made the request, never from a
        // script — the full URL on the page's own origin, only the origin across origins, and
        // nothing on an https-to-http downgrade, the default a modern browser sends. A redirect
        // chain keeps the page it started from, because the initiator never changes.
        let referer = referer_for(route.referrer, &current, route.referrer_policy);
        // A public page's request connects to no address on this machine or the local network, on
        // its own site as across sites: the name it was loaded from may answer a local address now.
        // A top-level navigation the page starts is judged with that same map and the same refusal:
        // its target's host may have been rebound to this machine since the page loaded, and the new
        // document would be that address's. The user's own navigation names no initiator and is never
        // judged, so a typed `localhost` still connects.
        let public = match route.jar {
            Jar::ForDocument(doc) | Jar::Credentialless(doc) => site::public_document(doc),
            Jar::TopLevel => route.initiator.is_some_and(site::public_document),
            Jar::Isolated => false,
        };
        let _public = PublicOnly::enter(public);
        // Top-level loads started by the user or a local page may mark a host local. Recording a
        // refused local answer for a public page would let it bypass the check on its next try.
        let _top_level = TopLevel::enter(matches!(route.jar, Jar::TopLevel) && !public);
        let resp = request(
            &hop,
            &current,
            &shape,
            accept,
            validators.as_ref(),
            referer.as_deref(),
            save,
        )
        .map_err(|err| transport_error(&current, err))?;
        // A hop on an agent of its own — a form POST's, or a cross-site navigation's — ran on a jar
        // that dies with it; what its response filed or deleted is applied to the jar that outlives it
        // before the rules below run there.
        if navigation_hop || own_jar_hop {
            file_hop_cookies(filing, &current, resp.headers());
        }
        // ureq stored this hop's Set-Cookie in its jar inside `call()`; drop a public-suffix one now,
        // before this hop's redirect — or the next request — can send it (S3/B1), and keep the jar
        // inside its caps (S4). The two agents whose jars outlive a request remember their own
        // acceptance order, which this hop's choice above already picked.
        drop_public_suffix_cookies(filing, resp.headers(), &current);
        // The prefix rules run before the cap: a `__Host-`/`__Secure-` cookie that its prefix does not
        // allow is gone before any later hop or request can send it, and the cap never counts it. The
        // `SameSite=None` rule runs beside it for the same reason: a `None` cookie without `Secure` is
        // ignored whole (RFC 6265bis 5.6), so nothing it named is stored.
        drop_prefixed_cookies(filing, resp.headers(), &current);
        // A `Secure` cookie a plain channel names is ignored whole (RFC 6265bis 5.6) and never counted;
        // it must not ride the host's later https requests, and the restore below must not put one back.
        drop_insecure_secure_cookies(filing, resp.headers(), &current);
        drop_insecure_none_cookies(filing, resp.headers(), &current);
        // ureq's own store dropped the `Secure` and `SameSite` attributes on the way into the jar; file
        // those values again through the jar's `Cookie::parse`, before the restore, the cap and the next
        // hop's cross-site check look at them.
        keep_cookie_attributes(filing, resp.headers(), &current);
        // Put back whatever those drops, or an overwrite the rules forbid, removed from the jar, so a
        // refused or non-secure header cannot log the user out or replace another host's cookie.
        restore_clobbered_cookies(filing, resp.headers(), &current, &saved);
        cap_cookies(filing, resp.headers(), &current, order);
        // Saved cookies outlive the run: a change to the shared jar is written back, debounced.
        if order.is_some_and(|order| std::ptr::eq(order, &SHARED_COOKIE_ORDER))
            && resp.headers().contains_key(ureq::http::header::SET_COOKIE)
        {
            cookie_persist::cookies_changed();
        }
        let Some(location) = redirect_target(&resp) else {
            break resp;
        };
        let next = resolve_location(&current, &location).ok_or_else(|| {
            refused(
                &current,
                format!("redirect Location {location:?} is not a URL"),
            )
        })?;
        // Fetch taints the request's origin when a redirect leaves the current URL's origin, but
        // only when the request did not start there: a POST answered by a hop on the page's own
        // origin still names that origin to the next site, the page's direct partner. From a hop
        // after that, `Origin: null` says some other origin posted, not which page. Compared on the
        // address the server named, before the upgrade below, as the `fetch()` origin check is.
        let here = site::origin(&current);
        let left_origin =
            here != site::origin(&next) && route.referrer.and_then(site::origin) != here;
        // A page's `fetch()` may not be redirected off its origin: that is a network error, not a
        // request that silently carries the page's place elsewhere (S1/B1). Compared before the
        // upgrade below, on the address the server named, for the same reason as the first URL.
        if let Some(origin) = &origin
            && site::origin(&next).as_deref() != Some(origin.as_str())
        {
            return Err(refused(
                &next,
                "redirect leaves the request's origin: a fetch() may not follow it".to_owned(),
            ));
        }
        // S-hsts again, for the same reason as the URL this load started with: a hop that names the
        // host's `http://` address is upgraded before it is requested, never sent in the clear first.
        let next = hsts::upgrade(&next).unwrap_or(next);
        redirects += 1;
        if redirects > MAX_REDIRECTS {
            return Err(refused(
                url,
                format!("too many redirects (more than {MAX_REDIRECTS})"),
            ));
        }
        shape = shape
            .redirect(resp.status().as_u16())
            .left_origin(left_origin);
        current = next;
        // Validators belong to the original URL's stored entry; a followed URL has none.
        validators = None;
    };

    let status = resp.status().as_u16();
    // S-hsts: the response this load ended on is the one that can set or refresh its host's entry — an
    // intermediate hop's header is not the answer the site gave for the URL that was asked for. The
    // entry is for this run only (see `hsts`); a restart re-learns it.
    // e1afed9 review 1: RFC 6797 8.1 says a header received with a certificate error is ignored. The
    // accepted-certificate agent serves hosts whose error the user overrode, so a server that got a
    // certificate accepted must not use this response to pin itself (or its subdomains) for the run.
    if !accepted_host(&current) {
        hsts::observe(&current, resp.headers());
    }
    // The response headers, copied before the body is consumed: the cache reads some of them, and a
    // page's `fetch()` reports all of them.
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_owned(),
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            )
        })
        .collect();
    let final_url = current;
    let header = |name: &str| {
        resp.headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let (content_type, content_disposition) =
        (header("content-type"), header("content-disposition"));
    let last_modified = header("last-modified");
    // B2/refresh: an HTTP `Refresh` header is the meta-refresh instruction, carried as sent; the
    // shell parses it with `meow_nav::parse_refresh` against the final URL.
    let refresh = header("refresh");
    // Every `Content-Security-Policy` value, in the order the response gave them: a value may hold
    // several policies, and each applies (the shell holds the document to all of them).
    let csp = {
        let joined = resp
            .headers()
            .get_all("content-security-policy")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect::<Vec<_>>()
            .join(", ");
        (!joined.trim().is_empty()).then_some(joined)
    };
    // The next navigation this document starts carries this policy (last known token wins).
    let referrer_header = {
        let joined = resp
            .headers()
            .get_all("referrer-policy")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect::<Vec<_>>()
            .join(", ");
        (!joined.trim().is_empty()).then_some(joined)
    };
    let referrer_policy = ReferrerPolicy::parse(referrer_header.as_deref());
    Ok(Start::Live(Started {
        resp,
        status,
        headers,
        content_type,
        content_disposition,
        last_modified,
        refresh,
        csp,
        referrer_policy,
        final_url,
        key,
        validators,
        redirects,
        was_post,
    }))
}

/// Whether a cached copy may be served to this route at all, judged at the URL its bytes came from:
/// mixed content by the document's scheme, then its page's `img-src`, `style-src`, `worker-src`,
/// `frame-src` or `form-action`.
/// A copy is filed under the URL the page named, but its bytes belong to the final one, and the
/// hops it never took would have been judged there — so `send_start`'s fresh hit and the `304`
/// re-serves (`send_once`'s and `document_start`'s) all ask this.
fn cached_copy_refusal(hit: &cache::Hit, route: Route<'_>) -> Option<NetError> {
    let mixed = match route.jar {
        Jar::ForDocument(doc) | Jar::Credentialless(doc) => {
            mixed_content_refusal(Some(doc), &hit.final_url)
        }
        _ => None,
    };
    if let Some(why) = mixed {
        return Some(refused(&hit.final_url, why));
    }
    if let Some((policy, doc)) = route.image_policy
        && !policy.allows_image(doc, &hit.final_url)
    {
        return Some(refused(
            &hit.final_url,
            "refused by the page's img-src".into(),
        ));
    }
    if let Some((policy, doc)) = route.style_policy
        && !policy.allows_stylesheet(doc, &hit.final_url)
    {
        return Some(refused(
            &hit.final_url,
            "refused by the page's style-src".into(),
        ));
    }
    if let Some((policy, doc)) = route.worker_policy
        && !policy.allows_worker(doc, &hit.final_url)
    {
        return Some(refused(
            &hit.final_url,
            "refused by the page's worker-src".into(),
        ));
    }
    if let Some((policy, doc)) = route.frame_policy
        && !policy.allows_frame(doc, &hit.final_url)
    {
        return Some(refused(
            &hit.final_url,
            "refused by the page's frame-src".into(),
        ));
    }
    if let Some((policy, doc)) = route.form_policy
        && !policy.allows_form_action(doc, &hit.final_url)
    {
        // The variant the shell reads as a form refusal (like the hop loop's), so the page on
        // screen stays instead of a generic error page.
        return Some(NetError::Refused {
            url: hit.final_url.clone(),
            reason: "refused by the page's form-action".to_owned(),
        });
    }
    None
}

/// [`send`], where `retry` says whether a 304 that has lost its stored entry may be asked again.
#[allow(clippy::too_many_arguments)]
fn send_once(
    agent: &ureq::Agent,
    url: &str,
    limit: usize,
    shape: Shape<'_>,
    cache: Option<bool>,
    accept: &str,
    route: Route<'_>,
    retry: bool,
) -> Result<Raw, NetError> {
    let started = match send_start(agent, url, shape, cache, accept, route, None)? {
        Start::Cached(hit) => return cached_response(hit, url, limit),
        Start::Live(started) => started,
    };
    if let Some(key) = &started.key
        && started.validators.is_some()
        && started.status == 304
    {
        if let Some(hit) = cache::revalidated(key, &cache_meta(started.resp.headers())) {
            // The revalidated copy is judged like the fresh one: its bytes belong to the URL it came
            // from, and no hop of this request went there.
            if let Some(err) = cached_copy_refusal(&hit, route) {
                return Err(err);
            }
            return cached_response(hit, url, limit);
        }
        // P2-13: the entry went (evicted, or replaced by a `no-store` answer) between the lookup and this
        // 304, so there is no body to serve. Ask once more; the lookup now misses, so the request is
        // unconditional. If another thread stored an entry in between and the answer is 304 again, the
        // flag is spent and the response goes on as it came, instead of asking for ever.
        if retry {
            return send_once(agent, url, limit, shape, cache, accept, route, false);
        }
    }

    let meta = started
        .key
        .as_ref()
        .map(|_| cache_meta(started.resp.headers()));
    let body = started.resp.into_body();
    // ureq keeps any quotes around the label (`charset="utf-8"`); encoding_rs would reject them.
    let charset = body
        .charset()
        .map(|label| label.trim_matches(['"', '\'']).to_owned());
    let bytes = read_body(url, limit, body)?;
    // RFC 9111: a cacheable 200 replaces the stored copy, and anything else drops it.
    if let Some(key) = &started.key {
        // R5: a stored response belongs to the URL it was fetched from, and this one came from a
        // later hop — another site's body, fetched with that site's cookies and validators — while
        // `key` is the URL that redirected here. Filed there, a second load of that URL is answered
        // from the other site without asking this origin at all (fresh) or revalidated against the
        // other site's `ETag` (stale). So a redirected response is never stored, and a direct entry
        // this URL used to have is dropped: it no longer answers for itself.
        match (&meta, started.status) {
            (Some(meta), 200) if started.redirects == 0 && cache::storable(meta, bytes.len()) => {
                let hit = cache::Hit {
                    bytes: Arc::new(bytes.clone()),
                    charset: charset.clone(),
                    final_url: started.final_url.clone(),
                    content_type: started.content_type.clone(),
                    content_disposition: started.content_disposition.clone(),
                    csp: started.csp.clone(),
                    referrer_policy: started.referrer_policy,
                    last_modified: started.last_modified.clone(),
                };
                cache::store(key.clone(), hit, meta);
            }
            _ => cache::remove(key),
        }
    }
    if started.was_post {
        // An unsafe method makes the cached copies of its URL untrustworthy (RFC 9111 4.4).
        cache::invalidate(url);
    }
    Ok(Raw {
        status: started.status,
        headers: started.headers,
        body: Loaded {
            bytes,
            charset,
            content_type: started.content_type,
            content_disposition: started.content_disposition,
            last_modified: started.last_modified,
            csp: started.csp,
            referrer_policy: started.referrer_policy,
            refresh: started.refresh,
        },
        final_url: started.final_url,
        redirects: started.redirects,
    })
}

/// One hop: the request for `url`, GET or POST, with the caller's headers, `Accept` and any conditional
/// validators. The status is not raised (`http_status_as_error(false)`), so a redirect or a `304` comes
/// back as a response, not an error.
fn request(
    agent: &ureq::Agent,
    url: &str,
    shape: &Shape<'_>,
    accept: &str,
    validators: Option<&(Option<String>, Option<String>)>,
    referer: Option<&str>,
    save: Option<Duration>,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let result = match shape.post {
        None => {
            let mut request =
                with_common_headers(with_headers(agent.get(url), shape.hop_headers()), accept);
            if let Some(referer) = referer {
                request = request.header("Referer", referer);
            }
            if let Some((etag, last_modified)) = validators {
                if let Some(etag) = etag {
                    request = request.header("If-None-Match", etag.as_str());
                }
                if let Some(last_modified) = last_modified {
                    request = request.header("If-Modified-Since", last_modified.as_str());
                }
            }
            // See “Validate cookies on every redirect hop”: send must see each response.
            let config = request
                .config()
                .max_redirects(0)
                .http_status_as_error(false);
            // A request whose body may be streamed to a file runs under the download budget instead: the
            // agent's `timeout_global` would cut a 256 MiB file at about 8 MiB/s, so it is cleared for
            // this request and a total body budget takes its place. Only the body gets that budget: the
            // header phases keep the agent's own global (or the 30 s policy), or a server that accepts
            // and never answers holds the load and its worker thread for ever.
            let config = match save {
                Some(body) => {
                    let pre_body = agent.config().timeouts().global.unwrap_or(TOTAL_TIMEOUT);
                    config
                        .timeout_global(None)
                        .timeout_resolve(Some(pre_body))
                        .timeout_send_request(Some(pre_body))
                        .timeout_recv_response(Some(pre_body))
                        .timeout_recv_body(Some(body))
                }
                None => config,
            };
            config.build().call()
        }
        Some((content_type, body)) => {
            let request = with_common_headers(
                with_headers(
                    agent.post(url).content_type(content_type),
                    shape.hop_headers(),
                ),
                accept,
            );
            let request = match referer {
                Some(referer) => request.header("Referer", referer),
                None => request,
            };
            request
                .config()
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .send(body)
        }
    };
    if result.is_ok() {
        // One response is one request that reached the server; a connection that never answered
        // sent nothing, so it is not counted.
        NET_REQUESTS.fetch_add(1, Ordering::Relaxed);
    }
    result
}

/// The `Location` of a redirect response, or `None` when it is not one. Only the statuses a browser
/// follows are followed (`304 Not Modified` is not a redirect).
fn redirect_target(resp: &ureq::http::Response<ureq::Body>) -> Option<String> {
    if !matches!(resp.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return None;
    }
    resp.headers()
        .get(ureq::http::header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// `location` (absolute, or relative as RFC 3986 allows) resolved against the URL that answered it.
fn resolve_location(base: &str, location: &str) -> Option<String> {
    blitz_traits::net::Url::parse(base)
        .ok()?
        .join(location)
        .ok()
        .map(String::from)
}

/// One page `fetch()` request: the method, the request headers the page named, and an optional body.
pub struct PageRequest<'a> {
    pub url: &'a str,
    /// `GET` or `POST`; anything else is refused before anything is sent.
    pub method: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    /// `Some((content type, body))` for a POST with a body. A GET with one is refused.
    pub body: Option<(&'a str, &'a [u8])>,
    /// The page's `Referrer-Policy`: what the request and its preflight may say about the page.
    pub referrer_policy: ReferrerPolicy,
}

/// What a page's `fetch()` got back: the status and headers of the response, and its body with the
/// charset label [`decode`] should use. A non-2xx status is a response here, not an error: the page's
/// `Response` reports it through `status` and `ok` (and keeps its headers and body, which a raised
/// error would lose).
#[derive(Debug)]
pub struct PageResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub charset: Option<String>,
    pub final_url: String,
    pub redirected: bool,
}

/// `fetch()` for the page at `doc_url`: the agent for that page's site (so the same cookies as the
/// document, D30), the same timeouts and body cap as [`load`], and the response whatever its status.
pub fn fetch_page(doc_url: &str, request: PageRequest<'_>) -> Result<PageResponse, NetError> {
    page_request(doc_url, request, Route::for_fetch(doc_url))
}

/// [`fetch_page`] for a worker's script: the same page-origin rule on every hop, and every hop judged
/// by the page's `worker-src` (falling back to `child-src`, then `default-src`) before it is asked, so
/// a redirect cannot carry the worker to a URL the policy refuses.
pub fn fetch_worker(
    doc_url: &str,
    request: PageRequest<'_>,
    policy: &ScriptPolicy,
) -> Result<PageResponse, NetError> {
    page_request(doc_url, request, Route::for_worker(doc_url, policy))
}

/// [`fetch_page`] for a page's `fetch()` with `credentials: "omit"`: the same request, judged the same
/// way on every hop, with a fresh cookie-less agent, so the site's cookies are not sent and none the
/// response sets is kept.
pub fn fetch_page_without_credentials(
    doc_url: &str,
    request: PageRequest<'_>,
) -> Result<PageResponse, NetError> {
    page_request(
        doc_url,
        request,
        Route {
            jar: Jar::Credentialless(doc_url),
            ..Route::for_fetch(doc_url)
        },
    )
}

fn page_request(
    doc_url: &str,
    request: PageRequest<'_>,
    route: Route<'_>,
) -> Result<PageResponse, NetError> {
    let shape = match request.method {
        "GET" if request.body.is_none() => Shape::get(),
        "POST" => match request.body {
            Some((content_type, body)) => Shape::post(content_type, body),
            // A bodyless POST still is a POST: no body bytes, and nothing guessed about them.
            None => Shape::post("", &[]),
        },
        "GET" => {
            return Err(NetError::Io {
                path: request.url.to_owned(),
                source: std::io::Error::other("a GET fetch cannot carry a body"),
            });
        }
        other => {
            return Err(NetError::Io {
                path: request.url.to_owned(),
                source: std::io::Error::other(format!("fetch method {other} is not supported yet")),
            });
        }
    };
    // S5: a page's own `fetch()` is a sub-resource request too, so the mixed-content rule (and
    // every other per-hop rule) is enforced by `send` with the document it is made for (D73).
    // A page's own `accept` header wins over ours, and is sent once: it is handed to `send` as the
    // request's `Accept` and kept out of the per-request headers. Without one, the spec's `*/*` is
    // what a `fetch()` sends (D52's per-caller `Accept`).
    let named_accept = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("accept"));
    let accept = named_accept.map_or(Accept::Any.value(), |(_, value)| *value);
    // A POST names the document's origin on the wire, as a browser's does; a GET names it nowhere.
    // The page cannot set it itself — `origin` is a forbidden header — so this is the only source.
    let origin = if shape.post.is_some() {
        site::origin(doc_url)
    } else {
        None
    };
    let mut headers: Vec<(&str, &str)> = request
        .headers
        .iter()
        .copied()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("accept"))
        .collect();
    if let Some(origin) = &origin {
        headers.push(("origin", origin.as_str()));
    }
    let route = Route {
        referrer_policy: request.referrer_policy,
        ..route
    };
    // `None`: the HTTP cache (D40) keeps no status or headers, so a page's `fetch()` goes to the network
    // rather than be handed a body with nothing to report about it.
    send(
        agent(),
        request.url,
        MAX_BODY_BYTES,
        shape.headers(&headers),
        None,
        accept,
        route,
    )
    .map(|raw| PageResponse {
        status: raw.status,
        headers: raw.headers,
        body: raw.body.bytes,
        charset: raw.body.charset,
        final_url: raw.final_url,
        redirected: raw.redirects > 0,
    })
}

/// The response headers a cross-origin page may always read (Fetch's CORS-safelisted response header
/// names); any other needs the server's `Access-Control-Expose-Headers`.
const CORS_SAFE_RESPONSE_HEADERS: [&str; 7] = [
    "cache-control",
    "content-language",
    "content-length",
    "content-type",
    "expires",
    "last-modified",
    "pragma",
];

/// Whether a request header may go cross-origin without a preflight (Fetch's CORS-safelisted request
/// headers): `accept`, `accept-language` and `content-language` with any value a page may send, and a
/// `content-type` that is a form, multipart or plain-text type.
fn cors_safelisted(name: &str, value: &str) -> bool {
    match name.to_ascii_lowercase().as_str() {
        "accept" | "accept-language" | "content-language" => value.len() <= 128,
        "content-type" => {
            let essence = value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            matches!(
                essence.as_str(),
                "application/x-www-form-urlencoded" | "multipart/form-data" | "text/plain"
            )
        }
        _ => false,
    }
}

/// Whether a response's `Access-Control-Allow-Origin` lets the page at `origin` read it: `*`, or that
/// origin exactly. No credentials are ever sent cross-origin here, so `*` is enough.
fn cors_allows(headers: &[(String, String)], origin: &str) -> bool {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("access-control-allow-origin"))
        .is_some_and(|(_, value)| {
            let value = value.trim();
            value == "*" || value == origin
        })
}

/// The comma-separated tokens of every `name` header, trimmed.
fn header_tokens(headers: &[(String, String)], name: &str) -> Vec<String> {
    headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        .flat_map(|(_, v)| {
            v.split(',')
                .map(|t| t.trim().to_owned())
                .collect::<Vec<_>>()
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// A page's request to another origin (CORS). It carries the page's `Origin` and no cookies on
/// any hop; one that is not a simple request is preflighted with `OPTIONS` first, and goes only when
/// the server allows its method and headers; the response is handed back only when its
/// `Access-Control-Allow-Origin` allows the page, and then with only the headers a cross-origin page
/// may read. A public page may not reach this machine or the local network, by the host or by what it
/// resolves to. The method is `GET` or `POST`, as for [`fetch_page`].
pub fn fetch_cors(doc_url: &str, request: PageRequest<'_>) -> Result<PageResponse, NetError> {
    let url = request.url;
    let origin = site::origin(doc_url).unwrap_or_else(|| "null".to_owned());
    if let Some(why) = mixed_content_refusal(Some(doc_url), url) {
        return Err(refused(url, why));
    }
    if let Some(why) = site::private_network_refusal(doc_url, url) {
        return Err(refused(url, why));
    }
    let shape = match (request.method, request.body) {
        ("GET", None) => Shape::get(),
        ("POST", Some((content_type, body))) => Shape::post(content_type, body),
        ("POST", None) => Shape::post("", &[]),
        ("GET", Some(_)) => return Err(refused(url, "a GET fetch cannot carry a body".into())),
        (other, _) => {
            return Err(refused(
                url,
                format!("fetch method {other} is not supported yet"),
            ));
        }
    };
    // What would need a preflight: a request header outside the safelist, and a POST body's own type.
    let mut unsafe_names: Vec<String> = request
        .headers
        .iter()
        .filter(|(name, value)| !cors_safelisted(name, value))
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect();
    if let Some((content_type, _)) = request.body
        && !content_type.is_empty()
        && !cors_safelisted("content-type", content_type)
    {
        unsafe_names.push("content-type".to_owned());
    }
    unsafe_names.sort();
    unsafe_names.dedup();
    if !unsafe_names.is_empty() {
        cors_preflight(doc_url, &origin, &request, &unsafe_names)?;
    }
    let named_accept = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("accept"));
    let accept = named_accept.map_or(Accept::Any.value(), |(_, value)| *value);
    let mut headers: Vec<(&str, &str)> = request
        .headers
        .iter()
        .copied()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("accept"))
        .collect();
    headers.push(("origin", origin.as_str()));
    let raw = send(
        agent(),
        url,
        MAX_BODY_BYTES,
        shape.headers(&headers),
        None,
        accept,
        Route {
            referrer_policy: request.referrer_policy,
            ..Route::for_cors(doc_url)
        },
    )?;
    // A redirect to yet another origin taints the request's origin to `null` (Fetch), so the answer
    // there must allow `*` or `null`.
    let tainted = raw.redirects > 0 && site::origin(&raw.final_url) != site::origin(url);
    let allowed_as = if tainted { "null" } else { origin.as_str() };
    if !cors_allows(&raw.headers, allowed_as) {
        return Err(refused(
            url,
            "the response does not allow this page's origin (CORS)".to_owned(),
        ));
    }
    let exposed: Vec<String> = header_tokens(&raw.headers, "access-control-expose-headers")
        .into_iter()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let any = exposed.iter().any(|t| t == "*");
    let headers = raw
        .headers
        .into_iter()
        .filter(|(name, _)| {
            let name = name.to_ascii_lowercase();
            name != "set-cookie"
                && name != "set-cookie2"
                && (any
                    || CORS_SAFE_RESPONSE_HEADERS.contains(&name.as_str())
                    || exposed.contains(&name))
        })
        .collect();
    Ok(PageResponse {
        status: raw.status,
        headers,
        body: raw.body.bytes,
        charset: raw.body.charset,
        final_url: raw.final_url,
        redirected: raw.redirects > 0,
    })
}

/// The `OPTIONS` preflight of a cross-origin request: no cookies, no redirects (a preflight that
/// redirects fails, as Fetch says), and it passes only when the response is a 2xx whose
/// `Access-Control-Allow-Origin` allows the page, whose `Access-Control-Allow-Methods` names the method
/// (a `GET` or `POST` needs no mention), and whose `Access-Control-Allow-Headers` names every header
/// in `names` (or `*`).
fn cors_preflight(
    doc_url: &str,
    origin: &str,
    request: &PageRequest<'_>,
    names: &[String],
) -> Result<(), NetError> {
    let (url, method) = (request.url, request.method);
    let upgraded = hsts::upgrade(url);
    let target = upgraded.as_deref().unwrap_or(url);
    if let Some(why) = mixed_content_refusal(Some(doc_url), target) {
        return Err(refused(url, why));
    }
    let agent = cross_origin_agent(doc_url);
    let mut builder = agent
        .options(target)
        .header("origin", origin)
        .header("access-control-request-method", method);
    if let Some(referer) = referer_for(Some(doc_url), target, request.referrer_policy) {
        builder = builder.header("referer", referer);
    }
    if !names.is_empty() {
        builder = builder.header("access-control-request-headers", names.join(","));
    }
    let response = builder
        .call()
        .map_err(|e| refused(url, format!("CORS preflight failed: {e}")))?;
    let status = response.status().as_u16();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter_map(|(n, v)| Some((n.as_str().to_owned(), v.to_str().ok()?.to_owned())))
        .collect();
    let refuse = |why: &str| Err(refused(url, format!("CORS preflight refused: {why}")));
    if !(200..300).contains(&status) {
        return refuse(&format!("status {status}"));
    }
    if !cors_allows(&headers, origin) {
        return refuse("the origin is not allowed");
    }
    let methods = header_tokens(&headers, "access-control-allow-methods");
    if !matches!(method, "GET" | "POST" | "HEAD")
        && !methods.iter().any(|m| m == "*" || m == method)
    {
        return refuse(&format!("the method {method} is not allowed"));
    }
    let allowed: Vec<String> = header_tokens(&headers, "access-control-allow-headers")
        .into_iter()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let wildcard = allowed.iter().any(|t| t == "*");
    if let Some(missing) = names.iter().find(|n| !wildcard && !allowed.contains(n)) {
        return refuse(&format!("the header {missing} is not allowed"));
    }
    Ok(())
}

/// One request's shape: the method with its body, and any request headers of its own (`fetch()` is the
/// only caller that sets any).
#[derive(Clone, Copy)]
struct Shape<'a> {
    /// `Some((content type, body))` makes it a POST; `None` a GET.
    post: Option<(&'a str, &'a [u8])>,
    headers: &'a [(&'a str, &'a str)],
    /// Set by [`Shape::redirect`] when a POST fell to a GET: the `Origin` header belonged to the POST,
    /// and a GET carries none.
    downgraded: bool,
    /// Set once a redirect hop left the origin the request started on: Fetch makes the request's
    /// origin opaque there, so a POST that keeps its method sends `Origin: null` rather than the
    /// document's own origin.
    tainted: bool,
}

impl<'a> Shape<'a> {
    /// A GET with no request headers of its own.
    fn get() -> Self {
        Self {
            post: None,
            headers: &[],
            downgraded: false,
            tainted: false,
        }
    }

    /// A POST of `body`, declared as `content_type`.
    fn post(content_type: &'a str, body: &'a [u8]) -> Self {
        Self {
            post: Some((content_type, body)),
            headers: &[],
            downgraded: false,
            tainted: false,
        }
    }

    /// The same request with `headers` added. A name the caller repeats (`accept`, say) is sent as the
    /// caller gave it, once.
    fn headers(self, headers: &'a [(&'a str, &'a str)]) -> Self {
        Self { headers, ..self }
    }

    /// The headers this hop sends: a POST a redirect turned into a GET keeps no `Origin`, because Fetch
    /// names the origin only on a method that is not a GET; a POST that followed a redirect off the
    /// origin it started on names `null`, the opaque origin Fetch gives it there.
    fn hop_headers(&self) -> impl Iterator<Item = (&'a str, &'a str)> {
        let (downgraded, tainted) = (self.downgraded, self.tainted);
        self.headers
            .iter()
            .copied()
            .filter_map(move |(name, value)| {
                if !name.eq_ignore_ascii_case("origin") {
                    return Some((name, value));
                }
                if downgraded {
                    return None;
                }
                Some((name, if tainted { "null" } else { value }))
            })
    }

    /// The request after a redirect response (D73): `303`, and a POST answered by a `301`/`302`,
    /// become a GET with no body, as browsers do; `307`/`308` keep the method and body. A GET stays a
    /// GET either way.
    fn redirect(self, status: u16) -> Self {
        match status {
            301..=303 if self.post.is_some() => Self {
                post: None,
                downgraded: true,
                ..self
            },
            _ => self,
        }
    }

    /// The request after a hop that left its origin: the taint never lifts, so a later hop back onto
    /// the original origin is still made from an opaque one (Fetch does not restore it).
    fn left_origin(self, crossed: bool) -> Self {
        Self {
            tainted: self.tainted || crossed,
            ..self
        }
    }
}

/// A response as the wire gave it, status and headers of a non-2xx included.
struct Raw {
    status: u16,
    headers: Vec<(String, String)>,
    body: Loaded,
    final_url: String,
    redirects: usize,
}

impl Raw {
    /// The contract [`load`] and [`fetch`] keep (R4): a non-2xx status is an error naming the URL, not a
    /// page, and its body is dropped with it.
    fn success(self, url: &str) -> Result<(Loaded, String), NetError> {
        if !(200..=299).contains(&self.status) {
            return Err(NetError::Status {
                url: url.to_owned(),
                status: self.status,
            });
        }
        Ok((self.body, self.final_url))
    }
}

/// Sets `headers` on `request`, whichever body state it is in (a GET and a POST are different ureq
/// builder types, so this has to be generic over that state).
fn with_headers<'a, B>(
    request: ureq::RequestBuilder<B>,
    headers: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> ureq::RequestBuilder<B> {
    headers.into_iter().fold(request, |request, (name, value)| {
        request.header(name, value)
    })
}

/// Reads `path` whole, at most [`MAX_BODY_BYTES`]. The error names the path.
pub fn read_file(path: &str) -> Result<Vec<u8>, NetError> {
    read_file_limited(path, MAX_BODY_BYTES)
}

/// Open `path` read-only without waiting on a FIFO: `O_NONBLOCK` makes the open of a pipe return at
/// once, so a local process that swaps one in after [`read_file`]'s metadata check cannot hold the
/// reader's thread for a writer that never comes. The caller checks the opened file's own metadata.
/// A symlink at the final component is followed, because a typed `file:` URL names whatever the user
/// chose; [`open_no_follow`] is the loader's open, which refuses one.
#[cfg(unix)]
pub fn open_nonblocking(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use rustix::fs::{Mode, OFlags, open};
    open(path, OFlags::RDONLY | OFlags::NONBLOCK, Mode::empty())
        .map(std::fs::File::from)
        .map_err(std::io::Error::from)
}

#[cfg(not(unix))]
pub fn open_nonblocking(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// Open `path` read-only for the module loader: `O_NOFOLLOW` refuses a symlink at the final component
/// — the loader's folder check judged a real path, and a link swapped in since must not carry the read
/// elsewhere — and `O_NONBLOCK` keeps a FIFO from blocking the open. The opened file's own metadata is
/// the caller's check. Only the last component is covered: a directory swapped in the middle of the
/// path is still followed, and the folder check's canonicalize is the only guard there.
#[cfg(unix)]
pub fn open_no_follow(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use rustix::fs::{Mode, OFlags, open};
    open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )
    .map(std::fs::File::from)
    .map_err(std::io::Error::from)
}

#[cfg(not(unix))]
pub fn open_no_follow(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// Reads a regular file of at most `limit` bytes. Anything else (a directory, FIFO, `/dev/zero`,
/// `/proc` entry that reports size 0) is refused: `metadata.is_file()` is checked before opening, and
/// the open is non-blocking ([`open_nonblocking`]) so a FIFO swapped in after that check cannot block
/// it; the read itself stops at `limit + 1` bytes so the cap holds for files whose reported size lies.
fn read_file_limited(path: &str, limit: usize) -> Result<Vec<u8>, NetError> {
    use std::io::Read;
    let io = |source| NetError::Io {
        path: path.to_owned(),
        source,
    };
    let not_regular = || io(std::io::Error::other("not a regular file"));
    if !std::fs::metadata(path).map_err(io)?.is_file() {
        return Err(not_regular());
    }
    let file = open_nonblocking(std::path::Path::new(path)).map_err(io)?;
    if !file.metadata().map_err(io)?.is_file() {
        return Err(not_regular());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() > limit {
        return Err(NetError::BodyTooLarge {
            url: path.to_owned(),
            limit,
        });
    }
    Ok(bytes)
}

/// URL schemes are case-insensitive, so `HTTP://` is a URL too, not a file name.
fn is_url(target: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        target
            .get(..scheme.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(scheme))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    /// The address a public page's cross-origin request connects to is the one that is judged: a
    /// name that passed the check and then resolves to this machine (DNS rebinding) reaches nothing.
    #[test]
    fn a_public_pages_cross_origin_agent_connects_to_no_local_address() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let hits = std::sync::Arc::new(AtomicUsize::new(0));
        let seen = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                seen.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
        });
        let got = super::cross_origin_agent("http://example.com/")
            .get(&url)
            .call();
        assert!(got.is_err(), "a public page's request reached this machine");
        assert_eq!(hits.load(Ordering::SeqCst), 0, "it connected");
        // A page on this machine may still reach it.
        let got = super::cross_origin_agent("http://localhost/")
            .get(&url)
            .call();
        assert!(got.is_ok(), "{got:?}");
    }
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Instant;

    use super::*;

    /// A loopback server that answers every request with an empty 200 and counts the connections it
    /// took, so a test can say a request never reached it.
    fn counting_server() -> (u16, Arc<std::sync::atomic::AtomicUsize>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let seen = hits.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                seen.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }
        });
        (port, hits)
    }

    /// A loopback server that keeps each connection open and answers every request on it with an
    /// empty 200, counting connections, so a test can tell a
    /// reused connection from a new one.
    fn counting_server_keeping_alive() -> (u16, Arc<std::sync::atomic::AtomicUsize>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let seen = hits.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                seen.fetch_add(1, Ordering::SeqCst);
                thread::spawn(move || {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 2048];
                    loop {
                        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            match stream.read(&mut chunk) {
                                Ok(0) | Err(_) => return,
                                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                            }
                        }
                        let end = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                        buf.drain(..end);
                        if stream
                            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                            .is_err()
                        {
                            return;
                        }
                    }
                });
            }
        });
        (port, hits)
    }

    /// DNS rebinding on a page's own host: the page came from a public address, its name now answers
    /// 127.0.0.1, and its same-site request (a script, an image, its own `fetch()`) must not reach
    /// this machine. The connection is judged at connect time, by the address actually dialled.
    #[test]
    fn a_public_pages_own_host_request_connects_to_no_local_address() {
        use std::sync::atomic::Ordering;
        let (port, hits) = counting_server();
        test_names::answer("rebind.example", "127.0.0.1".parse().unwrap());
        let doc = format!("http://rebind.example:{port}/");
        let script = format!("http://rebind.example:{port}/x.js");
        // Behind an HTTP proxy the proxy resolves the name, and it is the user's own: what this test
        // holds there is only that nothing reached the server. Without one it is the address check.
        let got = fetch_for(&doc, &script);
        assert!(
            got.is_err(),
            "a public page's own-host request reached this machine: {got:?}"
        );
        let page = fetch_page(
            &doc,
            PageRequest {
                url: &script,
                method: "GET",
                headers: &[],
                body: None,
                referrer_policy: Default::default(),
            },
        );
        assert!(
            !page.as_ref().is_ok_and(|r| r.status == 200),
            "a public page's fetch() reached this machine: {page:?}"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 0, "it connected");
        // The same name, typed by the user, is a top-level load and is not judged as a page's request:
        // the limit lasts only for the page's request, not for the thread.
        if ureq::Proxy::try_from_env().is_none() {
            assert_eq!(fetch(&script).unwrap(), b"ok");
        }
    }

    /// DNS rebinding through the connection pool: a load nobody judges (a URL the user typed) leaves
    /// a connection to 127.0.0.1 for the name in the shared agent's pool. ureq resolves the name again
    /// before it looks in the pool, so a name that answers a public address by then passes the lookup,
    /// and the page's own-host request must still not ride the pooled connection to this machine.
    #[test]
    fn a_public_pages_request_does_not_reuse_a_pooled_connection_to_a_local_address() {
        use std::sync::atomic::Ordering;
        if ureq::Proxy::try_from_env().is_some() {
            // Behind a proxy both requests go to the proxy, which resolves the name itself.
            return;
        }
        let (port, hits) = counting_server_keeping_alive();
        let page = format!("http://pooled.example:{port}/");
        // The page is a public one: its name was first loaded at a public address, as an
        // attacker's page is before it rebinds its name. A name only ever seen on this machine is a
        // LAN page, whose own-host requests may ride its pooled connection. (255.255.255.255 is
        // public to the check, and a connection to it fails at once.)
        test_names::answer("pooled.example", "255.255.255.255".parse().unwrap());
        let _ = fetch(&page);
        test_names::answer("pooled.example", "127.0.0.1".parse().unwrap());
        assert_eq!(
            fetch(&page).unwrap(),
            b"ok",
            "the typed load reaches the server"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        // The name answers a public address again for the page's own lookup, so only the address the
        // pooled connection already has can tell where the request would go. (255.255.255.255 is not
        // a local address to the check, and a connection to it fails at once, so the test does not
        // wait out a connect timeout once the pooled connection is turned down.)
        test_names::answer("pooled.example", "255.255.255.255".parse().unwrap());
        let got = fetch_for(&page, &format!("http://pooled.example:{port}/secret"));
        assert!(
            got.is_err(),
            "the page's request reused the pooled connection: {got:?}"
        );
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "a second connection reached the server"
        );
    }

    /// A site on the local network opened by its name (`nas.example` answering 127.0.0.1, as
    /// `nas.local` or `intranet.corp.example` answer a LAN address) is a local page, not a public one:
    /// its requests to its own host load, so its scripts, styles and images are not refused.
    #[test]
    fn a_lan_site_opened_by_name_keeps_its_own_sub_resources() {
        if ureq::Proxy::try_from_env().is_some() {
            // Behind a proxy the proxy resolves the name; this test holds the address the page used.
            return;
        }
        let (port, _hits) = counting_server();
        test_names::answer("nas.example", "127.0.0.1".parse().unwrap());
        let page = format!("http://nas.example:{port}/");
        assert_eq!(fetch(&page).unwrap(), b"ok", "the top-level load failed");
        let got = fetch_for(&page, &format!("http://nas.example:{port}/app.js"));
        assert_eq!(
            got.as_deref().ok(),
            Some(&b"ok"[..]),
            "a LAN page's own script was refused: {got:?}"
        );
    }

    #[test]
    fn a_lan_site_linked_from_a_local_page_keeps_its_own_sub_resources() {
        use std::sync::atomic::Ordering;
        if ureq::Proxy::try_from_env().is_some() {
            // Behind a proxy the proxy resolves the name.
            return;
        }
        let (port, hits) = counting_server();
        test_names::answer("router.example", "127.0.0.1".parse().unwrap());
        let start = format!("http://127.0.0.1:{port}/start");
        let page = format!("http://router.example:{port}/page");
        let style = format!("http://router.example:{port}/style.css");

        load_document_from(Some(&start), &page).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(fetch_for(&page, &style).unwrap(), b"ok");
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    /// A host a page's sub-resource request found at a public address is a public page's host for
    /// good, as one a top-level load found there is: the attacker's bytes can sit under that host in
    /// the HTTP cache (or a pooled connection) and come back as a top-level document with no lookup,
    /// so a later top-level load that resolves local must not make that document's own-host
    /// requests unjudged.
    #[test]
    fn a_host_a_sub_resource_saw_public_stays_judged_after_a_local_top_level_load() {
        use std::sync::atomic::Ordering;
        if ureq::Proxy::try_from_env().is_some() {
            return;
        }
        let (port, hits) = counting_server();
        // The sub-resource lookup at a public address; its connect fails at once.
        test_names::answer("rebind3.example", "255.255.255.255".parse().unwrap());
        let _ = fetch_for(
            &format!("http://evil3.example:{port}/"),
            &format!("http://rebind3.example:{port}/app.html"),
        );
        test_names::answer("rebind3.example", "127.0.0.1".parse().unwrap());
        assert_eq!(
            fetch(&format!("http://rebind3.example:{port}/")).unwrap(),
            b"ok",
            "the rebound top-level load failed"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        let got = fetch_for(
            &format!("http://rebind3.example:{port}/"),
            &format!("http://rebind3.example:{port}/secret"),
        );
        assert!(
            got.is_err(),
            "a host a sub-resource saw public reached this machine for its page: {got:?}"
        );
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "the page's own-host request connected"
        );
    }

    /// A name first loaded at a public address stays a public page's name for good: rebinding it to
    /// 127.0.0.1 and opening it again at the top level (a page can `window.open` its own name) does
    /// not make the first page's own-host requests local, so they are still judged and refused.
    #[test]
    fn a_host_first_seen_public_stays_judged_after_a_local_top_level_load() {
        use std::sync::atomic::Ordering;
        if ureq::Proxy::try_from_env().is_some() {
            return;
        }
        let (port, hits) = counting_server();
        let page = format!("http://rebind2.example:{port}/");
        // 255.255.255.255 is a public address to the check, and a connection to it fails at once.
        test_names::answer("rebind2.example", "255.255.255.255".parse().unwrap());
        let _ = fetch(&page);
        test_names::answer("rebind2.example", "127.0.0.1".parse().unwrap());
        assert_eq!(
            fetch(&page).unwrap(),
            b"ok",
            "the rebound top-level load failed"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        let got = fetch_for(&page, &format!("http://rebind2.example:{port}/secret"));
        assert!(
            got.is_err(),
            "a name first seen public reached this machine for its page: {got:?}"
        );
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "the page's own-host request connected"
        );
    }

    /// A public page's cross-site sub-resource (an image or a script from another site) is a
    /// document request too, so it cannot name this machine by address either.
    #[test]
    fn a_public_pages_cross_site_sub_resource_connects_to_no_local_address() {
        use std::sync::atomic::Ordering;
        let (port, hits) = counting_server();
        let got = fetch_for(
            "http://example.com/",
            &format!("http://127.0.0.1:{port}/a.png"),
        );
        assert!(got.is_err(), "{got:?}");
        assert_eq!(hits.load(Ordering::SeqCst), 0, "it connected");
    }

    /// A page on this machine keeps reaching this machine, by name and by address.
    #[test]
    fn a_local_page_still_reaches_local_addresses() {
        let (port, _) = counting_server();
        let doc = format!("http://localhost:{port}/");
        assert_eq!(
            fetch_for(&doc, &format!("http://127.0.0.1:{port}/a")).unwrap(),
            b"ok"
        );
        assert_eq!(
            fetch_for(&doc, &format!("http://localhost:{port}/b")).unwrap(),
            b"ok"
        );
        let file = "file:///tmp/page.html";
        assert_eq!(
            fetch_for(file, &format!("http://127.0.0.1:{port}/c")).unwrap(),
            b"ok"
        );
    }

    /// The fetch policy: ten seconds to connect, thirty end to end, and a total that cannot be
    /// shorter than the connect (T13: nothing asserted the defaults before).
    #[test]
    fn the_shared_agent_is_built_with_the_policy_timeouts() {
        let (connect, total) = shared_timeouts();
        assert_eq!(connect, Duration::from_secs(10));
        assert_eq!(total, Duration::from_secs(30));
        assert!(total >= connect);
    }

    /// A top-level response whose body may be saved to a file streams under its own budget: the agent's
    /// `timeout_global` (30 s in production) cut every download slower than about 8 MiB/s, so the
    /// download request clears it and a total body budget takes its place. A body dribbled past a short
    /// global finishes there, the same body is cut without it, and a body that stops arriving ends.
    #[test]
    fn a_streamed_download_runs_without_the_agents_global_budget() {
        // Three chunks 400 ms apart: 1.2 s of body after the headers.
        let base = dribble_server(Duration::from_millis(400), 3, 3, Duration::ZERO);
        let url = format!("{base}/file.bin");
        // The page request's budget, short here instead of 30 s: the dribbled body is cut at 500 ms.
        let page = build_agent(Duration::from_secs(5), Duration::from_millis(500));
        assert!(
            stream_with(&page, &url, None).is_err(),
            "the agent's global budget must cut a body that outlives it"
        );
        assert_eq!(
            stream_with(&page, &url, Some(Duration::from_secs(5))).unwrap(),
            3 * CHUNK.len() as u64,
            "the download budget must let the same body finish"
        );
        // A body that stops arriving: two chunks promised, one sent, then the connection held open, so
        // only the body budget can end the read.
        let base = dribble_server(Duration::from_millis(100), 1, 2, Duration::from_secs(20));
        let url = format!("{base}/stall.bin");
        assert!(
            stream_with(&page, &url, Some(Duration::from_millis(600))).is_err(),
            "a body that stops arriving must end at the body budget"
        );
    }

    /// A saved request clears the agent's global budget so a 256 MiB body can finish; before this it
    /// also cleared every header-phase budget, so a server that accepted and never answered held the
    /// load (and its worker thread) for ever. The pre-body phases keep the agent's own budget.
    #[test]
    fn a_streamed_download_still_times_out_before_the_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/slow", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                thread::sleep(Duration::from_secs(20));
            }
        });
        let started = Instant::now();
        let page = build_agent(Duration::from_secs(5), Duration::from_millis(500));
        assert!(
            stream_with(&page, &url, Some(Duration::from_secs(5))).is_err(),
            "a server that never answers must not hold the stream"
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "the header phase ignored the agent's budget: {:?}",
            started.elapsed()
        );
    }

    /// One chunk of body the dribble server writes; its length is the `Content-Length` unit.
    const CHUNK: &[u8] = b"0123456789abcdef";

    /// A loopback server that answers every request with `announce` chunks promised in its
    /// `Content-Length` and `send` of them written `gap` apart, holding the connection open for `hold`
    /// after the last — a body that stops arriving, as a read sees it when `send` is short of
    /// `announce`. Serves until the test process ends.
    fn dribble_server(gap: Duration, send: usize, announce: usize, hold: Duration) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                // One thread per connection: a test that abandons one body must not stop the next
                // connection from being accepted, because the header phase now has its own budget.
                let (gap, send, announce, hold) = (gap, send, announce, hold);
                thread::spawn(move || {
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => raw.extend_from_slice(&buf[..n]),
                        }
                    }
                    let len = announce * CHUNK.len();
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
                    );
                    if stream.write_all(head.as_bytes()).is_err() {
                        return;
                    }
                    for _ in 0..send {
                        thread::sleep(gap);
                        if stream.write_all(CHUNK).is_err() {
                            break;
                        }
                    }
                    thread::sleep(hold);
                });
            }
        });
        base
    }

    /// Read `url` the way a top-level document is started, streaming its body: under `save`'s budget
    /// when the caller may save it (the download request), and the agent's own when it may not.
    fn stream_with(
        agent: &ureq::Agent,
        url: &str,
        save: Option<Duration>,
    ) -> Result<u64, StreamError> {
        let mut out = Vec::new();
        document_start(
            agent,
            None,
            None,
            url,
            MAX_DOWNLOAD_BYTES,
            None,
            true,
            save,
            ReferrerPolicy::default(),
            None,
        )
        .map_err(StreamError::Net)?
        .stream(&mut out, &AtomicBool::new(false))
    }

    /// The TLS client configuration is built once per (host, port) and reused, so rustls' resumption
    /// cache outlives one connection; a second host gets its own. A listener that accepts and hangs up
    /// is enough: the configuration is built before the handshake fails.
    #[test]
    fn one_tls_config_serves_every_connection_to_a_host() {
        let built = || TLS_CONFIGS.with(std::cell::Cell::get);
        let one = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = one.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in one.incoming() {
                drop(stream);
            }
        });
        let second = TcpListener::bind("127.0.0.2:0").unwrap();
        let other = second.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in second.incoming() {
                drop(stream);
            }
        });

        let before = built();
        let url = format!("https://127.0.0.1:{port}/");
        assert!(
            fetch_with_timeout(&url, Duration::from_secs(5)).is_err(),
            "a hung-up handshake is not a page"
        );
        assert!(fetch_with_timeout(&url, Duration::from_secs(5)).is_err());
        assert_eq!(
            built() - before,
            1,
            "two connections to one host built two configurations"
        );
        assert!(
            fetch_with_timeout(
                &format!("https://127.0.0.2:{other}/"),
                Duration::from_secs(5)
            )
            .is_err()
        );
        assert_eq!(
            built() - before,
            2,
            "a second host reused the first host's configuration"
        );
    }

    /// A certificate exception is not a session a later, verified connection may resume: the accepted
    /// host gets an uncached configuration with resumption disabled, and forgetting the exception's
    /// host drops any cached entry for it, so a MITM session cannot outlive the pin.
    #[test]
    fn an_accepted_certificate_gets_no_cached_session() {
        let agent = build_agent(Duration::from_secs(5), Duration::from_secs(5));
        let tls = agent.config().tls_config();
        let host = "accepted-config.invalid";
        let port = 8443;
        accept_certificate(host, port, &[7u8; 32]);
        let built = || TLS_CONFIGS.with(std::cell::Cell::get);
        let before = built();
        let one = client_config(host, port, tls).expect("a configuration");
        let two = client_config(host, port, tls).expect("a configuration");
        assert!(
            !Arc::ptr_eq(&one, &two) && built() - before >= 2,
            "an accepted certificate reused a cached configuration"
        );
        assert!(
            !config_cached(host, port),
            "an accepted certificate's configuration was cached"
        );

        // A verified host is cached, and forget drops its entry.
        let verified = "cached-config.invalid";
        let a = client_config(verified, 443, tls).expect("a configuration");
        let b = client_config(verified, 443, tls).expect("a configuration");
        assert!(
            Arc::ptr_eq(&a, &b),
            "a verified host built two configurations"
        );
        assert!(config_cached(verified, 443));
        forget_certificates_under(verified, false);
        assert!(
            !config_cached(verified, 443),
            "forget left the cached configuration behind"
        );
    }

    fn config_cached(host: &str, port: u16) -> bool {
        TLS_CONFIG_CACHE.get().is_some_and(|cache| {
            cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key(&(host.to_owned(), port))
        })
    }

    /// An agent that reaches its targets through `proxy`, so a test can name a host that only the
    /// proxy knows (`evil.co.uk`) without editing DNS or the process environment (S3).
    fn agent_via(proxy: &str) -> ureq::Agent {
        ureq::Agent::with_parts(
            ureq::Agent::config_builder()
                .proxy(Some(ureq::Proxy::new(proxy).unwrap()))
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .timeout_global(Some(TOTAL_TIMEOUT))
                .max_redirects(0)
                .http_status_as_error(false)
                .user_agent(USER_AGENT)
                .build(),
            ureq::unversioned::transport::DefaultConnector::default(),
            DnsResolver::default(),
        )
    }

    /// S3: a `Set-Cookie` whose `Domain` names a public suffix must not be stored, so a sibling
    /// site cannot receive it (cookie tossing: `evil.co.uk` -> `bank.co.uk`, and
    /// `attacker.github.io` -> `victim.github.io`). Written before the fix, it fails because
    /// ureq's jar has no public-suffix check.
    #[test]
    fn a_cookie_naming_a_public_suffix_is_not_sent_to_a_sibling_site() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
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
                let mut head = String::from_utf8_lossy(&raw).into_owned();
                if head.starts_with("CONNECT ") {
                    // ureq tunnels even plain HTTP through an HTTP proxy. Complete the tunnel,
                    // then read the request that follows on the same connection.
                    stream
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .ok();
                    raw.clear();
                    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => raw.extend_from_slice(&buf[..n]),
                        }
                    }
                    head = String::from_utf8_lossy(&raw).into_owned();
                }
                log.lock().unwrap().push(head.clone());
                let host = head
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("host:"))
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let target = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                let response = if target.starts_with("/set") {
                    let (name, domain) = if host.contains("co.uk") {
                        ("psl_co", "co.uk")
                    } else {
                        ("psl_gh", "github.io")
                    };
                    format!(
                        "HTTP/1.1 200 OK\r\nSet-Cookie: {name}=1; Domain={domain}; Path=/\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                    )
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into()
                };
                stream.write_all(response.as_bytes()).ok();
            }
        });

        let agent = agent_via(&proxy);
        for url in [
            "http://evil.co.uk/set",
            "http://bank.co.uk/me",
            "http://attacker.github.io/set",
            "http://victim.github.io/me",
        ] {
            send(
                &agent,
                url,
                MAX_BODY_BYTES,
                Shape::get(),
                None,
                Accept::Document.value(),
                Route::top(),
            )
            .unwrap();
        }
        let seen = seen.lock().unwrap();
        let head = |host: &str, path: &str| {
            seen.iter()
                .find(|h| {
                    h.to_ascii_lowercase().contains(&format!("host: {host}"))
                        && h.split_whitespace().nth(1) == Some(path)
                })
                .unwrap_or_else(|| panic!("the proxy never saw a request for {host}{path}"))
                .clone()
        };
        assert!(
            !head("bank.co.uk", "/me")
                .to_ascii_lowercase()
                .contains("psl_co="),
            "a cookie set for co.uk reached bank.co.uk"
        );
        assert!(
            !head("victim.github.io", "/me")
                .to_ascii_lowercase()
                .contains("psl_gh="),
            "a cookie set for github.io reached victim.github.io"
        );
    }

    #[test]
    fn the_psl_knows_shared_suffixes_but_not_registrable_domains() {
        assert!(is_public_suffix("co.uk"));
        assert!(is_public_suffix("github.io"));
        assert!(!is_public_suffix("bank.co.uk"));
        assert!(!is_public_suffix("victim.github.io"));
        assert!(!is_public_suffix("example.com"));
        assert!(!is_public_suffix(""));
    }

    #[test]
    fn cap_key_reads_the_stored_domain_path_and_name() {
        let (name, domain, path, named) =
            cap_key("sid=1; Domain=.Example.COM; Path=/app", "http://x/set").unwrap();
        assert_eq!(
            (name.as_str(), domain.as_str(), path.as_str(), named),
            ("sid", "example.com", "/app", true)
        );
        // No Path attribute: RFC 6265's default path from the request URL.
        let (_, _, path, _) = cap_key("sid=1; domain=example.com", "http://x/a/b/c").unwrap();
        assert_eq!(path, "/a/b");
        let (_, _, path, _) = cap_key("sid=1; domain=example.com", "http://x/a").unwrap();
        assert_eq!(path, "/");
        // A host-only cookie is filed under the request's own host, and says it named no domain.
        let (name, domain, path, named) = cap_key("sid=1", "http://x/set").unwrap();
        assert_eq!(
            (name.as_str(), domain.as_str(), path.as_str(), named),
            ("sid", "x", "/", false)
        );
        // The public-suffix rule may only touch a claimed `Domain`; a host-only cookie on a host that
        // happens to be a suffix is the site's own.
        assert!(claims_public_suffix(
            "sid=1; Domain=co.uk",
            "http://evil.co.uk/"
        ));
        assert!(!claims_public_suffix("sid=1", "http://co.uk/"));
    }

    /// 033ffbc review 2: the pre-request snapshot scanned every site's cookies and probed each cookie
    /// without a `Path` attribute against every path in the jar, so one hop cost jar × paths lookups
    /// while holding the jar lock. A near-cap jar on a real hostname: 150 cookies of this site with
    /// their own `Path`, 25 host-only ones filed under a default path this hop can carry, and 100
    /// other-site cookies with paths of their own. The oracle is the old scan; the snapshot must
    /// return the same cookies in the same order. Since fd56c7b it does probe this site's explicit
    /// paths — a pathless cookie filed under one of them is reachable by a response naming it — but
    /// never another site's, and that set is bounded by the per-site cap.
    #[test]
    fn a_hop_snapshot_does_not_probe_every_path_in_the_jar() {
        let agent = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let page: ureq::http::Uri = "https://a.b.example.com/shop/cart".parse().expect("a uri");
        {
            let mut jar = agent.cookie_jar_lock();
            for i in 0..150 {
                let raw = format!("p{i}=v; Path=/deep/{i}");
                let cookie = ureq::Cookie::parse(raw, &page).expect("a cookie");
                jar.insert(cookie, &page).expect("the jar takes it");
            }
            let setter: ureq::http::Uri =
                "https://a.b.example.com/shop/set".parse().expect("a uri");
            for i in 0..25 {
                let raw = format!("h{i}=v");
                let cookie = ureq::Cookie::parse(raw, &setter).expect("a cookie");
                jar.insert(cookie, &setter).expect("the jar takes it");
            }
            let elsewhere: ureq::http::Uri = "https://other.test/x".parse().expect("a uri");
            // Other sites' explicit paths are the cost this pass exists to avoid probing (fd56c7b
            // review): a hundred of them, so a regression to the whole jar is visible in the count.
            for i in 0..100 {
                let raw = format!("o{i}=v; Domain=other.test; Path=/other/{i}");
                let cookie = ureq::Cookie::parse(raw, &elsewhere).expect("a cookie");
                jar.insert(cookie, &elsewhere).expect("the jar takes it");
            }
        }
        assert!(
            agent.cookie_jar_lock().iter().count() >= 175,
            "the jar is near its cap"
        );

        let brute = snapshot_by_probing(&agent, "https://a.b.example.com/shop/cart");
        COOKIE_PROBES.with(|probes| probes.set(0));
        let base = hop_cookie_snapshot(&agent, "https://a.b.example.com/shop/cart", None);
        let base_probes = COOKIE_PROBES.with(std::cell::Cell::get);
        assert_eq!(
            base, brute,
            "the snapshot returned different cookies or a different order"
        );
        // This site's own explicit paths are probed (fd56c7b), so the ceiling is per site cookie, not
        // six; the 100 other-site paths above would take a whole-jar scan far past it.
        assert!(
            base_probes <= 200 * base.len(),
            "{base_probes} jar lookups for {} cookies",
            base.len()
        );

        // A host-only cookie of another site hides its domain in its string (ureq's `Cookie` exposes
        // no domain), so a hundred of them with explicit paths must cost only the confirming probe
        // per domain, not a probe of every one of their paths for this site's pathless cookies.
        {
            let mut jar = agent.cookie_jar_lock();
            let elsewhere: ureq::http::Uri = "https://other.test/x".parse().expect("a uri");
            for i in 0..100 {
                let raw = format!("n{i}=v; Path=/other-host-only/{i}");
                let cookie = ureq::Cookie::parse(raw, &elsewhere).expect("a cookie");
                jar.insert(cookie, &elsewhere).expect("the jar takes it");
            }
        }
        COOKIE_PROBES.with(|probes| probes.set(0));
        let snapshot = hop_cookie_snapshot(&agent, "https://a.b.example.com/shop/cart", None);
        let probes = COOKIE_PROBES.with(std::cell::Cell::get);
        assert_eq!(
            snapshot, brute,
            "another site's host-only cookies changed the snapshot"
        );
        // Two probes per domain for each added cookie: the confirming probe the path check needs and
        // the snapshot's own probe of that host-only cookie. Neither depends on the size of this
        // site's path list, which is what the old whole-jar scan multiplied.
        assert!(
            probes - base_probes <= 2 * parent_domains("a.b.example.com").len() * 100,
            "{probes} jar lookups after adding 100 other-site host-only cookies ({base_probes} before)"
        );
    }

    /// b98910f review: the pre-request snapshot walked every cookie in the jar on every hop. It must
    /// visit only the entries this host's response could replace — the keys filed under the host or
    /// one of its parent domains — not the other sites' cookies beside them.
    #[test]
    fn a_hop_snapshot_visits_only_this_hosts_cookies() {
        let agent = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let page: ureq::http::Uri = "https://a.b.example.com/shop/cart".parse().expect("a uri");
        {
            let mut jar = agent.cookie_jar_lock();
            let elsewhere: ureq::http::Uri = "https://other.test/x".parse().expect("a uri");
            for i in 0..200 {
                let raw = format!("o{i}=v; Path=/other/{i}");
                let cookie = ureq::Cookie::parse(raw, &elsewhere).expect("a cookie");
                jar.insert(cookie, &elsewhere).expect("the jar takes it");
            }
            jar.insert(
                ureq::Cookie::parse("mine=1; Path=/", &page).expect("a cookie"),
                &page,
            )
            .expect("the jar takes it");
            jar.insert(
                ureq::Cookie::parse("theirs=2; Path=/x; Domain=example.com", &page)
                    .expect("a cookie"),
                &page,
            )
            .expect("the jar takes it");
        }
        // The acceptance order a persistent jar keeps beside it, as `cap_cookies` records it: all 202
        // keys, of which only the two under this host's domains are reachable from its response.
        let order = Mutex::new(VecDeque::new());
        {
            let mut order = order.lock().unwrap();
            for i in 0..200 {
                order.push_back((
                    "other.test".to_owned(),
                    format!("o{i}"),
                    "other.test".to_owned(),
                    format!("/other/{i}"),
                ));
            }
            order.push_back((
                "example.com".to_owned(),
                "mine".to_owned(),
                "a.b.example.com".to_owned(),
                "/".to_owned(),
            ));
            order.push_back((
                "example.com".to_owned(),
                "theirs".to_owned(),
                "example.com".to_owned(),
                "/x".to_owned(),
            ));
        }
        JAR_ENTRIES_VISITED.with(|visited| visited.set(0));
        let mut got =
            hop_cookie_snapshot(&agent, "https://a.b.example.com/shop/cart", Some(&order));
        let visited = JAR_ENTRIES_VISITED.with(std::cell::Cell::get);
        assert_eq!(
            got.len(),
            2,
            "the snapshot missed this host's cookies: {got:?}"
        );
        assert!(
            visited <= 4,
            "{visited} jar entries visited for {} cookies",
            got.len()
        );
        let mut want = snapshot_by_probing(&agent, "https://a.b.example.com/shop/cart");
        got.sort();
        want.sort();
        assert_eq!(got, want, "the order walk returned different cookies");
    }

    /// The scanning algorithm this test replaced, kept as the oracle for what the snapshot returns.
    fn snapshot_by_probing(
        agent: &ureq::Agent,
        url: &str,
    ) -> Vec<((String, String, String), String)> {
        let Some(host) = host_of(url) else {
            return Vec::new();
        };
        let domains = parent_domains(&host);
        let jar = agent.cookie_jar_lock();
        let mut stored: Vec<(String, String, Option<String>)> = Vec::new();
        for cookie in jar.iter() {
            let raw = cookie.to_string();
            let Ok(parsed) = cookie::Cookie::parse(raw.as_str()) else {
                continue;
            };
            let name = parsed.name().to_owned();
            let path = parsed
                .path()
                .filter(|path| path.starts_with('/'))
                .map(str::to_owned);
            stored.push((raw, name, path));
        }
        let mut paths: Vec<String> = path_candidates(url);
        for (_, _, own) in &stored {
            if let Some(path) = own {
                paths.push(path.clone());
            }
        }
        paths.sort();
        paths.dedup();
        let mut snapshot = Vec::new();
        for (raw, name, own) in &stored {
            let candidates: &[String] = match own {
                Some(path) => std::slice::from_ref(path),
                None => &paths,
            };
            for domain in &domains {
                for path in candidates {
                    let hit = jar.get(domain, path, name);
                    if hit.map(|cookie| cookie.to_string()).as_deref() == Some(raw.as_str()) {
                        snapshot.push(((name.clone(), domain.clone(), path.clone()), raw.clone()));
                    }
                }
            }
        }
        snapshot
    }

    /// D176: the cap costs two walks over the acceptance order, not one per cookie. 3,000 `Set-Cookie`
    /// lines fit in ureq's 64 KiB header cap, so one response can name that many; the old code ran a
    /// retain per line and a full rescan per cookie it dropped, all holding the shared jar lock, so
    /// every first-party request waited behind it. The guard is the number of walks, not a wall clock.
    /// The same count rule covers the drop: building the order must not remove an entry by index,
    /// which shifted the tail once per dropped cookie.
    #[test]
    fn three_thousand_set_cookies_are_capped_in_two_passes() {
        let agent = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let url = "https://cap.test/page";
        let uri: ureq::http::Uri = url.parse().expect("a uri");
        {
            let mut jar = agent.cookie_jar_lock();
            for i in 0..3_000 {
                let raw = format!("c{i}=v; Path=/");
                let cookie = ureq::Cookie::parse(raw, &uri).expect("a cookie");
                jar.insert(cookie, &uri).expect("the jar takes it");
            }
        }
        let mut headers = ureq::http::HeaderMap::new();
        for i in 0..3_000 {
            headers.append(
                ureq::http::header::SET_COOKIE,
                format!("c{i}=v; Path=/").parse().expect("a header value"),
            );
        }

        ORDER_PASSES.with(|passes| passes.set(0));
        ORDER_REMOVES.with(|removes| removes.set(0));
        cap_cookies(&agent, &headers, url, None);
        let passes = ORDER_PASSES.with(std::cell::Cell::get);
        let removes = ORDER_REMOVES.with(std::cell::Cell::get);

        let jar = agent.cookie_jar_lock();
        let kept = jar.iter().count();
        let bytes: usize = jar.iter().map(|c| c.name().len() + c.value().len()).sum();
        assert_eq!(kept, MAX_COOKIES, "the jar kept {kept} cookies");
        assert!(
            bytes <= MAX_COOKIE_BYTES,
            "the jar holds {bytes} bytes of cookies"
        );
        assert!(passes <= 2, "the cap walked the order {passes} times");
        assert_eq!(
            removes, 0,
            "the cap removed {removes} entries by index under the jar lock"
        );
    }

    #[test]
    fn parent_domains_walks_up_to_the_tld_and_leaves_an_address_whole() {
        assert_eq!(
            parent_domains("x.example.com"),
            ["x.example.com", "example.com", "com"]
        );
        assert_eq!(parent_domains("localhost"), ["localhost"]);
        assert_eq!(parent_domains("127.0.0.1"), ["127.0.0.1"]);
    }

    #[test]
    fn restore_uri_files_a_cookie_under_its_stored_path() {
        // A path with no trailing slash is filed from its own directory, so RFC 6265's default path is
        // the path itself; `/` is filed from the root.
        let uri = restore_uri("example.com", "/app").unwrap();
        assert_eq!(uri.host(), Some("example.com"));
        assert_eq!(default_path(&uri.to_string()), "/app");
        let uri = restore_uri("127.0.0.1", "/").unwrap();
        assert_eq!(uri.host(), Some("127.0.0.1"));
        assert_eq!(default_path(&uri.to_string()), "/");
    }

    /// The `SameSite=None` carry may not widen a parent domain's host-only cookie: `hop_cookie_snapshot`
    /// probes `example.com`'s cookie for a request to `a.example.com`, and its raw text names no
    /// `Domain=` (cookie_store keeps the cookie as it was set), so parsing it against the destination's
    /// URL makes it host-only for `a.example.com` — sent to the subdomain, then filed there for good by
    /// `file_hop_cookies` (review of ae55e9c).
    #[test]
    fn a_carried_cookie_keeps_its_own_domain_and_is_not_filed_at_the_destination() {
        let shared = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let hop = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let url = "https://a.example.com/login";
        let uri: ureq::http::Uri = "https://example.com/".parse().expect("a uri");
        {
            let mut jar = shared.cookie_jar_lock();
            let cookie =
                ureq::Cookie::parse("sid=1; SameSite=None; Secure", &uri).expect("a cookie");
            jar.insert(cookie, &uri).expect("the jar takes it");
        }
        let snapshot = hop_cookie_snapshot(&shared, url, None);
        assert!(
            snapshot
                .iter()
                .any(|((name, domain, _), _)| name == "sid" && domain == "example.com"),
            "the snapshot must probe the parent domain: {snapshot:?}"
        );

        carry_same_site_none(&hop, &snapshot);
        file_hop_cookies(&shared, url, &ureq::http::HeaderMap::new());

        assert!(
            shared
                .cookie_jar_lock()
                .get("a.example.com", "/", "sid")
                .is_none(),
            "the shared jar took a host-only a.example.com copy of example.com's cookie"
        );
        assert!(
            shared
                .cookie_jar_lock()
                .get("example.com", "/", "sid")
                .is_some(),
            "the shared jar lost the cookie it already held"
        );
        assert!(
            hop.cookie_jar_lock()
                .get("a.example.com", "/", "sid")
                .is_none(),
            "the hop parsed example.com's host-only cookie as the destination's"
        );
    }

    /// A response's cookie is filed under its own key even when its text is exactly a carried
    /// cookie's: the subdomain's own host-only cookie is not the parent's, and the old exact-string
    /// skip dropped it (review of 048ecee, data loss).
    #[test]
    fn a_response_cookie_with_a_carried_cookies_text_is_still_filed_under_its_own_key() {
        let hop = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let into = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let url = "https://a.example.com/login";
        let carried_at = restore_uri("example.com", "/").expect("a uri");
        let destination: ureq::http::Uri = url.parse().expect("a uri");
        // The text the jar re-reads for the carried copy, which the copy back compares against.
        let raw = {
            let mut jar = hop.cookie_jar_lock();
            jar.insert(
                ureq::Cookie::parse("sid=1; SameSite=None", &carried_at).expect("a cookie"),
                &carried_at,
            )
            .expect("the jar takes it");
            jar.get("example.com", "/", "sid")
                .expect("the carried copy")
                .to_string()
        };
        {
            let mut jar = hop.cookie_jar_lock();
            // The response's own cookie, same text, host-only for the destination.
            jar.insert(
                ureq::Cookie::parse(raw.clone(), &destination).expect("a cookie"),
                &destination,
            )
            .expect("the jar takes it");
        }
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert(
            ureq::http::header::SET_COOKIE,
            raw.parse().expect("a header"),
        );

        file_hop_cookies(&into, url, &headers);

        assert!(
            into.cookie_jar_lock()
                .get("a.example.com", "/", "sid")
                .is_some(),
            "the response's own cookie was dropped with the carried copy"
        );
    }

    #[test]
    fn accept_follows_the_url_extension() {
        assert_eq!(
            accept_for_url("http://h/a.css").value(),
            "text/css,*/*;q=0.8"
        );
        assert_eq!(
            accept_for_url("http://h/a.PNG?v=2").value(),
            "image/*,*/*;q=0.8"
        );
        assert_eq!(
            accept_for_url("http://h/logo.webp#x").value(),
            "image/*,*/*;q=0.8"
        );
        assert_eq!(accept_for_url("http://h/app.js").value(), "*/*");
        assert_eq!(accept_for_url("http://h/a.bin").value(), "*/*");
        // A dot in the host is not an extension, and a bare path has none either.
        assert_eq!(accept_for_url("http://example.com/a").value(), "*/*");
        assert_eq!(accept_for_url("http://example.com").value(), "*/*");
    }

    #[test]
    fn the_user_agent_names_this_build() {
        assert_eq!(
            USER_AGENT,
            format!(
                "Mozilla/5.0 (X11; Linux x86_64) meowrust/{}",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    /// D170: an acceptance is for one certificate, so only that end-entity fingerprint is let through:
    /// a different certificate for the same server, or the same one on another port, is still refused.
    #[test]
    fn an_acceptance_covers_only_the_certificate_it_names() {
        let accepted = [0x11; 32];
        let other = [0x22; 32];
        accept_certificate("one-certificate.invalid", 8443, &accepted);
        assert!(certificate_accepted("one-certificate.invalid", 8443));
        assert!(pinned("one-certificate.invalid", 8443, &accepted));
        assert!(!pinned("one-certificate.invalid", 8443, &other));
        assert!(!pinned("one-certificate.invalid", 8444, &accepted));
    }

    /// The fingerprint an exception carries is the SHA-256 of the certificate's DER bytes, so the
    /// same certificate is recognised however the chain was written.
    #[test]
    fn a_fingerprint_is_the_sha256_of_the_der_bytes() {
        // SHA-256 of the empty input: a value no certificate has, so a wrong one is visible here.
        assert_eq!(
            fingerprint(&[]),
            [
                0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
                0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
                0x78, 0x52, 0xb8, 0x55,
            ]
        );
    }

    /// ffb41b2 review B1: the page picks the request path, and a path of sixty thousand slashes used to
    /// give `path_candidates` sixty thousand owned prefixes — about 1.8 GiB — before the jar was asked.
    /// The list is capped now, and a prefix is a slice of the one path string.
    #[test]
    fn path_candidates_is_bounded_for_a_hostile_path() {
        for url in [
            format!("http://x.test/{}", "/".repeat(60_000)),
            format!("http://x.test/{}", "a/".repeat(30_000)),
        ] {
            let paths = path_candidates(&url);
            assert!(
                paths.len() <= MAX_PATH_PROBES + 2,
                "{} prefixes for a {} byte path",
                paths.len(),
                url.len()
            );
            let bytes: usize = paths.iter().map(String::len).sum();
            assert!(bytes <= 64 * 1024, "{bytes} bytes of prefixes");
        }
        // A shallow path still names every directory above it, root first.
        assert_eq!(
            path_candidates("http://x.test/a/b/c"),
            vec!["/a/b/c", "/", "/a", "/a/b"]
        );
    }

    /// fd56c7b review: the hop snapshot probes a pathless cookie only under this request's own path
    /// candidates, but a response may replace such a cookie by naming the path it is filed under — and
    /// that path may be one another cookie of the same site states explicitly. Without it the snapshot
    /// misses the cookie, so `restore_clobbered_cookies` cannot put back a `Secure` value an http
    /// response overwrote.
    #[test]
    fn the_snapshot_sees_a_pathless_cookie_a_site_cookie_names_the_path_of() {
        let agent = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let set: ureq::http::Uri = "http://snapshot.example/a/set".parse().unwrap();
        {
            let mut jar = agent.cookie_jar_lock();
            // Pathless: filed under its setting URL's default path, /a (RFC 6265 5.1.4).
            jar.insert(ureq::Cookie::parse("a=1", &set).unwrap(), &set)
                .unwrap();
            // A second cookie of this site that names /a explicitly.
            jar.insert(ureq::Cookie::parse("b=1; Path=/a", &set).unwrap(), &set)
                .unwrap();
        }

        let snapshot = hop_cookie_snapshot(&agent, "http://snapshot.example/other", None);

        assert!(
            snapshot.iter().any(|((name, domain, path), _)| name == "a"
                && domain == "snapshot.example"
                && path == "/a"),
            "the pathless cookie filed at /a was not snapshotted: {:?}",
            snapshot.iter().map(|(key, _)| key).collect::<Vec<_>>()
        );
    }

    /// One row per kind of `connect-src` token. A list that names only tokens this build cannot
    /// match forbids every fetch: no source in it can match a URL, and a policy that allows anything
    /// says `*`. Only an absent directive allows it.
    #[test]
    fn a_connect_list_that_names_no_matching_source_refuses_every_target() {
        let document = "https://a.test/";
        let target = "https://a.test/x";
        let rows: &[(&str, bool)] = &[
            ("connect-src", false),
            ("connect-src 'none'", false),
            ("connect-src 'unsafe-inline'", false),
            ("connect-src 'nonce-x'", false),
            ("connect-src 'strict-dynamic'", false),
            ("connect-src 'report-sample'", false),
            ("default-src 'unsafe-inline'", false),
            ("connect-src https://a.test", true),
            ("connect-src *", true),
            ("connect-src https://b.test", false),
        ];
        for (header, allows) in rows {
            let policy = ScriptPolicy::parse(header);
            assert_eq!(policy.allows_connect(document, target), *allows, "{header}");
        }
    }

    /// A fresh cache hit is judged by the requesting page's `img-src` at the URL the copy came from,
    /// not only by mixed content. A redirected response is never stored (a copy belongs to the URL it
    /// was fetched from), so this holds the guard for a copy whose final URL the page refused while
    /// the named one was allowed.
    #[test]
    fn a_cached_image_whose_final_url_the_page_refuses_is_not_served() {
        let document = "http://127.0.0.77/";
        let url = "http://127.0.0.77/i.png";
        cache::store(
            cache::Key {
                site: site::partition_of(document),
                url: url.to_owned(),
                first_party: true,
            },
            cache::Hit {
                bytes: Arc::new(vec![1, 2, 3]),
                charset: None,
                final_url: "http://elsewhere.test/i.png".to_owned(),
                content_type: Some("image/png".to_owned()),
                content_disposition: None,
                csp: None,
                referrer_policy: ReferrerPolicy::default(),
                last_modified: None,
            },
            &cache::Meta {
                cache_control: "max-age=3600".to_owned(),
                ..cache::Meta::default()
            },
        );
        let policy = ScriptPolicy::parse("img-src 'self'");
        let Err(err) = send(
            &build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT),
            url,
            1024,
            Shape::get(),
            Some(true),
            "image/png",
            Route::for_image(document, &policy),
        ) else {
            panic!("a cached image from a refused URL was served");
        };
        assert!(err.to_string().contains("img-src"), "{err}");
    }

    /// The `304` that re-serves a stale copy is the other way the cache answers without a hop, and it
    /// is held to the same judgement: the page's `img-src` at the URL the copy came from.
    #[test]
    fn a_revalidated_image_whose_final_url_the_page_refuses_is_not_served() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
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
                let _ = stream.write_all(b"HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n");
            }
        });
        let document = format!("{base}/page");
        let url = format!("{base}/i.png");
        // Stale at once (`max-age=0`) with an `ETag`, so the next request revalidates and the answer
        // is the `304` above; the copy is filed under an allowed URL and carries another one's bytes.
        cache::store(
            cache::Key {
                site: site::partition_of(&document),
                url: url.clone(),
                first_party: true,
            },
            cache::Hit {
                bytes: Arc::new(vec![1, 2, 3]),
                charset: None,
                final_url: "http://elsewhere.test/i.png".to_owned(),
                content_type: Some("image/png".to_owned()),
                content_disposition: None,
                csp: None,
                referrer_policy: ReferrerPolicy::default(),
                last_modified: None,
            },
            &cache::Meta {
                cache_control: "max-age=0".to_owned(),
                etag: Some("\"v1\"".to_owned()),
                ..cache::Meta::default()
            },
        );
        let policy = ScriptPolicy::parse(&format!("img-src {base}"));
        let Err(err) = send(
            &build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT),
            &url,
            1024,
            Shape::get(),
            Some(true),
            "image/png",
            Route::for_image(&document, &policy),
        ) else {
            panic!("a revalidated image from a refused URL was served");
        };
        assert!(err.to_string().contains("img-src"), "{err}");
    }

    /// No token the previous parser turned into a source may parse to `None` now. For `script-src`,
    /// `style-src`, `img-src` and `form-action` a list of `None` tokens is fail-open, so a stricter host
    /// grammar would reopen what the old rule blocked — `script-src https://my_cdn.example.com` ran
    /// every script. `old_restricts` is that rule (`!host.is_empty() && (wildcard ||
    /// host.contains('.') || host == "localhost")`, whatever the host's characters), and `judgeable` is
    /// what `Source::parse` answers: a host the grammar rejects becomes `Nothing`, never `None`.
    #[test]
    fn a_token_the_old_rule_restricted_still_parses() {
        for (token, old_restricts, judgeable) in [
            // Keywords, schemes and hosts both grammars take.
            ("'none'", true, true),
            ("'self'", true, true),
            ("'unsafe-inline'", true, true),
            ("'strict-dynamic'", true, true),
            ("*", true, true),
            ("https:", true, true),
            ("'nonce-abc'", true, true),
            ("https://cdn.example.com", true, true),
            ("cdn.example.com", true, true),
            ("*.example.com", true, true),
            ("localhost", true, true),
            // Hosts with no dot and no `localhost`: unknown to the old rule, a host to the grammar.
            ("intranet", false, true),
            ("http://intranet:8080", false, true),
            // Hosts the old rule took and the grammar rejects: kept as a `Nothing` that matches no URL.
            ("https://my_cdn.example.com", true, true),
            ("example.com.", true, true),
            ("\"https://cdn.example.com\"", true, true),
            ("ex\u{e4}mple.com", true, true),
            ("*._cdn.example.com", true, true),
            // Unknown to both parsers.
            ("'report-sample'", false, false),
            ("/js/", false, false),
            ("[::1]", false, false),
        ] {
            let parsed = Source::parse(token);
            assert_eq!(parsed.is_some(), judgeable, "{token:?}");
            assert!(
                !(old_restricts && parsed.is_none()),
                "{token:?}: a list of this token stopped restricting"
            );
        }
        for token in [
            "https://my_cdn.example.com",
            "example.com.",
            "\"https://cdn.example.com\"",
            "ex\u{e4}mple.com",
            "*._cdn.example.com",
        ] {
            assert_eq!(Source::parse(token), Some(Source::Nothing), "{token:?}");
        }
    }

    /// A fresh cache hit is judged by the requesting page's `style-src` at the URL the copy came
    /// from, not only at the URL the page named: a copy fetched elsewhere is not served under a
    /// policy that would refuse that elsewhere.
    #[test]
    fn a_cached_stylesheet_whose_final_url_the_page_refuses_is_not_served() {
        let document = "http://127.0.0.79/";
        let url = "http://127.0.0.79/own.css";
        cache::store(
            cache::Key {
                site: site::partition_of(document),
                url: url.to_owned(),
                first_party: true,
            },
            cache::Hit {
                bytes: Arc::new(b"#a{color:red}".to_vec()),
                charset: None,
                final_url: "http://elsewhere.test/x.css".to_owned(),
                content_type: Some("text/css".to_owned()),
                content_disposition: None,
                csp: None,
                referrer_policy: ReferrerPolicy::default(),
                last_modified: None,
            },
            &cache::Meta {
                cache_control: "max-age=3600".to_owned(),
                ..cache::Meta::default()
            },
        );
        let policy = ScriptPolicy::parse("style-src 'self'");
        let Err(err) = send(
            &build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT),
            url,
            1024,
            Shape::get(),
            Some(true),
            "text/css",
            Route::for_stylesheet(document, &policy),
        ) else {
            panic!("a cached stylesheet from a refused URL was served");
        };
        assert!(err.to_string().contains("style-src"), "{err}");
    }

    /// Every policy a `Route` carries is judged against a cached copy, as its live request is: a
    /// field `cached_copy_refusal` forgot would let a stored response skip the rule.
    #[test]
    fn every_route_policy_is_judged_against_a_cached_copy() {
        let hit = cache::Hit {
            bytes: Arc::new(Vec::new()),
            charset: None,
            final_url: "https://b.test/file".to_owned(),
            content_type: None,
            content_disposition: None,
            csp: None,
            referrer_policy: ReferrerPolicy::default(),
            last_modified: None,
        };
        let doc = "https://a.test/";
        let policy = ScriptPolicy::parse("img-src 'self'; style-src 'self'; form-action 'self'");
        let routes: [(&str, Route); 3] = [
            ("img-src", Route::for_image(doc, &policy)),
            ("style-src", Route::for_stylesheet(doc, &policy)),
            (
                "form-action",
                Route::for_form_post_with_policy(doc, ReferrerPolicy::default(), Some(&policy)),
            ),
        ];
        for (name, route) in routes {
            let refusal = cached_copy_refusal(&hit, route)
                .unwrap_or_else(|| panic!("cached_copy_refusal ignores the route's {name} policy"));
            assert!(
                refusal.to_string().contains(name),
                "the refusal does not name {name}: {refusal}"
            );
        }
    }

    /// A FIFO a local process swapped in after `read_file`'s metadata check must not stall the open:
    /// `O_NONBLOCK` returns at once, and the caller's own `is_file` check then refuses it. A blocking
    /// open waits for a writer no page can supply, holding the reader's thread for ever.
    #[cfg(unix)]
    #[test]
    fn the_file_open_does_not_wait_on_a_fifo() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("meow-net-fifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("page.html");
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .expect("mkfifo");
        assert!(made.success(), "mkfifo failed: {made}");
        let (tx, rx) = std::sync::mpsc::channel();
        let open_at = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(open_nonblocking(&open_at));
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);
        let opened = match got {
            Err(_) => panic!("the open blocked on a FIFO"),
            Ok(opened) => opened.expect("the open of a FIFO failed"),
        };
        assert!(
            !opened.metadata().is_ok_and(|meta| meta.is_file()),
            "a FIFO was taken for the regular file"
        );
    }

    /// RFC 6265bis 5.6: a `Secure` cookie that arrives over any channel but a secure one is ignored
    /// whole, so a page on plain http cannot plant one that its host's later https requests would carry
    /// (cookie fixation). A name that answers this machine gives the test a host that is not loopback by
    /// its name and a plain http channel; the runtime's own rules see exactly that.
    #[test]
    fn a_secure_cookie_from_a_plain_http_response_is_ignored() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\n\
                      Set-Cookie: fix27_secure=1; Secure; Path=/\r\n\
                      Set-Cookie: fix27_plain=1; Path=/\r\n\
                      Content-Length: 2\r\nConnection: close\r\n\r\nok",
                );
            }
        });
        test_names::answer("plant.test", "127.0.0.1".parse().unwrap());
        load_document(&format!("http://plant.test:{port}/plant")).expect("the load");
        let held: Vec<String> = {
            let jar = crate::agent().cookie_jar_lock();
            jar.iter().map(|cookie| cookie.name().to_owned()).collect()
        };
        assert!(
            !held.iter().any(|name| name == "fix27_secure"),
            "a plain http response planted a Secure cookie: {held:?}"
        );
        assert!(
            held.iter().any(|name| name == "fix27_plain"),
            "the response's other cookie was dropped with it: {held:?}"
        );
    }

    /// The channel table the rule reads — the script write's own `secure_context`, so the two paths cannot
    /// drift: https and http on loopback are secure contexts, every other plain channel is not — the
    /// private network and an IPv4-mapped loopback address are not loopback by that parser — and a URL
    /// that cannot be read fails closed.
    #[test]
    fn https_and_loopback_http_are_secure_channels() {
        for secure in [
            "https://plant.test/",
            "http://localhost/",
            "http://127.0.0.1:9/",
            "http://127.0.0.30:9/",
            "http://[::1]:9/",
        ] {
            assert!(
                secure_channel(secure),
                "{secure} was not read as a secure channel"
            );
        }
        for plain in [
            "http://plant.test/",
            "http://10.0.0.1/",
            "http://0.0.0.0:9/",
            "http://[::ffff:127.0.0.1]:9/",
            "file:///tmp/x",
            "not a url",
        ] {
            assert!(
                !secure_channel(plain),
                "{plain} was read as a secure channel"
            );
        }
    }
}
