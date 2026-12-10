use std::error::Error;
use std::fmt;

/// Every way `load` can fail. The `Display` text is what the CLI prints, so each message names the
/// target it is about.
#[derive(Debug)]
pub enum NetError {
    Transport {
        url: String,
        source: ureq::Error,
    },
    Status {
        url: String,
        status: u16,
    },
    /// The response body is larger than [`MAX_BODY_BYTES`](crate::MAX_BODY_BYTES), so it is refused
    /// whole rather than truncated or held in memory.
    BodyTooLarge {
        url: String,
        limit: usize,
    },
    Io {
        path: String,
        source: std::io::Error,
    },
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::Transport {
                url,
                source: ureq::Error::HostNotFound,
            } => write!(f, "could not resolve the host of {url}"),
            NetError::Transport {
                url,
                source: source @ ureq::Error::Timeout(_),
            } => write!(f, "timed out fetching {url}: {source}"),
            NetError::Transport { url, source } => write!(f, "failed to fetch {url}: {source}"),
            NetError::Status { url, status } => write!(f, "HTTP status {status} for {url}"),
            NetError::BodyTooLarge { url, limit } => {
                write!(f, "body for {url} is larger than the {limit} byte limit")
            }
            NetError::Io { path, source } => write!(f, "failed to read {path}: {source}"),
        }
    }
}

impl Error for NetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            NetError::Transport { source, .. } => Some(source),
            NetError::Status { .. } => None,
            NetError::BodyTooLarge { .. } => None,
            NetError::Io { source, .. } => Some(source),
        }
    }
}
