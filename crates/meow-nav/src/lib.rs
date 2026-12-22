//! Window-free navigation model: address-bar entry parsing, the history stack, load errors, the
//! pages this browser generates itself for an image or a text file, and the download decision for
//! top-level responses.

pub mod download;
pub mod view;

mod error_page;
mod page_meta;

use std::fmt;
use std::path::Path;
use url::Host;

pub use error_page::{CERT_BACK, CERT_CONTINUE, CertControl, cert_control, error_page_html};
pub use page_meta::{REFRESH_MAX_SECS, Refresh, TITLE_MAX, display_title, parse_refresh, site_of};
pub use url::Url;

/// The URL without its userinfo. ureq, not meowrust, turns a request URL's userinfo into an
/// `Authorization: Basic` header, so the request keeps it (D158) — this only strips URLs that are
/// recorded or shown, where the credentials would be a plaintext password in the profile. Only the
/// authority's userinfo is dropped: an `@` in the path, query or fragment is data and stays.
pub fn without_userinfo(url: Url) -> Url {
    let mut url = url;
    if !url.username().is_empty() || url.password().is_some() {
        // Both setters are no-ops for URLs without a host, and the URL is special (http(s)) or has one
        // wherever userinfo could have been parsed in the first place.
        let _ = url.set_username("");
        let _ = url.set_password(None);
    }
    url
}

/// Why an address-bar entry could not become a URL.
#[derive(Debug, PartialEq, Eq)]
pub enum EntryError {
    /// Empty or whitespace only.
    Empty,
    /// Not a usable URL; carries the trimmed input, or that text with its userinfo dropped (or its
    /// scheme alone, for unparsable text that carries an `@`) so a password is never echoed.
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

/// The default search page: DuckDuckGo's HTML-only page, which works without JavaScript.
pub const SEARCH_URL: &str = "https://html.duckduckgo.com/html/";

/// The search page the settings file chose (D99), set once at start.
/// shortcut: a process-wide setting rather than a parameter of every entry parse; revisit if two windows
/// ever need different engines.
static SEARCH_OVERRIDE: std::sync::OnceLock<Url> = std::sync::OnceLock::new();

/// Use `url` instead of [`SEARCH_URL`] for every later [`search_url`]. Only the first call counts.
pub fn set_search_url(url: Url) -> bool {
    SEARCH_OVERRIDE.set(url).is_ok()
}

/// The search page in use: the one [`set_search_url`] chose, else [`SEARCH_URL`].
pub fn search_engine() -> Url {
    SEARCH_OVERRIDE
        .get()
        .cloned()
        .unwrap_or_else(|| Url::parse(SEARCH_URL).expect("SEARCH_URL is a valid URL"))
}

/// The URL of a web search for `query` (form-urlencoded into `q`) on [`search_engine`].
pub fn search_url(query: &str) -> Url {
    let mut url = search_engine();
    url.query_pairs_mut().append_pair("q", query);
    url
}

/// `host:port` rather than `scheme:rest`: digits, then the end or the start of a path, query or fragment.
fn is_port_then_path(rest: &str) -> bool {
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && matches!(rest[digits..].chars().next(), None | Some('/' | '?' | '#'))
}

/// `scheme:rest` for something that reads as a URL scheme (`mailto:x`, `javascript:...`), not `host:port`.
fn scheme_and_rest(s: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = s.split_once(':')?;
    let mut chars = scheme.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    (valid && !is_port_then_path(rest)).then_some((scheme, rest))
}

/// Whether `s` reads as a host: a dot, no whitespace, no `/` or `\`, and not starting with `.` or `~`.
/// Such an entry is a host even when a file of that name is in `cwd` — an extracted archive or a
/// download can be named like a domain — so the file needs `./` or an absolute path (D159).
fn reads_as_host(s: &str) -> bool {
    s.contains('.')
        && !s.chars().any(char::is_whitespace)
        && !s.contains('/')
        && !s.contains('\\')
        && !s.starts_with('.')
        && !s.starts_with('~')
}

/// Turns what the user typed into a URL, in this order:
///
/// 1. `http://`, `https://` and `file://` entries are taken as written; one that does not parse, or an
///    `http(s)` one without a host, is a `BadUrl`.
/// 2. `about:blank` is itself (the shell shows its blank page).
/// 3. A path that exists (relative to `cwd`) is a `file://` URL, even with a space or no dot ("notes",
///    "my notes.txt"), unless the entry reads as a host: a dot, no space or separator, and not starting
///    with `.` or `~` (`example.com`). Such an entry is a host even when a file of that name exists
///    (D159), so the file needs `./` or an absolute path.
/// 4. Anything else that reads as `scheme:rest` (`mailto:a@b.com`, `javascript:...`, `about:config`) is a
///    search, except `scheme://...` of an unknown scheme, which is a `BadUrl` (nothing would load it).
/// 5. Text with whitespace or an `@` is a search.
/// 6. Otherwise it is a host: `https://<text>`, but `http://` for `localhost`, IP addresses and
///    `localhost:8000`-style entries. A host with no dot (and not one of those) is a search.
///
/// A search is [`search_url`], on the engine the settings file chose (D99). Known gaps: there is no check
/// against real top-level domains (`node.js` is a host, `intranet` a search; type `http://intranet/` for
/// the latter); only `about:blank` exists of the `about:` pages; a bare `user@host` is a search, not a URL
/// with userinfo.
pub fn parse_entry(input: &str, cwd: &Path) -> Result<Url, EntryError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(EntryError::Empty);
    }
    // The error page shows the refused entry, so a password in it must not be echoed back: a text
    // that parses as a URL is named without its userinfo, and one that does not is named by its
    // scheme alone. A text with no `@` cannot carry userinfo, so it keeps its exact form and the
    // page still shows the typo it asks the user to check (the view-source branch below does the
    // same for its inner address).
    let bad = || {
        let named = match Url::parse(s) {
            Ok(url) if url.username().is_empty() && url.password().is_none() => s.to_owned(),
            Ok(url) => without_userinfo(url).to_string(),
            Err(_) if !s.contains('@') => s.to_owned(),
            Err(_) => match scheme_and_rest(s) {
                Some((scheme, _)) => format!("{scheme}:"),
                None => s.to_owned(),
            },
        };
        EntryError::BadUrl(named)
    };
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
    if lower == "about:blank" {
        return Ok(Url::parse("about:blank").expect("about:blank is a valid URL"));
    }
    // A `data:` URL is a document of its own, decoded in-process: the typed entry is a URL, not a
    // search for its text. `Url::parse` is what percent-encodes the payload it does not want raw.
    if lower.starts_with("data:") {
        return Url::parse(s).map_err(|_| bad());
    }
    // `view-source:http(s)://…`: the response of that address shown as text. The inner address must
    // be absolute http(s) — a nested `view-source:`, a `file:` URL or any other scheme is refused as
    // a bad entry (the error page), so a typed entry cannot turn a web page into a local file read.
    if lower.starts_with("view-source:") {
        let rest = &s["view-source:".len()..];
        let parsed = Url::parse(rest).ok();
        let inner = parsed
            .clone()
            .filter(|u| matches!(u.scheme(), "http" | "https") && u.host().is_some());
        let Some(inner) = inner else {
            // A refused view-source address is named without the userinfo its inner URL may carry:
            // the error page must not echo a password back. Text that does not parse is not echoed.
            return Err(EntryError::BadUrl(match parsed {
                Some(url) => format!("view-source:{}", without_userinfo(url)),
                None => "view-source:".to_owned(),
            }));
        };
        return Url::parse(&format!("view-source:{}", inner.as_str())).map_err(|_| {
            // Named without its userinfo like the refused-entry arm above: `bad()` would read the
            // whole entry, which parses as opaque and would echo the password.
            EntryError::BadUrl(format!("view-source:{}", without_userinfo(inner)))
        });
    }
    // A path that exists wins over a search reading ("notes", "my notes.txt"), but not over a host
    // reading: an entry with a dot and no space or separator is a host even if a file of that name is
    // here (D159), so the file needs `./` or an absolute path.
    if !reads_as_host(s) {
        let path = cwd.join(s); // an absolute `s` replaces cwd
        if path.exists()
            && let Ok(url) = Url::from_file_path(&path)
        {
            return Ok(url);
        }
    }
    if let Some((_, rest)) = scheme_and_rest(s) {
        return if rest.starts_with("//") {
            Err(bad())
        } else {
            Ok(search_url(s))
        };
    }
    if s.chars().any(char::is_whitespace) || s.contains('@') {
        return Ok(search_url(s));
    }
    let Ok(mut url) = Url::parse(&format!("https://{s}")) else {
        return Ok(search_url(s));
    };
    // Local servers are rarely behind TLS.
    if matches!(url.host(), Some(Host::Ipv4(_) | Host::Ipv6(_)))
        || url.host_str() == Some("localhost")
    {
        let _ = url.set_scheme("http");
        return Ok(url);
    }
    if url.host_str().is_some_and(|h| h.contains('.')) {
        Ok(url)
    } else {
        Ok(search_url(s))
    }
}

/// How a history entry was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reached {
    /// A GET: a typed address, a link, or the target the window opened with.
    #[default]
    Get,
    /// The result of a form POST. Its bytes are not requested again by Back/Forward/Reload: the
    /// shell shows a notice instead, because repeating the request would re-send the form.
    Post,
}

/// The initiator as stored: the entry's own URL rule, so no credential sits in a value a reload
/// reads back. A text that is not a URL has no authority to strip and is kept as it was.
fn stored_initiator(initiator: Option<String>) -> Option<String> {
    initiator.map(|text| match Url::parse(&text) {
        Ok(url) => without_userinfo(url).to_string(),
        Err(_) => text,
    })
}

/// One visited page: its URL, how it was reached, and the vertical scroll offset the viewport was
/// left at, in CSS px (`0.0` for a page reached by an ordinary navigation, which starts at the top).
/// The offset lives in memory only: it is neither written to the session file nor sent in a request.
#[derive(Debug, Clone)]
struct Entry {
    url: Url,
    reached: Reached,
    scroll: f64,
    /// The page that started the navigation this entry was reached with, if one did: `None` for a
    /// typed URL, a bookmark or a restored tab. A reload counts as same-site only if the reloaded
    /// page was itself reached by a same-site request (RFC 6265bis 5.2), so the shell reads the value
    /// back out of the entry a move or a reload lands on.
    initiator: Option<String>,
}

/// Most entries the back/forward list keeps. A page can navigate to a fresh URL on every load (a 1 MiB
/// `#fragment` plus a counter never reaches the server), so without a cap one tab's list grew by an entry
/// per landing, without end; dropping the oldest keeps a reader's trail and bounds the memory.
pub const MAX_ENTRIES: usize = 100;

/// Back/forward list of visited URLs.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<Entry>,
    pos: usize,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Visits `url`, dropping any forward entries.
    pub fn push(&mut self, url: Url) {
        self.push_reached(url, Reached::Get, None);
    }

    /// Records the page a form POST produced. See [`Reached::Post`].
    pub fn push_post(&mut self, url: Url) {
        self.push_reached(url, Reached::Post, None);
    }

    /// Visits `url` in the current entry's place — `location.replace` — and drops any forward
    /// entries, so Back goes to what was before the page this one replaced. With no entry yet it is
    /// an ordinary push. The replaced entry's scroll offset goes with it: the new page starts at the top.
    pub fn replace(&mut self, url: Url, initiator: Option<String>) {
        let url = without_userinfo(url);
        if self.entries.is_empty() {
            return self.push_reached(url, Reached::Get, initiator);
        }
        self.entries.truncate(self.pos + 1);
        self.entries[self.pos] = Entry {
            url,
            reached: Reached::Get,
            scroll: 0.0,
            initiator: stored_initiator(initiator),
        };
    }

    /// [`push`](Self::push) with `reached` and the `initiator` the navigation started from, if one
    /// did: stored on the entry so a later reload is judged by how it was reached (RFC 6265bis 5.2).
    pub fn push_reached(&mut self, url: Url, reached: Reached, initiator: Option<String>) {
        // A record outlives the navigation; the request already sent the credentials, so the stored URL drops them (D158).
        let url = without_userinfo(url);
        if !self.entries.is_empty() {
            self.entries.truncate(self.pos + 1);
            // the same URL reached the same way replaces the entry, as browsers do. The entry it keeps
            // keeps its own initiator: this landing did not make a new entry, so the value a reload is
            // judged by stays the one the entry was first reached with.
            if self.entries[self.pos].url == url && self.entries[self.pos].reached == reached {
                return;
            }
            self.pos = self.entries.len();
        }
        self.entries.push(Entry {
            url,
            reached,
            scroll: 0.0,
            initiator: stored_initiator(initiator),
        });
        // F4: the oldest entries are dropped past the cap, and the position moves with them, so the entry
        // just pushed stays the current one.
        let extra = self.entries.len().saturating_sub(MAX_ENTRIES);
        if extra > 0 {
            self.entries.drain(..extra);
            self.pos -= extra;
        }
    }

    pub fn current(&self) -> Option<&Url> {
        self.entries.get(self.pos).map(|entry| &entry.url)
    }

    /// How the current entry was reached; [`Reached::Get`] when there is no entry.
    pub fn reached(&self) -> Reached {
        self.entries
            .get(self.pos)
            .map(|entry| entry.reached)
            .unwrap_or_default()
    }

    /// The page the current entry was reached with, `None` when nothing started that navigation (a
    /// typed URL, a bookmark, a restored tab) or there is no entry.
    pub fn initiator(&self) -> Option<&str> {
        self.entries
            .get(self.pos)
            .and_then(|entry| entry.initiator.as_deref())
    }

    /// The entry `step` positions from the current one (negative is back), without moving. `None`
    /// past either end. The shell reads it to load a history move off the UI thread before it lands
    /// (D94), so a cancelled move leaves the position where it was.
    pub fn peek(&self, step: isize) -> Option<(&Url, Reached)> {
        let at = self.pos.checked_add_signed(step)?;
        self.entries
            .get(at)
            .map(|entry| (&entry.url, entry.reached))
    }

    /// The page the entry `step` positions from the current one was reached with, without moving.
    /// `None` past either end, and for an entry nothing started a navigation to.
    pub fn peek_initiator(&self, step: isize) -> Option<&str> {
        self.pos
            .checked_add_signed(step)
            .and_then(|at| self.entries.get(at))
            .and_then(|entry| entry.initiator.as_deref())
    }

    /// Record the vertical scroll offset of the viewport on the entry being left (D143). A no-op
    /// with no entry. A negative offset is stored as the top.
    pub fn set_scroll(&mut self, offset: f64) {
        if let Some(entry) = self.entries.get_mut(self.pos) {
            entry.scroll = offset.max(0.0);
        }
    }

    /// The current entry's recorded scroll offset, `0.0` when there is no entry.
    pub fn scroll(&self) -> f64 {
        self.entries.get(self.pos).map_or(0.0, |entry| entry.scroll)
    }

    /// The scroll offset recorded `step` entries from the current one (negative is back), without
    /// moving. `0.0` past either end, so a caller may apply it unconditionally.
    pub fn peek_scroll(&self, step: isize) -> f64 {
        self.pos
            .checked_add_signed(step)
            .and_then(|at| self.entries.get(at))
            .map_or(0.0, |entry| entry.scroll)
    }

    /// Moves `step` entries (negative is back) and returns the entry reached; `None`, and no move, past either
    /// end. A double Back that never landed its first load goes straight to the second's target (U7).
    pub fn go(&mut self, step: isize) -> Option<&Url> {
        let at = self.pos.checked_add_signed(step)?;
        if at >= self.entries.len() {
            return None;
        }
        self.pos = at;
        self.current()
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
    Dns {
        url: String,
    },
    Connect {
        url: String,
        detail: String,
    },
    Timeout {
        url: String,
    },
    Status {
        url: String,
        code: u16,
    },
    TooLarge {
        url: String,
        limit: usize,
    },
    /// A response that was saved to a file instead of rendered; `path` says where it went.
    Download {
        path: String,
        detail: String,
    },
    FileUnreadable {
        path: String,
        detail: String,
    },
    BadUrl {
        input: String,
    },
    /// A link or form the browser chose not to open (an unsupported scheme, a web page naming a local
    /// file); `reason` says why.
    Refused {
        url: String,
        reason: String,
    },
    /// The server's certificate could not be verified (D81): `host` is the name that was checked,
    /// `reason` is TLS's own account of it, and `fingerprint` is the certificate it was refused for —
    /// the one the page is about, which an acceptance binds to (D170). The one failure the user may
    /// overrule; `overridable` is false for a host with a live HSTS entry: RFC 6797 12.1 gives the
    /// user no recourse there, so its page carries no "Continue anyway".
    Certificate {
        url: String,
        host: String,
        reason: String,
        overridable: bool,
        fingerprint: Option<[u8; 32]>,
    },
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
            LoadError::Download { path, detail } => {
                write!(f, "could not save download to {path}: {detail}")
            }
            LoadError::FileUnreadable { path, detail } => {
                write!(f, "could not read file {path}: {detail}")
            }
            LoadError::BadUrl { input } => write!(f, "{input:?} is not a valid address"),
            LoadError::Refused { url, reason } => write!(f, "{url}: {reason}"),
            LoadError::Certificate {
                url, host, reason, ..
            } => {
                write!(
                    f,
                    "the certificate for {host} could not be verified ({url}): {reason}"
                )
            }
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

#[cfg(feature = "net")]
impl From<meow_net::NetError> for LoadError {
    fn from(e: meow_net::NetError) -> Self {
        use meow_net::NetError as N;
        // D81: a certificate failure is its own page, because it is the one a user may overrule.
        // Every other transport failure stays a connection error, which it could not help with.
        if let Some(failure) = meow_net::certificate_failure(&e) {
            // RFC 6797 12.1: a host that asked for https only has no recourse to a certificate
            // error, so its page must not offer "Continue anyway".
            let overridable = !meow_net::hsts_known(&failure.host);
            return LoadError::Certificate {
                url: failure.url,
                host: failure.host,
                reason: failure.reason,
                overridable,
                fingerprint: failure.fingerprint,
            };
        }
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
            N::Refused { url, reason } => LoadError::Refused { url, reason },
        }
    }
}
