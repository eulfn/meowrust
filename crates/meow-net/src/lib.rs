//! Getting bytes: a URL over HTTP(S), or a local file, plus decoding bytes to text with the
//! document's declared encoding (R22) — but no HTML and no stdout.

mod cache;
mod encoding;
mod error;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub use encoding::decode;
mod provider;
mod site;

pub use error::NetError;
pub use provider::MeowNetProvider;

/// How long a fetch may spend establishing a connection. This is fetch policy, not a tunable.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a fetch may take end to end, body included. This is fetch policy, not a tunable.
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

/// How many body bytes a fetch will hold in memory. This is fetch policy, not a tunable: a page
/// above it is refused whole with [`NetError::BodyTooLarge`], which names the URL and the limit.
/// ureq's own `read_to_vec` caps at 10 MiB — below real pages — and its overflow error names the
/// limit but not the URL, so this crate sets both.
pub const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

// R23 fixes the cap in a 16-64 MiB window; assert it at compile time so an out-of-range edit fails
// the build rather than only a test.
const _: () = assert!(MAX_BODY_BYTES >= 16 << 20 && MAX_BODY_BYTES <= 64 << 20);

static AGENT: OnceLock<ureq::Agent> = OnceLock::new();

/// The shared agent. Built once so later fetches skip TLS setup.
fn agent() -> &'static ureq::Agent {
    AGENT.get_or_init(|| build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT))
}

/// The agent for a request made on behalf of the document at `doc_url`: the shared one (with the cookie
/// jar) for the document's own site, a fresh agent with its own empty jar for any other site, so a
/// third-party request sends no cookies and keeps none (D30). `Agent` is a cheap handle.
// shortcut: a third-party request gets a new agent, so it neither reuses connections nor TLS sessions;
// pool them in a second, jar-clearing agent if third-party subresources turn out to be many.
fn agent_for(doc_url: Option<&str>, url: &str) -> (ureq::Agent, bool) {
    if site::same_site(doc_url, url) {
        (agent().clone(), true)
    } else {
        (build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT), false)
    }
}

/// GETs `url` as a sub-resource of the document at `doc_url`: cookies only if it is the same site.
/// Same cap, timeouts and error naming as [`fetch`]. (Scripts loaded by the page use this.)
pub fn fetch_for(doc_url: &str, url: &str) -> Result<Vec<u8>, NetError> {
    let (agent, first_party) = agent_for(Some(doc_url), url);
    get_final(&agent, url, MAX_BODY_BYTES, Some(first_party)).map(|(loaded, _)| loaded.bytes)
}

/// The one place an agent is configured, so the test-only [`fetch_with_timeout`] agent cannot drift
/// from the shared one in anything but its timeouts.
fn build_agent(connect: Duration, total: Duration) -> ureq::Agent {
    ureq::Agent::with_parts(
        ureq::Agent::config_builder()
            .timeout_connect(Some(connect))
            .timeout_global(Some(total))
            .build(),
        ureq::unversioned::transport::DefaultConnector::default(),
        DnsResolver::default(),
    )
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
        self.0
            .resolve(uri, config, timeout)
            .map_err(|err| match err {
                ureq::Error::Io(_) => ureq::Error::HostNotFound,
                other => other,
            })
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
/// body is a page, an image or text, and the `Content-Disposition` a top-level download decision
/// needs (a file read from disk has neither header).
#[derive(Debug)]
pub struct Loaded {
    pub bytes: Vec<u8>,
    pub charset: Option<String>,
    pub content_type: Option<String>,
    pub content_disposition: Option<String>,
}

/// Fetches `http://`/`https://` targets and reads anything else from disk.
pub fn load(target: &str) -> Result<Loaded, NetError> {
    if is_url(target) {
        get_shared(target, MAX_BODY_BYTES)
    } else {
        read_file(target).map(|bytes| Loaded {
            bytes,
            charset: None,
            content_type: None,
            content_disposition: None,
        })
    }
}

/// Like [`load`], also returning the URL the body came from after redirects: the top-level
/// navigation needs both that URL (for the document base, the title bar and history) and the
/// response headers, to choose between rendering and downloading, without fetching the target twice.
/// First-party, like [`load`]: the shared agent's cookie jar and HTTP cache both apply (D30, D40).
pub fn load_with_final_url(target: &str) -> Result<(Loaded, String), NetError> {
    if is_url(target) {
        get_final(agent(), target, MAX_BODY_BYTES, Some(true))
    } else {
        load(target).map(|loaded| (loaded, target.to_owned()))
    }
}

/// GETs `url` and returns the response body, erroring on any non-2xx status or an oversized body.
pub fn fetch(url: &str) -> Result<Vec<u8>, NetError> {
    get_shared(url, MAX_BODY_BYTES).map(|loaded| loaded.bytes)
}

/// Like [`fetch`] but with the connect and overall timeouts both set to `timeout`, so a test can
/// prove the timeout without waiting out [`TOTAL_TIMEOUT`]. Builds a fresh agent each call.
pub fn fetch_with_timeout(url: &str, timeout: Duration) -> Result<Vec<u8>, NetError> {
    get(&build_agent(timeout, timeout), url, MAX_BODY_BYTES).map(|loaded| loaded.bytes)
}

/// Like [`fetch`] but with the body cap set to `limit` bytes, so a test can prove [`MAX_BODY_BYTES`]
/// without a server sending 32 MiB. Production always reads with [`MAX_BODY_BYTES`].
pub fn fetch_with_limit(url: &str, limit: usize) -> Result<Vec<u8>, NetError> {
    get_shared(url, limit).map(|loaded| loaded.bytes)
}

/// A GET on the shared agent (cookie jar, HTTP cache).
fn get_shared(url: &str, limit: usize) -> Result<Loaded, NetError> {
    send(agent(), url, limit, None, Some(true)).map(|(loaded, _)| loaded)
}

/// A GET that neither uses nor fills the HTTP cache (the test agents with their own timeouts).
fn get(agent: &ureq::Agent, url: &str, limit: usize) -> Result<Loaded, NetError> {
    send(agent, url, limit, None, None).map(|(loaded, _)| loaded)
}

/// POSTs `body` (declared as `content_type`) to `url` and returns the response with the URL it came
/// from after redirects. Same agent, timeouts, status handling, response cap ([`MAX_BODY_BYTES`]) and
/// error naming as [`load`]; a request body over the same cap is refused before anything is sent.
/// Form submission (M5) uses this; sub-resources stay GET-only.
pub fn post(url: &str, content_type: &str, body: &[u8]) -> Result<(Loaded, String), NetError> {
    post_with_limit(url, content_type, body, MAX_BODY_BYTES)
}

/// Like [`post`] with the cap set to `limit` bytes for both bodies, so a test can prove it without
/// 32 MiB. Production always uses [`post`].
pub fn post_with_limit(
    url: &str,
    content_type: &str,
    body: &[u8],
    limit: usize,
) -> Result<(Loaded, String), NetError> {
    if body.len() > limit {
        return Err(NetError::BodyTooLarge {
            url: url.to_owned(),
            limit,
        });
    }
    send(agent(), url, limit, Some((content_type, body)), None)
}

/// Like [`get`], also returning the URL the body came from after redirects. `cache` is `Some(true)`
/// for a first-party request (it used the cookie jar) and `Some(false)` for a cookie-less one, which
/// the HTTP cache keeps apart (D40); `None` bypasses the cache.
fn get_final(
    agent: &ureq::Agent,
    url: &str,
    limit: usize,
    cache: Option<bool>,
) -> Result<(Loaded, String), NetError> {
    send(agent, url, limit, None, cache)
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

/// A stored response as if it had just come off the wire, held to the caller's size limit.
fn cached_response(hit: cache::Hit, url: &str, limit: usize) -> Result<(Loaded, String), NetError> {
    if hit.bytes.len() > limit {
        return Err(NetError::BodyTooLarge {
            url: url.to_owned(),
            limit,
        });
    }
    Ok((
        Loaded {
            bytes: hit.bytes.as_ref().clone(),
            charset: hit.charset,
            content_type: hit.content_type,
            content_disposition: hit.content_disposition,
        },
        hit.final_url,
    ))
}

/// One request: a GET, or a POST when `post` is `(content type, body)`. A GET with `cache` set goes
/// through the HTTP cache (D40): a fresh stored copy is returned without a request, a stale one is
/// revalidated with its `ETag`/`Last-Modified` and a `304` returns the stored body, and a cacheable
/// `200` is stored.
fn send(
    agent: &ureq::Agent,
    url: &str,
    limit: usize,
    post: Option<(&str, &[u8])>,
    cache: Option<bool>,
) -> Result<(Loaded, String), NetError> {
    use ureq::ResponseExt;
    let key = match (&post, cache) {
        (None, Some(first_party)) => Some(cache::Key {
            url: url.to_owned(),
            first_party,
        }),
        _ => None,
    };
    let mut validators = None;
    if let Some(key) = &key {
        match cache::lookup(key) {
            cache::Lookup::Fresh(hit) => return cached_response(hit, url, limit),
            cache::Lookup::Stale {
                etag,
                last_modified,
            } => validators = Some((etag, last_modified)),
            cache::Lookup::Miss => {}
        }
    }
    let resp = match post {
        None => {
            let mut request = agent.get(url);
            if let Some((etag, last_modified)) = &validators {
                if let Some(etag) = etag {
                    request = request.header("If-None-Match", etag.as_str());
                }
                if let Some(last_modified) = last_modified {
                    request = request.header("If-Modified-Since", last_modified.as_str());
                }
                // A 304 is the answer a conditional request waits for, not an error; every other
                // non-2xx status is still an error just below.
                request.config().http_status_as_error(false).build().call()
            } else {
                request.call()
            }
        }
        Some((content_type, body)) => agent.post(url).content_type(content_type).send(body),
    }
    .map_err(|err| transport_error(url, err))?;

    let status = resp.status();
    if let Some(key) = &key
        && validators.is_some()
        && status.as_u16() == 304
        && let Some(hit) = cache::revalidated(key, &cache_meta(resp.headers()))
    {
        return cached_response(hit, url, limit);
    }
    // ureq already errors on 4xx/5xx by default; this keeps R4 true if that config ever changes (and
    // for the conditional requests above, which turn the default off).
    if !status.is_success() {
        if let Some(key) = &key {
            cache::remove(key);
        }
        return Err(NetError::Status {
            url: url.to_owned(),
            status: status.as_u16(),
        });
    }

    let meta = key.as_ref().map(|_| cache_meta(resp.headers()));
    let final_url = resp.get_uri().to_string();
    let header = |name: &str| {
        resp.headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let (content_type, content_disposition) =
        (header("content-type"), header("content-disposition"));
    let mut body = resp.into_body();
    // ureq keeps any quotes around the label (`charset="utf-8"`); encoding_rs would reject them.
    let charset = body
        .charset()
        .map(|label| label.trim_matches(['"', '\'']).to_owned());
    let bytes = body
        .with_config()
        .limit(limit as u64)
        .read_to_vec()
        .map_err(|err| match err {
            ureq::Error::BodyExceedsLimit(_) => NetError::BodyTooLarge {
                url: url.to_owned(),
                limit,
            },
            other => transport_error(url, other),
        })?;
    if let (Some(key), Some(meta)) = (key, meta) {
        if status.as_u16() == 200 && cache::storable(&meta, bytes.len()) {
            let hit = cache::Hit {
                bytes: Arc::new(bytes.clone()),
                charset: charset.clone(),
                final_url: final_url.clone(),
                content_type: content_type.clone(),
                content_disposition: content_disposition.clone(),
            };
            cache::store(key, hit, &meta);
        } else {
            cache::remove(&key);
        }
    }
    if post.is_some() {
        // An unsafe method makes the cached copies of its URL untrustworthy (RFC 9111 4.4).
        cache::invalidate(url);
    }
    Ok((
        Loaded {
            bytes,
            charset,
            content_type,
            content_disposition,
        },
        final_url,
    ))
}

/// Reads `path` whole, at most [`MAX_BODY_BYTES`]. The error names the path.
pub fn read_file(path: &str) -> Result<Vec<u8>, NetError> {
    read_file_limited(path, MAX_BODY_BYTES)
}

/// Reads a regular file of at most `limit` bytes. Anything else (a directory, FIFO, `/dev/zero`,
/// `/proc` entry that reports size 0) is refused: `metadata.is_file()` is checked before opening,
/// so a writer-less FIFO cannot block the open, and the read itself stops at `limit + 1` bytes so
/// the cap holds for files whose reported size lies.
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
    let file = std::fs::File::open(path).map_err(io)?;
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
