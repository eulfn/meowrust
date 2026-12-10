//! Getting bytes: a URL over HTTP(S), or a local file, plus decoding bytes to text with the
//! document's declared encoding (R22) — but no HTML and no stdout.

mod encoding;
mod error;

use std::sync::OnceLock;
use std::time::Duration;

pub use encoding::decode;
mod provider;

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

/// The one place an agent is configured, so the test-only [`fetch_with_timeout`] agent cannot drift
/// from the shared one in anything but its timeouts.
fn build_agent(connect: Duration, total: Duration) -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_connect(Some(connect))
            .timeout_global(Some(total))
            .build(),
    )
}

/// What [`load`] read: the bytes, plus the `charset` label of a response's `Content-Type` header,
/// which outranks a `<meta>` declaration when decoding. A file has no such label.
#[derive(Debug)]
pub struct Loaded {
    pub bytes: Vec<u8>,
    pub charset: Option<String>,
}

/// Fetches `http://`/`https://` targets and reads anything else from disk.
pub fn load(target: &str) -> Result<Loaded, NetError> {
    if is_url(target) {
        get(agent(), target, MAX_BODY_BYTES)
    } else {
        read_file(target).map(|bytes| Loaded {
            bytes,
            charset: None,
        })
    }
}

/// GETs `url` and returns the response body, erroring on any non-2xx status or an oversized body.
pub fn fetch(url: &str) -> Result<Vec<u8>, NetError> {
    get(agent(), url, MAX_BODY_BYTES).map(|loaded| loaded.bytes)
}

/// Like [`fetch`] but with the connect and overall timeouts both set to `timeout`, so a test can
/// prove the timeout without waiting out [`TOTAL_TIMEOUT`]. Builds a fresh agent each call.
pub fn fetch_with_timeout(url: &str, timeout: Duration) -> Result<Vec<u8>, NetError> {
    get(&build_agent(timeout, timeout), url, MAX_BODY_BYTES).map(|loaded| loaded.bytes)
}

/// Like [`fetch`] but with the body cap set to `limit` bytes, so a test can prove [`MAX_BODY_BYTES`]
/// without a server sending 32 MiB. Production always reads with [`MAX_BODY_BYTES`].
pub fn fetch_with_limit(url: &str, limit: usize) -> Result<Vec<u8>, NetError> {
    get(agent(), url, limit).map(|loaded| loaded.bytes)
}

fn get(agent: &ureq::Agent, url: &str, limit: usize) -> Result<Loaded, NetError> {
    let resp = agent.get(url).call().map_err(|err| match err {
        ureq::Error::StatusCode(status) => NetError::Status {
            url: url.to_owned(),
            status,
        },
        other => NetError::Transport {
            url: url.to_owned(),
            source: other,
        },
    })?;

    // ureq already errors on 4xx/5xx by default; this keeps R4 true if that config ever changes.
    let status = resp.status();
    if !status.is_success() {
        return Err(NetError::Status {
            url: url.to_owned(),
            status: status.as_u16(),
        });
    }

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
            other => NetError::Transport {
                url: url.to_owned(),
                source: other,
            },
        })?;
    Ok(Loaded { bytes, charset })
}

/// Reads `path` whole. The error names the path.
pub fn read_file(path: &str) -> Result<Vec<u8>, NetError> {
    std::fs::read(path).map_err(|source| NetError::Io {
        path: path.to_owned(),
        source,
    })
}

/// URL schemes are case-insensitive, so `HTTP://` is a URL too, not a file name.
fn is_url(target: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        target
            .get(..scheme.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(scheme))
    })
}
