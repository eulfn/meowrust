//! Window-free navigation model: address-bar entry parsing, the history stack, and load errors.

use std::fmt;
use std::path::Path;
use url::Host;

pub use url::Url;

/// Why an address-bar entry could not become a URL.
#[derive(Debug, PartialEq, Eq)]
pub enum EntryError {
    /// Empty or whitespace only.
    Empty,
    /// Not a usable URL; carries the trimmed input.
    BadUrl(String),
}

impl fmt::Display for EntryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EntryError::Empty => write!(f, "nothing was entered"),
            EntryError::BadUrl(s) => write!(f, "cannot make a URL from {s:?}"),
        }
    }
}

impl std::error::Error for EntryError {}

/// Turns what the user typed into a URL. No search fallback: unparseable input is an error.
///
/// Known gaps: `about:blank` is a `BadUrl`; `user@host` becomes a URL with userinfo; `mailto:a@b`
/// becomes `https://mailto:a@b/`.
pub fn parse_entry(input: &str, cwd: &Path) -> Result<Url, EntryError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(EntryError::Empty);
    }
    let bad = || EntryError::BadUrl(s.to_owned());
    let lower = s.to_ascii_lowercase();
    if ["http://", "https://", "file://"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        let url = Url::parse(s).map_err(|_| bad())?;
        // `file:///x` has no host by design; http(s) without one (`http://`) is junk.
        if url.scheme() != "file" && url.host().is_none() {
            return Err(bad());
        }
        return Ok(url);
    }
    // A path that exists wins over a host reading ("notes.txt" is a file, not a site).
    let path = cwd.join(s); // an absolute `s` replaces cwd
    if path.exists()
        && let Ok(url) = Url::from_file_path(&path)
    {
        return Ok(url);
    }
    let mut url = Url::parse(&format!("https://{s}")).map_err(|_| bad())?;
    // Local servers are rarely behind TLS.
    if matches!(url.host(), Some(Host::Ipv4(_) | Host::Ipv6(_)))
        || url.host_str() == Some("localhost")
    {
        let _ = url.set_scheme("http");
    }
    Ok(url)
}

/// Back/forward list of visited URLs.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<Url>,
    pos: usize,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Visits `url`, dropping any forward entries.
    pub fn push(&mut self, url: Url) {
        if !self.entries.is_empty() {
            self.entries.truncate(self.pos + 1);
            if self.current() == Some(&url) {
                return; // same URL again replaces the entry, as browsers do
            }
            self.pos = self.entries.len();
        }
        self.entries.push(url);
    }

    pub fn current(&self) -> Option<&Url> {
        self.entries.get(self.pos)
    }

    /// Moves back one entry; `None` (and no move) at the start.
    pub fn back(&mut self) -> Option<&Url> {
        if self.pos == 0 {
            return None;
        }
        self.pos -= 1;
        self.current()
    }

    /// Moves forward one entry; `None` (and no move) at the end.
    pub fn forward(&mut self) -> Option<&Url> {
        if self.pos + 1 >= self.entries.len() {
            return None;
        }
        self.pos += 1;
        self.current()
    }

    /// The URL to load again; the position does not change.
    pub fn reload(&self) -> Option<&Url> {
        self.current()
    }
}

/// What went wrong loading a target, for the error page. `Display` names the target.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    Dns { url: String },
    Connect { url: String, detail: String },
    Timeout { url: String },
    Status { url: String, code: u16 },
    TooLarge { url: String, limit: usize },
    FileUnreadable { path: String, detail: String },
    BadUrl { input: String },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Dns { url } => {
                write!(f, "could not find the server for {url} (DNS lookup failed)")
            }
            LoadError::Connect { url, detail } => write!(f, "could not connect to {url}: {detail}"),
            LoadError::Timeout { url } => write!(f, "failed to load {url}: timed out"),
            LoadError::Status { url, code } => write!(f, "{url} answered with HTTP status {code}"),
            LoadError::TooLarge { url, limit } => {
                write!(f, "{url} is larger than the {limit} byte limit")
            }
            LoadError::FileUnreadable { path, detail } => {
                write!(f, "could not read file {path}: {detail}")
            }
            LoadError::BadUrl { input } => write!(f, "{input:?} is not a valid address"),
        }
    }
}

impl std::error::Error for LoadError {}

impl From<EntryError> for LoadError {
    fn from(e: EntryError) -> Self {
        LoadError::BadUrl {
            input: match e {
                EntryError::Empty => String::new(),
                EntryError::BadUrl(s) => s,
            },
        }
    }
}

impl From<meow_net::NetError> for LoadError {
    fn from(e: meow_net::NetError) -> Self {
        use meow_net::NetError as N;
        match e {
            N::Status { url, status } => LoadError::Status { url, code: status },
            N::BodyTooLarge { url, limit } => LoadError::TooLarge { url, limit },
            N::Io { path, source } => LoadError::FileUnreadable {
                path,
                detail: source.to_string(),
            },
            N::Transport { url, source } => match source {
                ureq::Error::HostNotFound => LoadError::Dns { url },
                ureq::Error::Timeout(_) => LoadError::Timeout { url },
                ureq::Error::BadUri(_) => LoadError::BadUrl { input: url },
                other => LoadError::Connect {
                    url,
                    detail: other.to_string(),
                },
            },
        }
    }
}
