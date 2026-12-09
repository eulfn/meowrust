//! Getting bytes: a URL over HTTP(S), or a local file. No HTML, no stdout.

mod error;

use std::sync::OnceLock;
use std::time::Duration;

pub use error::NetError;

/// How long a fetch may spend establishing a connection. This is fetch policy, not a tunable.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a fetch may take end to end, body included. This is fetch policy, not a tunable.
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

static AGENT: OnceLock<ureq::Agent> = OnceLock::new();

/// The shared agent. Built once so later fetches skip TLS setup.
fn agent() -> &'static ureq::Agent {
    AGENT.get_or_init(|| {
        ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .timeout_global(Some(TOTAL_TIMEOUT))
                .build(),
        )
    })
}

/// Fetches `http://`/`https://` targets and reads anything else from disk.
pub fn load(target: &str) -> Result<Vec<u8>, NetError> {
    if is_url(target) {
        fetch(target)
    } else {
        read_file(target)
    }
}

/// GETs `url` and returns the response body, erroring on any non-2xx status.
pub fn fetch(url: &str) -> Result<Vec<u8>, NetError> {
    get(agent(), url)
}

/// Like [`fetch`] but with the connect and overall timeouts both set to `timeout`, so a test can
/// prove the timeout without waiting out [`TOTAL_TIMEOUT`]. Builds a fresh agent each call.
pub fn fetch_with_timeout(url: &str, timeout: Duration) -> Result<Vec<u8>, NetError> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_connect(Some(timeout))
            .timeout_global(Some(timeout))
            .build(),
    );
    get(&agent, url)
}

fn get(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, NetError> {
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
    body.read_to_vec().map_err(|source| NetError::Transport {
        url: url.to_owned(),
        source,
    })
}

/// Reads `path` whole. The error names the path.
pub fn read_file(path: &str) -> Result<Vec<u8>, NetError> {
    std::fs::read(path).map_err(|source| NetError::Io {
        path: path.to_owned(),
        source,
    })
}

fn is_url(target: &str) -> bool {
    target.starts_with("http://") || target.starts_with("https://")
}
