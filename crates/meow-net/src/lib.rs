//! Getting bytes: a URL over HTTP(S), or a local file. No HTML, no stdout.

mod error;

pub use error::NetError;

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
    let resp = ureq::get(url).call().map_err(|err| match err {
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
