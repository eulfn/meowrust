//! Bookmarks and visit history as TSV files under `$XDG_DATA_HOME/meowrust`, plus the generated
//! local pages that list them. Window-free so a test can use a temporary data home.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use meow_nav::view::BUILT_IN_STYLE;

/// The internal URL shown in the title bar for the generated bookmarks page.
pub const BOOKMARKS_URL: &str = "meow://bookmarks";
/// The internal URL shown in the title bar for the generated history page.
pub const HISTORY_URL: &str = "meow://history";
/// The internal URL shown in the title bar for the start page a new tab or a launch without a
/// target shows.
pub const START_URL: &str = "meow://start";
/// How many visits the history page shows, newest first.
pub const HISTORY_LIMIT: usize = 500;
/// How many bookmarks the start page links, newest first.
pub const START_BOOKMARKS: usize = 8;

const BOOKMARKS_FILE: &str = "bookmarks.tsv";
const HISTORY_FILE: &str = "history.tsv";

/// `$XDG_DATA_HOME` (or `~/.local/share` when unset), as the XDG spec defines it.
pub fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// One TSV record: who (URL), what (title) and when (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub time: String,
}

/// Files under one data home. `new` uses the process environment; tests pass a temp data home.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        Self::for_data_home(data_home())
    }

    pub fn for_data_home(home: impl AsRef<Path>) -> Self {
        Self {
            dir: home.as_ref().join("meowrust"),
        }
    }

    fn append(&self, file: &str, url: &str, title: &str) {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs().to_string())
            .unwrap_or_else(|_| "0".to_owned());
        let _ = fs::create_dir_all(&self.dir);
        let line = format!("{}\t{}\t{time}\n", cell(url), cell(title));
        let result = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join(file))
            .and_then(|mut f| f.write_all(line.as_bytes()));
        if let Err(e) = result {
            eprintln!("meow-shell: cannot write {file}: {e}");
        }
    }

    pub fn bookmark(&self, url: &str, title: &str) {
        self.append(BOOKMARKS_FILE, url, title);
    }

    pub fn record_visit(&self, url: &str, title: &str) {
        self.append(HISTORY_FILE, url, title);
    }

    /// All records of `file`, oldest first; malformed lines are skipped.
    fn read(&self, file: &str) -> Vec<Entry> {
        let Ok(text) = fs::read_to_string(self.dir.join(file)) else {
            return vec![];
        };
        text.lines()
            .filter_map(|line| {
                let mut cells = line.splitn(3, '\t');
                Some(Entry {
                    url: cells.next()?.to_owned(),
                    title: cells.next()?.to_owned(),
                    time: cells.next()?.to_owned(),
                })
            })
            .collect()
    }

    pub fn bookmarks(&self) -> Vec<Entry> {
        self.read(BOOKMARKS_FILE)
    }

    /// The last [`HISTORY_LIMIT`] visits, newest first.
    pub fn history(&self) -> Vec<Entry> {
        let all = self.read(HISTORY_FILE);
        let start = all.len().saturating_sub(HISTORY_LIMIT);
        all[start..].iter().rev().cloned().collect()
    }

    /// The best completion for what has been typed (`D84`): history and bookmarks, ranked by where the
    /// text matches — a URL that starts with it, then a title that does, then either containing it —
    /// and within a rank a bookmark before a visit-record and the newer record before the older.
    ///
    /// Reads this data home's two files and nothing else: the suggestion cannot send a request, so
    /// typing in the address bar cannot put anything on the network.
    pub fn complete(&self, typed: &str) -> Option<Entry> {
        let typed = typed.trim().to_lowercase();
        if typed.is_empty() {
            return None;
        }
        let mut best: Option<(u8, u8, std::cmp::Reverse<u64>, Entry)> = None;
        // Bookmarks first only as the tie-break rank; both lists are read newest-first where it matters.
        let ranked = self
            .bookmarks()
            .into_iter()
            .map(|entry| (entry, 0u8))
            .chain(self.history().into_iter().map(|entry| (entry, 1u8)));
        for (entry, kind) in ranked {
            let Some(rank) = match_rank(&typed, &entry) else {
                continue;
            };
            let time = entry.time.parse::<u64>().unwrap_or(0);
            let key = (rank, kind, std::cmp::Reverse(time));
            if best
                .as_ref()
                .is_none_or(|(rank, kind, time, _)| key < (*rank, *kind, *time))
            {
                best = Some((key.0, key.1, key.2, entry));
            }
        }
        best.map(|(_, _, _, entry)| entry)
    }

    /// A self-contained HTML list of absolute links: no sub-resources, scripts or network fetches.
    fn listing(title: &str, entries: &[Entry]) -> String {
        let mut html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>{BUILT_IN_STYLE}</head>\
             <body><h1>{title}</h1><ul>"
        );
        for entry in entries {
            let _ = write!(
                html,
                "<li><a href=\"{}\">{}</a> <small>{}</small></li>",
                attr(&entry.url),
                text(&entry.title),
                text(&entry.time)
            );
        }
        html.push_str("</ul></body></html>");
        html
    }

    pub fn bookmarks_page(&self) -> String {
        Self::listing("Bookmarks", &self.bookmarks())
    }

    pub fn history_page(&self) -> String {
        Self::listing("History", &self.history())
    }

    /// The start page: a search box that GETs the DuckDuckGo HTML endpoint the address bar already
    /// searches through, and the [`START_BOOKMARKS`] most recent bookmarks as links. Generated here
    /// and never fetched: a new tab and a launch without a target show it from memory.
    pub fn start_page(&self) -> String {
        let mut html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Start</title>{BUILT_IN_STYLE}</head>\
             <body><h1>meow</h1><form method=\"get\" action=\"{}\">\
             <input type=\"search\" name=\"q\" placeholder=\"Search the web\" autofocus>\
             <button type=\"submit\">Search</button></form>",
            attr(meow_nav::SEARCH_URL)
        );
        let all = self.bookmarks();
        let start = all.len().saturating_sub(START_BOOKMARKS);
        let recent: Vec<&Entry> = all[start..].iter().rev().collect();
        if !recent.is_empty() {
            html.push_str("<h2>Bookmarks</h2><ul>");
            for entry in recent {
                let _ = write!(
                    html,
                    "<li><a href=\"{}\">{}</a></li>",
                    attr(&entry.url),
                    text(&entry.title)
                );
            }
            html.push_str("</ul>");
        }
        html.push_str("</body></html>");
        html
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

/// Where `typed` (already lowercased) matches `entry`, best first: the URL starts with it, the title
/// starts with it, the URL contains it, the title contains it. `None` when neither mentions it.
fn match_rank(typed: &str, entry: &Entry) -> Option<u8> {
    let url = entry.url.to_lowercase();
    let title = entry.title.to_lowercase();
    if url.starts_with(typed) {
        Some(0)
    } else if title.starts_with(typed) {
        Some(1)
    } else if url.contains(typed) {
        Some(2)
    } else if title.contains(typed) {
        Some(3)
    } else {
        None
    }
}

/// TSV cells cannot contain tabs or newlines; drop them rather than corrupt the record.
fn cell(s: &str) -> String {
    s.chars()
        .map(|c| {
            if matches!(c, '\t' | '\r' | '\n') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn attr(s: &str) -> String {
    text(s).replace('\'', "&#39;")
}
