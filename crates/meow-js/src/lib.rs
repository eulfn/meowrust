//! JavaScript for a document (M6, D25): one rquickjs Runtime+Context per document, a small DOM over
//! blitz-dom, and the page's `<script>`s run in order. A bad script is a logged error, never a panic or hang.
//!
//! The engine outlives the scripts (D27): [`Js::start`] hands it back so the shell can feed it events and
//! timer ticks. While it runs, the page's `BaseDocument` is swapped into the engine's `Rc` ([`Js::enter`]).

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig, LocalName, NodeData, NodeId, QualName, ns};
use blitz_traits::navigation::NavigationOptions;
use rquickjs::{
    ArrayBuffer, CatchResultExt, Coerced, Context, Ctx, Error, Function, Object, Runtime,
};

mod canvas;
mod canvas_text;
mod idb_disk;
mod modules;
mod socket;
/// The temp-dir guard the tests use: one file in `tests/common`, compiled here too so the unit tests
/// drop their directories the way the integration tests do.
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod test_common;
mod worker;

/// Heap ceiling for one document's runtime; a script past it gets an "out of memory" exception.
pub const MEMORY_LIMIT: usize = 64 << 20;
/// Wall-clock budget for one script (and for the microtasks it queued); past it the script is interrupted.
pub const SCRIPT_BUDGET: Duration = Duration::from_secs(2);
/// The most JS time a page can have banked outside a sliced load. Each call's
/// [`SCRIPT_BUDGET`] is clamped to what is left of it.
pub const PAGE_BUDGET: Duration = Duration::from_secs(5);
/// Heavy pages run their scripts to the end: a sliced load may spend this much, while bounding a
/// long queue of scripts that each stay inside their own interrupt budget. It is not a measured
/// need — the ~5 s BBC News load was cut by the old page cap, so its real time is unknown.
const LOAD_BUDGET: Duration = Duration::from_secs(30);
/// How much of the page's spent budget comes back per unit of idle time (FR4): a page that has used its
/// burst earns a quarter of a second of JS per second it is not running, so a long-lived page keeps
/// answering events and timers, while a script that runs back to back still hits the burst cap, and one
/// that never idles is held to the cap.
pub const PAGE_REFILL: f64 = 0.25;
/// A hidden tab earns nothing at all: no idle top-up (D129/FR4). A busy-looping background tab otherwise
/// burns about 2.5% of a core for as long as it stays hidden, because the refill lets it spin again as soon
/// as its budget runs out. Hidden is not frozen, but nothing is added: whatever is delivered to the page —
/// a `fetch()` settling, an event — runs only while its page budget has time left, and a timer only while
/// the tab is still the active one (only the active tab is ticked). Once the 5 s page budget is spent
/// nothing in it runs until it is shown, and showing it earns the visible rate again from that moment. The
/// visible rate and the 2 s script / 5 s page budgets are unchanged.
pub const PAGE_REFILL_HIDDEN: f64 = 0.0;

/// Largest string one `setHtml`/`setText`/`setAttr`/`setStyle` call may hand to Blitz (J2). A bigger
/// input throws a `RangeError` before the copy: a native call runs outside the JS interrupt, so it
/// could otherwise outrun the whole budget.
pub const MAX_STRING_BYTES: usize = 1 << 20;
/// Longest page-controlled log line kept in `Js::errors` or written to stderr (D166). The cut marker
/// is inside this bound, so an error already cut here is not cut again when `start` logs it.
pub const MAX_LOG_BYTES: usize = 4096;
/// Appended in place of the tail of a line over [`MAX_LOG_BYTES`].
const LOG_CUT: &str = "...(cut)";
/// How many of the newest errors one document keeps; the shell never drains them in production.
const MAX_ERRORS: usize = 64;
/// Largest string one `setHtml` (`innerHTML`) call may hand to Blitz (S7). Blitz's parse was
/// superlinear in the elements: `<i></i>` x n took 5.3 s at 28 KB and 22.9 s at 56 KB (debug), so this
/// is far below [`MAX_STRING_BYTES`]. The parse is now cut at the script deadline ([`HTML_PIECE`]); the
/// cap still bounds what one call can build.
pub const MAX_HTML_BYTES: usize = 16 << 10;
/// Largest selector, class list or tag name one query or collection read may hand to Blitz. Parsing
/// and matching a selector runs inside one native call, which the script interrupt cannot stop, so the
/// cost must be bounded by the input alone: a class list of repeated tokens otherwise costs tokens x
/// class tokens x nodes, and a page froze every tab with one read of `'a '.repeat(8e6)`.
pub const MAX_SELECTOR_BYTES: usize = 4 << 10;
/// Text bytes a document's scripts may hand to Blitz in total (J3); the 64 MiB JS heap does not cover
/// the native memory Blitz copies page text into.
pub const DOM_TEXT_BYTES: usize = 64 << 20;
/// Nodes a document's scripts may create in total (J3).
pub const DOM_NODES: usize = 200_000;
/// Largest DOM name a script may use — a tag, an attribute or a CSS property (J3). Blitz keeps each
/// name as an atom and stylo keeps custom property names, outside the JS heap the text budget covers,
/// so an uncharged name is native memory a script could grow without limit. Far past any real name.
const MAX_NAME_BYTES: usize = 1 << 10;

/// The most a page may keep in `window.name`, in bytes (2 KiB). Browsers have no formal limit; this
/// is the whole cost a page can add to its tab — a write is a plain native, not `native_write!`, so
/// it charges no DOM budget, and a value past the cap is truncated at a character boundary rather
/// than refused (`setWindowName` below).
pub const MAX_WINDOW_NAME_BYTES: usize = 2 << 10;

/// The largest viewport offset a script's scroll request may name, and the bound a coalesced sum is
/// held to: the same `1e9` the shell clamps a scroll offset to. Nothing past it can be a real offset,
/// and it is what keeps two finite requests from summing to an infinity before the shell sees them.
pub const MAX_SCROLL_OFFSET: f64 = 1e9;

/// `name` cut to [`MAX_WINDOW_NAME_BYTES`] on a character boundary, the value `window.name` stores.
fn truncate_window_name(name: &str) -> &str {
    &name[..name.floor_char_boundary(MAX_WINDOW_NAME_BYTES)]
}

/// A browsing context's `window.name` and the schemeful site of the document it belongs to: its
/// scheme beside the site ([`meow_net::site_of`]'s registrable domain). The shell hands one cell to
/// every document a tab builds, so the name outlives a navigation within the schemeful site — but a
/// page on one site must not leave a value the next site reads, so the site travels beside the value
/// and a navigation to another schemeful site starts the name over. The scheme is part of the key:
/// `http://example.com` must not read a name `https://example.com` wrote, where a network attacker's
/// http page of the same host would get it.
#[derive(Default)]
pub struct WindowName {
    pub name: RefCell<String>,
    pub site: RefCell<Option<(String, String)>>,
}

/// Largest buffer one random-source native call fills: the Web Crypto `getRandomValues` quota, so a
/// page cannot ask for an unbounded read. A bigger request is refused with a `QuotaExceededError`.
pub const RANDOM_MAX: usize = 65536;

/// `localStorage` quota, per origin: 5 MiB of key and value text. Past it `setItem` throws a
/// `QuotaExceededError`, and [`storeSave`] refuses a file bigger than this (the same number, in one
/// place, so the two can never drift).
pub const STORAGE_QUOTA: usize = 5 << 20;

/// The shortest gap between two polls of the origin file for another tab's `localStorage` writes: a
/// page's event loop can wake hundreds of times a second, and a poll reads and parses the file.
pub const STORAGE_POLL_GAP: Duration = Duration::from_millis(500);

/// How long a store file must have stood unchanged before it was read for its size and modification
/// time to vouch for it: past this, any later write moves the time even on a file system that
/// keeps it to the second (or two).
const STORAGE_SETTLED: Duration = Duration::from_secs(3);

/// `localStorage` quota, total across every origin: 10 MiB on disk. A page can name many origins
/// (`a1.`, `a2.` …), so without a total cap script navigation can fill the disk (S13). Past it
/// `setItem` throws a `QuotaExceededError` and stores nothing, and [`storeSave`] refuses to grow a
/// file; shrinking a file is always allowed, so a page can still clear what it already wrote.
pub const STORAGE_TOTAL_QUOTA: usize = 10 << 20;
/// Most `el.click()`s that may wait in the engine's queue: a listener that clicks other elements
/// queues more before the next tick, and the shell plays at most one batch per tick, so without this
/// bound a page could grow the queue while the window thread is busy (review of ac8b4f6, blocker 2).
const MAX_PENDING_CLICKS: usize = 16;

/// Most `form.submit()`s that may wait in the engine's queue, for the same reason as
/// [`MAX_PENDING_CLICKS`]: a submit navigates, so a handful is all that can matter, and a page that
/// submits in a loop must not grow it while the shell is busy.
const MAX_PENDING_FORMS: usize = 16;

/// Most scroll boxes whose own scroll may wait in the engine's queue, for the same reason as
/// [`MAX_PENDING_CLICKS`]: the shell takes the queue once per tick, and each box holds one entry however
/// often a script scrolls it.
const MAX_PENDING_BOX_SCROLLS: usize = 64;

/// Most scripts a page may add by script and have run (M6): a script that adds a script that adds a script
/// would otherwise run until the page's JS budget ran out, every pass.
pub const MAX_ADDED_SCRIPTS: usize = 256;

/// How many external `<script src>` one parsed page may fetch, and how many body bytes together
/// (D175): a page can name as many script tags as it has nodes and each body may be meow-net's 32 MiB,
/// so 300 of them would hold ~10 GiB at once — every body is kept until the scripts have run — and the
/// OOM abort kills the tab. Past either budget a script fails like a failed fetch, with the budget
/// named in the error, and the page goes on.
pub const MAX_EXTERNAL_SCRIPTS: usize = MAX_ADDED_SCRIPTS;
pub const MAX_EXTERNAL_BYTES: usize = 32 << 20;

/// One deadline for a page's whole external-script batch (D175): the fetches run inside `build_page`,
/// on the window thread, so without it N stalled scripts hold the window for ceil(N/6) x one fetch
/// timeout and Esc cannot reach it. Past the deadline the workers take no new script; one already in
/// flight still finishes, and the rest fail with the deadline named.
pub const SCRIPT_BATCH_TIMEOUT: Duration = Duration::from_secs(15);

/// Bytes a storage file is counted as, at least: one tiny file still takes a block and an inode, so
/// counting only its logical size let a chain of origins fill the disk far past the cap (S13/R4).
/// Every file counts as this floor or its real size, whichever is larger.
const STORAGE_FILE_FLOOR: u64 = 4096;

thread_local! {
    /// A test seam: [`set_storage_dir`] points `localStorage` at a temporary directory, so a test
    /// run never writes into the real data directory.
    static STORAGE_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// The cookie jar `document.cookie` reads and writes, as [`set_cookie_provider`] installed it on
    /// this thread; `None` and the getter reads `""` and a write is dropped.
    static COOKIE_PROVIDER: Cell<Option<CookieProvider>> = const { Cell::new(None) };
}

/// The cookie jar behind `document.cookie`: `read` gives a document's cookie string for its URL, and
/// `write` files one `document.cookie = value` write from it. The shell installs the network crate's
/// jar (`meow_net::document_cookie` and `meow_net::set_document_cookie`); this crate never reaches for
/// the jar itself, so a document the shell did not hand one to (the debug tool, a test) has none.
#[derive(Clone, Copy, Debug)]
pub struct CookieProvider {
    pub read: fn(&str) -> String,
    pub write: fn(&str, &str),
}

/// Install the cookie jar `document.cookie` uses on this thread, or take it away with `None`. The shell
/// calls this once on the window thread at startup, before any document is built, as it calls
/// [`set_storage_dir`].
pub fn set_cookie_provider(provider: Option<CookieProvider>) {
    COOKIE_PROVIDER.with(|p| p.set(provider));
}

/// The installed jar, if any, and only for a document whose loaded URL is http(s): an opaque document
/// (`data:`, `file:`, `about:`, `blob:`) has no cookies of its own, so it reads `""` and writes nowhere.
fn cookie_provider_for(url: &url::Url) -> Option<CookieProvider> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    COOKIE_PROVIDER.with(Cell::get)
}

/// Whether the desktop prefers a dark colour scheme (D90): `matchMedia('(prefers-color-scheme: …)')`
/// answers from this. The shell sets it from the same value it renders with (D67) whenever that
/// changes, so a page and the window cannot disagree.
static PREFERS_DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bumped by [`set_prefers_dark`]. A document that sees a new value on its next [`Js::tick`] walks
/// the `MediaQueryList`s its page made, so the `change` events fire on the event loop and never
/// inside the caller that changed the scheme.
static SCHEME_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Tell the prelude whether the desktop prefers dark, for `prefers-color-scheme`. A query evaluates
/// the value live rather than at construction, so a later call is visible to the next `matches` read;
/// a document that already made `MediaQueryList`s hears `change` on its next tick.
pub fn set_prefers_dark(dark: bool) {
    PREFERS_DARK.store(dark, std::sync::atomic::Ordering::Relaxed);
    SCHEME_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Point `localStorage` at `dir`, or turn storage off with `None`. The shell calls this with the
/// profile's storage directory (S1: an absolute data home); nothing in this crate reads the
/// environment to find one, so `None` stays `None` and storage is a no-op.
pub fn set_storage_dir(dir: Option<PathBuf>) {
    STORAGE_DIR.with(|d| *d.borrow_mut() = dir);
}

/// Where `localStorage` keeps its files: [`set_storage_dir`]'s value, or `None` and storage is a no-op.
/// The directory is the shell's decision (S1), never this module's guess from the environment.
fn storage_dir() -> Option<PathBuf> {
    STORAGE_DIR.with(|d| d.borrow().clone())
}

/// The file one origin's `localStorage` lives in; `None` when there is no data directory at all.
fn storage_path(origin: &str) -> Option<PathBuf> {
    Some(storage_dir()?.join(format!("{}.json", origin_file(origin))))
}

/// How many kept copies of one unreadable store file survive: the newest two. Without a bound the
/// `.aside-N` copies grow without limit — the storage quota counts only `*.json`, so it never sees them
/// (39c12b1 review) — and keeping the one before the newest means a hand recovery still has an earlier
/// state if the newest is not the copy wanted.
const KEPT_ASIDES: usize = 2;

/// The aside copies of `path`, oldest generation first: `.aside` is generation 0 and `.aside-N` is `N`.
fn asides_of(path: &Path) -> Vec<(usize, PathBuf)> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut copies: Vec<(usize, PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().into_owned();
            let rest = file.strip_prefix(&format!("{name}.aside"))?;
            let generation = match rest {
                "" => 0,
                rest => rest.strip_prefix('-')?.parse::<usize>().ok()?,
            };
            Some((generation, dir.join(file)))
        })
        .collect();
    copies.sort_by_key(|(generation, _)| *generation);
    copies
}

/// Where an unreadable store file is kept: `<file>.aside`, or one generation past the highest copy
/// already there, so a second keep cannot destroy the first (65be427 after-promotion 3) and the
/// generation order is creation order.
fn aside_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default();
    let generation = asides_of(path)
        .last()
        .map_or(0, |(generation, _)| generation + 1);
    let mut aside = name.to_os_string();
    if generation == 0 {
        aside.push(".aside");
    } else {
        aside.push(format!(".aside-{generation}"));
    }
    path.with_file_name(aside)
}

/// Keep only the newest [`KEPT_ASIDES`] aside copies of `path`, oldest first. Best effort: a copy that
/// cannot be removed costs disk, never the page.
fn prune_asides(path: &Path) {
    let copies = asides_of(path);
    let excess = copies.len().saturating_sub(KEPT_ASIDES);
    for (_, old) in copies.into_iter().take(excess) {
        let _ = std::fs::remove_file(old);
    }
}

/// The stored JSON for `origin`, or `None` when the file is missing, unreadable, or records a
/// different origin. The file's first line is the origin it belongs to (S13): the file name is the
/// escaped origin (or, for a very long one, a prefix and a hash of it), so this is what makes a
/// collision, a renamed file or a planted one unreadable rather than another origin's data.
/// The store file this document may write — its origin and path — or `None` when it must not have one:
/// no data directory, an opaque origin (`about:`, `blob:`, `data:`; [`OPAQUE_ORIGIN`]), or a document
/// the caller built with no address of its own (`persistent` false). A document with no store keeps its
/// `localStorage` in the prelude's map for as long as it lives, which is what a browser does for an
/// opaque origin: it starts empty, cannot read another document's keys, and nothing reaches the disk
/// (01-opaque-document-store).
fn store_file(url: &url::Url, persistent: bool) -> Option<(String, PathBuf)> {
    if !persistent {
        return None;
    }
    let origin = storage_origin(url);
    if origin == OPAQUE_ORIGIN {
        return None;
    }
    storage_path(&origin).map(|path| (origin, path))
}

fn read_storage(path: &Path, origin: &str) -> Option<String> {
    // The same bound as a save: a planted file over the quota is not read into memory.
    let text = String::from_utf8(read_store_bytes(path).ok()?).ok()?;
    let (stored, items) = text.split_once('\n')?;
    (stored == origin).then(|| items.to_owned())
}

fn keep_aside(path: &Path) -> std::io::Result<()> {
    std::fs::rename(path, aside_path(path))?;
    prune_asides(path);
    Ok(())
}

type StoreEntries = Vec<(String, String)>;

fn read_store_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::{Error, ErrorKind, Read};

    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(STORAGE_TOTAL_QUOTA as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > STORAGE_TOTAL_QUOTA {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "storage file exceeds quota",
        ));
    }
    Ok(bytes)
}

/// Keep `path` aside, but only while it still holds `bytes`. The compare and the rename are two steps,
/// so this narrows the window another tab could save in; it does not close it, and a file that changed
/// is refused with `WouldBlock` instead of being kept aside under the wrong bytes.
fn keep_store_if_unchanged(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if read_store_bytes(path)? != bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "storage file changed before it could be kept aside",
        ));
    }
    keep_aside(path)
}

/// Even `clear()` must preserve a broken or foreign store: it is kept aside, never refused for ever.
/// A file this module could not have written — over the total quota, or one the process may not read —
/// is kept aside without the compare, since there are no readable bytes to compare; refusing it left
/// every `setItem` of that origin throwing while each tick read the file again. A readable file that
/// is not this origin's live JSON is compared and then kept aside, and a transient read error is still
/// refused, so the next tick retries it.
fn storage_before_write(path: &Path, origin: &str) -> std::io::Result<Option<StoreEntries>> {
    let bytes = match read_store_bytes(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::InvalidData | std::io::ErrorKind::PermissionDenied
            ) =>
        {
            return match keep_aside(path) {
                Ok(()) => Ok(None),
                Err(_) => Err(e),
            };
        }
        Err(e) => return Err(e),
    };
    if let Ok(text) = std::str::from_utf8(&bytes)
        && let Some((stored, items)) = text.split_once('\n')
        && stored == origin
        && let Some(entries) = json_entries(items)
    {
        return Ok(Some(entries));
    }
    keep_store_if_unchanged(path, &bytes)?;
    Ok(None)
}

/// One document's `localStorage`: the origin, its file, and the map the page reads and writes. The
/// prelude used to keep this map and re-read, re-parse and re-write the whole file on every change; this
/// owns it instead, so a change is a map update and one dirty bit. The file is written at most once a
/// second from [`Js::tick`] and once when the engine is dropped.
#[derive(Default)]
struct Storage {
    origin: String,
    path: Option<PathBuf>,
    entries: Vec<(String, String)>,
    loaded: bool,
    dirty: bool,
    last_flush: Option<Instant>,
    /// When a write was last tried, landed or not: a dirty store asks to wake a second after it, so a
    /// write that keeps failing retries once a second instead of spinning the loop.
    last_attempt: Option<Instant>,
    /// The origin file was missing at the last poll: the next poll skips the read until it exists.
    missing: bool,
    /// The file's size and modification time when a poll last failed to read or parse it, kept only
    /// when the stamp had stood still for [`STORAGE_SETTLED`]: a fresher file is read again, so a
    /// same-stamp replacement cannot hide behind it.
    unreadable: Option<(u64, std::time::SystemTime)>,
    /// Keys changed or removed since the last write, merged over whatever another tab wrote meanwhile.
    touched: Vec<String>,
    /// A `clear()` empties the file whatever another tab wrote; it wins over the merge.
    cleared: bool,
    /// A batched write the merge refused for the quota, worded for the page's console; the next tick
    /// or drop logs it once.
    dropped: Option<String>,
    /// Key and value bytes, what [`STORAGE_QUOTA`] counts.
    bytes: usize,
    /// Set when the page's first `storage` listener asks `watchStorage`: each tick then polls the
    /// origin's file for another tab's writes.
    watching: bool,
    /// The origin file's entries as this tab last saw them: read at [`init`](Self::init), replaced by
    /// each poll, and left behind a successful flush so a change that lands with that flush is still
    /// diffed instead of being folded into the map silently.
    seen: Vec<(String, String)>,
    /// Keys this tab wrote since the last poll: the poll skips those as its own writes, but a key
    /// another tab changed afterwards still looks like a change.
    owned: HashSet<String>,
    /// The last write was a clear, which removed every key at once; the poll skips those removals
    /// until the file has been read back, then forgets them.
    clear_owned: bool,
    /// When the last poll looked at the file: the next waits [`STORAGE_POLL_GAP`].
    last_poll: Option<Instant>,
    /// The file's size and modification time when a poll last read it, kept only when the file had
    /// already stood unchanged for [`STORAGE_SETTLED`]: a later poll that finds both unchanged skips
    /// the read.
    settled: Option<(u64, std::time::SystemTime)>,
}

impl Storage {
    /// Bind the map to the document's store on first use. A document with no store file (opaque origin,
    /// no data directory) keeps an in-memory map with `path` `None`.
    fn init(&mut self, origin: String, path: Option<PathBuf>) {
        if self.loaded {
            return;
        }
        self.origin = origin;
        self.path = path;
        self.loaded = true;
        if let Some(path) = &self.path {
            self.seen = read_storage(path, &self.origin)
                .as_deref()
                .and_then(json_entries)
                .unwrap_or_default();
        }
    }

    fn get(&self, key: &str) -> Option<String> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    }

    fn keys(&self) -> Vec<String> {
        self.entries.iter().map(|(k, _)| k.clone()).collect()
    }

    /// Insert or replace `key`, refusing past [`STORAGE_QUOTA`] or the total cap when `enforce` is true.
    /// A first write is attempted now, so the `setItem` that hits an unwritable directory still throws;
    /// later writes wait for [`Js::tick`] or drop. `false` means the quota refused it, and nothing changed.
    fn set(
        &mut self,
        key: String,
        value: String,
        enforce: bool,
        flush_now: bool,
    ) -> std::io::Result<bool> {
        let old = self
            .entries
            .iter()
            .position(|(k, _)| k == &key)
            .map(|i| (i, self.entries[i].1.clone()));
        let old_bytes = old.as_ref().map_or(0, |(_, v)| key.len() + v.len());
        let was_dirty = self.dirty;
        if let Some((i, _)) = &old {
            self.entries[*i].1 = value;
        } else {
            self.entries.push((key.clone(), value));
        }
        let new = self.entries.iter().position(|(k, _)| k == &key);
        self.bytes = self.bytes - old_bytes
            + self.entries[new.unwrap()].0.len()
            + self.entries[new.unwrap()].1.len();
        let refused = enforce
            && (self.bytes > STORAGE_QUOTA
                || self
                    .path
                    .as_ref()
                    .is_some_and(|path| !storage_fits(path, &self.origin, self.json_len())));
        if refused {
            self.rollback(key, old, was_dirty);
            return Ok(false);
        }
        self.touched.push(key.clone());
        self.owned.insert(key.clone());
        self.dirty = was_dirty || flush_now;
        if flush_now
            && self.last_flush.is_none()
            && let Err(e) = self.flush(true, Instant::now())
        {
            self.touched.pop();
            self.owned.remove(&key);
            self.rollback(key, old, was_dirty);
            return Err(e);
        }
        Ok(true)
    }

    fn rollback(&mut self, key: String, old: Option<(usize, String)>, was_dirty: bool) {
        match old {
            Some((i, value)) => self.entries[i].1 = value,
            None => {
                self.entries.retain(|(k, _)| k != &key);
            }
        }
        self.bytes = self.entries.iter().map(|(k, v)| k.len() + v.len()).sum();
        self.dirty = was_dirty;
    }

    /// Remove `key`; `flush_now` is true for a page change, so the first write still throws on an
    /// unwritable directory.
    fn remove(&mut self, key: &str, flush_now: bool) -> std::io::Result<()> {
        let old = self
            .entries
            .iter()
            .position(|(k, _)| k == key)
            .map(|i| (i, self.entries[i].1.clone()));
        let was_dirty = self.dirty;
        if let Some((i, value)) = &old {
            self.entries.remove(*i);
            self.bytes -= key.len() + value.len();
        }
        self.touched.push(key.to_owned());
        self.owned.insert(key.to_owned());
        self.dirty = was_dirty || flush_now;
        if flush_now
            && self.last_flush.is_none()
            && let Err(e) = self.flush(true, Instant::now())
        {
            if let Some((i, value)) = old {
                self.entries.insert(i, (key.to_owned(), value));
                self.bytes += key.len() + self.entries[i].1.len();
            }
            self.touched.pop();
            self.owned.remove(key);
            self.dirty = was_dirty;
            return Err(e);
        }
        Ok(())
    }

    /// Empty the map; `flush_now` as in [`set`](Self::set).
    fn clear(&mut self, flush_now: bool) -> std::io::Result<()> {
        let was_dirty = self.dirty;
        let old = std::mem::take(&mut self.entries);
        // Every key this map had is now gone by this tab's own write, so the poll must not report
        // those removals as another tab's; the file the poll reads back is what proves the clear.
        self.owned.extend(old.iter().map(|(key, _)| key.clone()));
        self.clear_owned = true;
        let old_bytes = self.bytes;
        self.bytes = 0;
        self.cleared = true;
        self.touched.clear();
        self.dirty = true;
        if flush_now
            && self.last_flush.is_none()
            && let Err(e) = self.flush(true, Instant::now())
        {
            self.entries = old;
            self.bytes = old_bytes;
            self.cleared = false;
            self.dirty = was_dirty;
            return Err(e);
        }
        Ok(())
    }

    /// Write the map when it changed: at most once a second unless `force` (drop). Returns whether a
    /// write happened. A failed write leaves the map dirty, so the next tick retries it.
    fn flush(&mut self, force: bool, now: Instant) -> std::io::Result<bool> {
        let Some(path) = self.path.clone() else {
            return Ok(false);
        };
        if !self.dirty {
            return Ok(false);
        }
        if !force
            && self
                .last_flush
                .is_some_and(|last| now.saturating_duration_since(last) < Duration::from_secs(1))
        {
            return Ok(false);
        }
        let previous_flush = self.last_flush;
        self.last_attempt = Some(now);
        let file = storage_before_write(&path, &self.origin)?;
        self.last_flush = Some(now);
        // clear() already emptied the map; what follows it is exactly what must be written, and
        // clearing the map again here would throw those new values away (D181 review blocker 2).
        if !self.cleared {
            self.entries = self.merge_with_file(&path, file);
            self.bytes = self.entries.iter().map(|(k, v)| k.len() + v.len()).sum();
        }
        let contents = format!("{}\n{}", self.origin, json_object(&self.entries));
        if let Err(e) = write_atomic(&path, &contents) {
            // A failed first write must not look like a completed batch: leave last_flush untouched so
            // the next setItem tries (and throws) again instead of reporting a write that never landed.
            self.last_flush = previous_flush;
            return Err(e);
        }
        self.dirty = false;
        self.touched.clear();
        self.cleared = false;
        // A clean store that is not listening does not poll, so it needs no record of what it wrote.
        // A listening store keeps that record until its poll has read the file back and told the
        // difference between its own writes and another tab's changes from the flush that carried both.
        if !self.watching {
            self.owned.clear();
            self.clear_owned = false;
        }
        Ok(true)
    }

    /// The map to write: another tab may have saved keys since this one loaded, and its keys are kept.
    /// Only this tab's touched keys are laid over that file — the last write per key, in one pass —
    /// so a batched write cannot erase them (P2-3) and 20 000 writes of one key stay one merge. A key
    /// that would push the merged file past [`STORAGE_QUOTA`] or the all-origin total keeps the file's
    /// entry and is recorded in [`Storage::dropped`]; removals always apply. A file this origin cannot
    /// read or parse leaves the local map as it is.
    fn merge_with_file(&mut self, path: &Path, file: Option<StoreEntries>) -> StoreEntries {
        let merged = file.unwrap_or_else(|| self.entries.clone());
        // Keep one entry per key, at its last write in the batch: an earlier write to the same key is
        // overwritten by that one anyway, and re-copying the store for each of them froze the window.
        let mut seen = HashSet::new();
        let mut keys: Vec<&str> = self
            .touched
            .iter()
            .rev()
            .filter(|key| seen.insert(key.as_str()))
            .map(|key| key.as_str())
            .collect();
        keys.reverse();
        // b98910f review: a scan of the local map and the file for every touched key was
        // O(keys x entries) — 20 000 keys over a 20 000-entry file paid 4 x 10^8 comparisons on the
        // window tick. Index both for the pass instead: two lookups per key. `by_key` borrows the
        // local map, `at` the file's, and neither is mutated until the loop ends, so replacements
        // and removals are staged by position and applied once. `or_insert` keeps the first entry
        // for a key, as the scans did.
        let mut by_key: HashMap<&str, &str> = HashMap::with_capacity(self.entries.len());
        for (k, v) in &self.entries {
            by_key.entry(k.as_str()).or_insert(v.as_str());
        }
        let mut at: HashMap<&str, usize> = HashMap::with_capacity(merged.len());
        for (i, (k, _)) in merged.iter().enumerate() {
            at.entry(k.as_str()).or_insert(i);
        }
        let mut gone = vec![false; merged.len()];
        let mut replaced: Vec<Option<(String, String)>> = vec![None; merged.len()];
        let mut appended: Vec<(String, String)> = Vec::new();
        // The file's live entries: appends raise it, removals lower it, and a comma is written for
        // an append exactly when the file still has an entry (as the physical vector used to say).
        let mut live = merged.len();
        let others = storage_total(path);
        let mut bytes: usize = merged.iter().map(|(k, v)| k.len() + v.len()).sum();
        let mut json = json_object_len(&merged);
        let mut dropped = false;
        for key in keys {
            merge_compared();
            let value = by_key.get(key).copied();
            merge_compared();
            let position = at.get(key).copied();
            match (position, value) {
                (None, None) => {}
                (None, Some(value)) => {
                    let entry = json_entry_len(key, value);
                    let candidate_bytes = bytes + key.len() + value.len();
                    let candidate_json = json + entry + usize::from(live > 0);
                    if candidate_bytes > STORAGE_QUOTA
                        || !fits_total(others, candidate_json, &self.origin)
                    {
                        dropped = true;
                        continue;
                    }
                    bytes = candidate_bytes;
                    json = candidate_json;
                    live += 1;
                    appended.push((key.to_owned(), value.to_owned()));
                }
                (Some(i), None) => {
                    let (k, v) = &merged[i];
                    gone[i] = true;
                    live -= 1;
                    bytes -= k.len() + v.len();
                    json -= json_entry_len(k, v) + usize::from(live > 0);
                }
                (Some(i), Some(value)) => {
                    let old = json_entry_len(&merged[i].0, &merged[i].1);
                    let entry = json_entry_len(key, value);
                    let candidate_bytes =
                        bytes - merged[i].0.len() - merged[i].1.len() + key.len() + value.len();
                    let candidate_json = json - old + entry;
                    if candidate_bytes > STORAGE_QUOTA
                        || !fits_total(others, candidate_json, &self.origin)
                    {
                        dropped = true;
                        continue;
                    }
                    bytes = candidate_bytes;
                    json = candidate_json;
                    replaced[i] = Some((key.to_owned(), value.to_owned()));
                }
            }
        }
        if dropped {
            self.dropped =
                Some("meow-js: storage: a batched write over the quota was dropped".to_owned());
        }
        // Survivors keep the file's order with their replacement (or not), then the appended keys in
        // batch order — exactly what removing and pushing during the loop produced.
        let mut out = Vec::with_capacity(live);
        for (i, (k, v)) in merged.into_iter().enumerate() {
            if gone[i] {
                continue;
            }
            out.push(replaced[i].take().unwrap_or((k, v)));
        }
        out.extend(appended);
        out
    }

    /// The page added its first `storage` listener: start polling the origin file on each clean tick.
    /// A clean store adopts the file as its map and snapshot (so changes before the listener does not
    /// fire); a dirty store keeps its snapshot, and the pending write plus the file's other changes
    /// are resolved together by the next flush and poll.
    fn watch(&mut self) {
        self.watching = true;
        let Some(path) = self.path.clone() else {
            return;
        };
        let file = read_storage(&path, &self.origin)
            .as_deref()
            .and_then(json_entries)
            .unwrap_or_default();
        if !self.dirty {
            self.entries = file.clone();
            self.bytes = self
                .entries
                .iter()
                .map(|(key, value)| key.len() + value.len())
                .sum();
        }
        self.seen = if self.dirty && !self.seen.is_empty() {
            self.seen.clone()
        } else {
            file
        };
    }

    /// Poll the origin file for another tab's writes: diff its entries against the last-seen snapshot,
    /// merge the changed keys into the map and return one `(key, old, new)` per changed key for the
    /// page's `storage` events. Keys this tab wrote since the last poll are its own writes and are
    /// skipped even when a flush in the same tick carried the file's other changes; a file that
    /// cannot be read is ignored, leaving the map and snapshot alone. Both sides are one pass over
    /// the file's bounded entries.
    fn poll(&mut self, now: Instant) -> Vec<(String, Option<String>, Option<String>)> {
        if !self.watching || self.dirty {
            return Vec::new();
        }
        let Some(path) = self.path.clone() else {
            return Vec::new();
        };
        if self
            .last_poll
            .is_some_and(|last| now.saturating_duration_since(last) < STORAGE_POLL_GAP)
        {
            return Vec::new();
        }
        self.last_poll = Some(now);
        let stamp = std::fs::metadata(&path)
            .ok()
            .and_then(|meta| Some((meta.len(), meta.modified().ok()?)));
        if stamp.is_some() && (stamp == self.settled || stamp == self.unreadable) {
            return Vec::new();
        }
        // A missing file stays missing until a write creates it, which gives it a stamp.
        if stamp.is_none() && self.missing {
            return Vec::new();
        }
        self.missing = stamp.is_none();
        // The stamp vouches for the file only once it had stood still long enough that a later write
        // must move its time; a fresher file is read again next time.
        self.settled = stamp
            .filter(|(_, modified)| modified.elapsed().is_ok_and(|age| age >= STORAGE_SETTLED));
        storage_polled();
        let Some(file) = read_storage(&path, &self.origin)
            .as_deref()
            .and_then(json_entries)
        else {
            // The failed read's stamp is trusted on `settled`'s rule: only once it had stood still
            // long enough that a later write must move its time.
            self.unreadable = stamp
                .filter(|(_, modified)| modified.elapsed().is_ok_and(|age| age >= STORAGE_SETTLED));
            return Vec::new();
        };
        self.unreadable = None;
        if file == self.seen {
            self.owned.clear();
            self.clear_owned = false;
            return Vec::new();
        }
        let file_at: HashMap<&str, &str> = file
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        let entries_at: HashMap<&str, &str> = self
            .entries
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        let own_only: HashSet<String> = self
            .owned
            .iter()
            .filter(|key| {
                entries_at.get(key.as_str()).is_some_and(|value| {
                    file_at
                        .get(key.as_str())
                        .is_some_and(|file_value| file_value == value)
                })
            })
            .cloned()
            .collect();
        let mut old_at: HashMap<&str, usize> = HashMap::with_capacity(self.seen.len());
        for (i, (key, _)) in self.seen.iter().enumerate() {
            old_at.entry(key.as_str()).or_insert(i);
        }
        let new_keys: HashSet<&str> = file.iter().map(|(key, _)| key.as_str()).collect();
        let mut changes: Vec<(String, Option<String>, Option<String>)> = Vec::new();
        for (key, value) in &file {
            if own_only.contains(key) {
                continue;
            }
            match old_at.get(key.as_str()) {
                Some(&i) if self.seen[i].1 == *value => {}
                Some(&i) => {
                    // A key this tab wrote and another tab then changed reports the tab's own
                    // value as the old one, not the older snapshot the other write superseded.
                    let old = if self.owned.contains(key) {
                        entries_at
                            .get(key.as_str())
                            .map(|entry_value| (*entry_value).to_owned())
                            .unwrap_or_else(|| self.seen[i].1.clone())
                    } else {
                        self.seen[i].1.clone()
                    };
                    changes.push((key.clone(), Some(old), Some(value.clone())));
                }
                None => changes.push((key.clone(), None, Some(value.clone()))),
            }
        }
        for (key, value) in &self.seen {
            if own_only.contains(key) || new_keys.contains(key.as_str()) {
                continue;
            }
            if self.clear_owned && self.owned.contains(key) {
                continue;
            }
            let old = if self.owned.contains(key) {
                entries_at
                    .get(key.as_str())
                    .map(|entry_value| (*entry_value).to_owned())
                    .unwrap_or_else(|| value.clone())
            } else {
                value.clone()
            };
            changes.push((key.clone(), Some(old), None));
        }
        let changed: HashMap<&str, Option<&str>> = changes
            .iter()
            .map(|(key, _, new)| (key.as_str(), new.as_deref()))
            .collect();
        let mut kept: HashSet<String> = HashSet::with_capacity(self.entries.len());
        let mut out: Vec<(String, String)> = Vec::with_capacity(self.entries.len() + changes.len());
        for (key, value) in std::mem::take(&mut self.entries) {
            match changed.get(key.as_str()) {
                Some(Some(new)) => {
                    kept.insert(key.clone());
                    out.push((key, (*new).to_owned()));
                }
                Some(None) => {}
                None => {
                    kept.insert(key.clone());
                    out.push((key, value));
                }
            }
        }
        for (key, _, new) in &changes {
            if let Some(value) = new
                && kept.insert(key.clone())
            {
                out.push((key.clone(), value.clone()));
            }
        }
        self.entries = out;
        self.bytes = self
            .entries
            .iter()
            .map(|(key, value)| key.len() + value.len())
            .sum();
        self.seen = file;
        self.owned.clear();
        self.clear_owned = false;
        changes
    }

    /// Take the refused-write message, if any, so a tick or a drop logs it once.
    fn take_dropped(&mut self) -> Option<String> {
        self.dropped.take()
    }

    /// Bytes [`json_object`] would produce, for the total cap (JSON syntax included, escapes not).
    fn json_len(&self) -> usize {
        2 + self
            .entries
            .iter()
            .map(|(k, v)| k.len() + v.len() + 6)
            .sum::<usize>()
    }
}

/// Test seam: write a store file from a loaded map and a touched batch, exactly as a flush would,
/// without building the page that produced them. A 20 000-key batch cannot be built through
/// `setItem` inside the script budget — every write scans the loaded map — so the merge's cost test
/// drives the flush here (b98910f review).
#[doc(hidden)]
pub fn flush_store_for_test(
    origin: &str,
    path: &Path,
    entries: Vec<(String, String)>,
    touched: Vec<String>,
) -> std::io::Result<()> {
    let bytes = entries.iter().map(|(k, v)| k.len() + v.len()).sum();
    let mut storage = Storage {
        origin: origin.to_owned(),
        path: Some(path.to_owned()),
        entries,
        loaded: true,
        dirty: true,
        touched,
        bytes,
        ..Storage::default()
    };
    storage.flush(true, Instant::now()).map(|_| ())
}

/// A JSON object of `entries`, in order. Keys and values are arbitrary page strings, so quotes,
/// backslashes and control characters are escaped; everything else is written as UTF-8, which
/// `JSON.parse` reads back unchanged.
fn json_object(entries: &[(String, String)]) -> String {
    let mut out = String::new();
    out.push('{');
    for (i, (k, v)) in entries.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_json_string(&mut out, k);
        out.push(':');
        push_json_string(&mut out, v);
    }
    out.push('}');
    out
}

fn push_json_string(out: &mut String, s: &str) {
    use std::fmt::Write as _;
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Bytes [`push_json_string`] writes for `s`: its quotes and its escaped characters.
fn json_string_len(s: &str) -> usize {
    2 + s
        .chars()
        .map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{08}' | '\u{0c}' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        })
        .sum::<usize>()
}

/// Bytes [`json_object`] writes for one key and value: both strings and the colon between them.
fn json_entry_len(key: &str, value: &str) -> usize {
    json_string_len(key) + 1 + json_string_len(value)
}

/// Bytes [`json_object`] writes for `entries`: the braces, the entries and the commas between them.
fn json_object_len(entries: &[(String, String)]) -> usize {
    2 + entries
        .iter()
        .map(|(k, v)| json_entry_len(k, v))
        .sum::<usize>()
        + entries.len().saturating_sub(1)
}

/// The entries of a flat JSON object of strings, in file order — the format [`json_object`] writes. The
/// merge at flush time reads another tab's file with it; anything else is `None` and the local map is
/// kept.
fn json_entries(text: &str) -> Option<Vec<(String, String)>> {
    use std::iter::Peekable;
    use std::str::Chars;

    fn skip_ws(chars: &mut Peekable<Chars<'_>>) {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
    }
    fn hex4(chars: &mut Peekable<Chars<'_>>) -> Option<u32> {
        let mut value = 0;
        for _ in 0..4 {
            value = value * 16 + chars.next()?.to_digit(16)?;
        }
        Some(value)
    }
    fn string(chars: &mut Peekable<Chars<'_>>) -> Option<String> {
        if chars.next()? != '"' {
            return None;
        }
        let mut out = String::new();
        loop {
            match chars.next()? {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{08}'),
                    'f' => out.push('\u{0c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let mut code = hex4(chars)?;
                        if (0xd800..=0xdbff).contains(&code) {
                            if chars.next()? != '\\' || chars.next()? != 'u' {
                                return None;
                            }
                            let low = hex4(chars)?;
                            if !(0xdc00..=0xdfff).contains(&low) {
                                return None;
                            }
                            code = 0x1_0000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                        }
                        out.push(char::from_u32(code)?);
                    }
                    _ => return None,
                },
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    let mut chars = text.chars().peekable();
    skip_ws(&mut chars);
    if chars.next()? != '{' {
        return None;
    }
    skip_ws(&mut chars);
    let mut entries = Vec::new();
    if chars.peek() == Some(&'}') {
        chars.next();
    } else {
        loop {
            skip_ws(&mut chars);
            let key = string(&mut chars)?;
            skip_ws(&mut chars);
            if chars.next()? != ':' {
                return None;
            }
            skip_ws(&mut chars);
            let value = string(&mut chars)?;
            entries.push((key, value));
            skip_ws(&mut chars);
            match chars.next()? {
                ',' => continue,
                '}' => break,
                _ => return None,
            }
        }
    }
    skip_ws(&mut chars);
    chars.next().is_none().then_some(entries)
}

/// The origin and store file a native should use: the file is `None` when the document may not write one
/// (opaque origin, no data directory, no address of its own).
fn storage_slot(url: &url::Url, persistent: bool) -> (String, Option<PathBuf>) {
    let origin = storage_origin(url);
    let path = store_file(url, persistent).map(|(_, path)| path);
    (origin, path)
}

/// Whether the file at `path` is still the one a page read and could not parse: the same recorded origin and
/// the same bytes (65be427 after-promotion 2). Another tab's valid save, a file of another origin, or a file
/// that is gone is not ours to move aside — moving it would hide a store that works.
fn store_read_unchanged(path: &Path, origin: &str, unparseable: &str) -> bool {
    read_storage(path, origin).as_deref() == Some(unparseable)
}

/// Bytes every *other* origin's storage file accounts for, not counting `keep` (the file about to be
/// replaced). Only the `*.json` files this module writes are counted (S13's total cap).
fn storage_total(keep: &Path) -> u64 {
    let Some(dir) = keep.parent() else {
        return 0;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path != keep)
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| std::fs::metadata(path).ok())
        .map(|meta| meta.len().max(STORAGE_FILE_FLOOR))
        .sum()
}

/// Whether writing `items` (the JSON text, without the origin line) for `origin`'s file would keep
/// the whole storage directory at or under [`STORAGE_TOTAL_QUOTA`]. [`storage_total`] already leaves
/// out `path`, so only the new file's own size — origin line included — is added.
fn storage_fits(path: &Path, origin: &str, items: usize) -> bool {
    fits_total(storage_total(path), items, origin)
}

/// [`storage_fits`] with the other files' bytes already counted: the total cap check the merge runs
/// once for each key it accepts.
fn fits_total(others: u64, items: usize, origin: &str) -> bool {
    let own = (items as u64)
        .saturating_add(origin.len() as u64 + 1)
        .max(STORAGE_FILE_FLOOR);
    others.saturating_add(own) <= STORAGE_TOTAL_QUOTA as u64
}

/// The temp file `write_atomic` uses for `path`: the name with `.tmp` appended. `with_extension` would
/// replace the last dot segment, so `a.example.com` and `a.example.tmp` shared one temp name (P2-16).
fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

// Counts [`write_atomic`] calls on this thread: a test seam for storage batching, never read by the
// browser itself. Thread-local because tests each mutate storage on their own thread.
thread_local! {
    static WRITE_ATOMIC_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Key comparisons [`Storage::merge_with_file`] has made on this thread: a test seam for the
    /// index (b98910f review), never read by the browser itself.
    static MERGE_COMPARISONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Origin-file reads by [`Storage::poll`] on this thread: a `#[doc(hidden)]` test seam for
    /// checking that a page without a `storage` listener never polls.
    static STORAGE_POLLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Bytes [`sanitize`] has escaped on this thread: a `#[doc(hidden)]` test seam for checking
    /// that a huge log line is cut before it is escaped.
    static SANITIZED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Binary fetch bodies this thread has unpacked: a `#[doc(hidden)]` test seam for checking that
    /// a fetch refused for the in-flight cap allocates no body.
    static UNPACKED_BODIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times this thread has written an atomic file (see [`write_atomic`]); a `#[doc(hidden)]`
/// test seam.
#[doc(hidden)]
pub fn write_atomic_calls() -> usize {
    WRITE_ATOMIC_CALLS.with(std::cell::Cell::get)
}

/// How many key comparisons this thread's storage merges have made; a `#[doc(hidden)]` test seam.
#[doc(hidden)]
pub fn merge_comparisons() -> usize {
    MERGE_COMPARISONS.with(std::cell::Cell::get)
}

/// How many bytes this thread's log lines have escaped ([`sanitize`]); a `#[doc(hidden)]` test seam.
#[doc(hidden)]
pub fn sanitized_bytes() -> usize {
    SANITIZED.with(std::cell::Cell::get)
}

/// How many binary fetch bodies this thread has unpacked; a `#[doc(hidden)]` test seam.
#[doc(hidden)]
pub fn unpacked_fetch_bodies() -> usize {
    UNPACKED_BODIES.with(std::cell::Cell::get)
}

/// How many origin-file reads this thread's storage polls have made; a `#[doc(hidden)]` test seam.
#[doc(hidden)]
pub fn storage_polls() -> usize {
    STORAGE_POLLS.with(std::cell::Cell::get)
}

/// Record one key comparison in the merge. A scan counts every entry it walks; the indexed merge
/// counts one per map lookup, which is the single comparison a hash lookup makes.
fn merge_compared() {
    MERGE_COMPARISONS.with(|n| n.set(n.get() + 1));
}

/// Record one origin-file read by a storage poll.
fn storage_polled() {
    STORAGE_POLLS.with(|n| n.set(n.get() + 1));
}

/// Write `contents` to `path` atomically: a temp file in the same directory, renamed into place, so a
/// crash or a failed write leaves the old file whole instead of a truncated one (S13).
///
/// The file is created private (0600) and every directory this call creates is private too (0700): the
/// data directory is made by whichever writer comes first, and on a fresh profile that can be this one —
/// a page's own `localStorage` save during the first page's build, before the shell writes its history —
/// so leaving the modes to the umask would publish the data directory and every store file in it, and
/// those files hold page data, often login state (167ec67 review, after promotion). Only a file or
/// directory this call creates is given a mode; an existing one keeps what it has.
fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    WRITE_ATOMIC_CALLS.with(|calls| calls.set(calls.get() + 1));
    if let Some(dir) = path.parent() {
        make_private_dirs(dir)?;
    }
    let tmp = tmp_path(path);
    write_private(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

/// [`std::fs::create_dir_all`], with 0700 on every directory it creates.
fn make_private_dirs(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// Write `contents` to `path`, creating or truncating it private (0600). The plain call on a platform
/// with no mode of its own.
fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        // `mode` is spent on creation: a temp file an older build or a crash left 0644 keeps that mode
        // through `truncate`, and the rename would hand it to the store (2b1e974 review 5). Setting it
        // here costs the mode, never the save.
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        file.write_all(contents.as_bytes())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, contents)
    }
}

/// The origin a page's storage belongs to: `scheme://host[:port]`, or for a `file://` page the file's
/// own path (`file:///home/me/a.html`), so one local page, such as a downloaded attachment, cannot read
/// another's storage (query and fragment are not part of it).
/// Every other opaque origin (`about:`, `blob:`, `data:`), and a document the caller built with no
/// address of its own, has no store file at all: [`store_file`] refuses it, so its `localStorage`
/// lives in the prelude's map for as long as the document does (01-opaque-document-store). A `data:`
/// URL names no site, so two `data:` documents — the same URL included — never see each other's keys,
/// and nothing a `data:` page stores outlives the tab. A `null` store file written before that change
/// stays on disk and is read by nobody.
/// The origin [`url::Url::origin`] serializes for every opaque origin: an `about:`, `blob:` or `data:`
/// document, and a document with no address of its own. Such a document has no persistent storage —
/// each one keeps its own `localStorage` for as long as it lives (01-opaque-document-store).
const OPAQUE_ORIGIN: &str = "null";

fn storage_origin(url: &url::Url) -> String {
    match url.scheme() {
        "file" => format!("file://{}", url.path()),
        _ => url.origin().ascii_serialization(),
    }
}

/// The two FNV-1a bases the storage keys hash with. Two of them make 128 bits, so a collision needs a
/// chosen pair of origins rather than luck; fixed rather than `DefaultHasher`'s, which Rust does not
/// promise to keep stable across versions (a key must be the same on the next run).
const FNV_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_BASIS_SECOND: u64 = 0x8422_2325_cbf2_9ce4;

/// FNV-1a over `text` from `basis`, the hash [`origin_file`] and [`storage_origin`] shorten with.
fn fnv(text: &str, basis: u64) -> u64 {
    text.bytes().fold(basis, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Longest file name `storage_path` produces, `.json` included. Filesystems stop at 255 bytes, and
/// `write_atomic` appends `.tmp`, so this leaves room for both.
const MAX_FILE_NAME: usize = 200;

/// The file name for an origin (without `.json`): the origin with every byte outside `[A-Za-z0-9._-]`
/// percent-encoded, so two origins can never name the same file and a crafted one cannot overwrite
/// another's (R4). A name that would pass [`MAX_FILE_NAME`] (a host near 253 bytes, a deep `file://`
/// path) becomes its first 120 bytes, a `~` and a 128-bit hash of the whole origin; no escaped name
/// holds a `~`, so the two forms cannot meet. The hash is FNV-1a with two fixed bases, not
/// `DefaultHasher` (not promised stable across Rust versions): the name must be the same on the next
/// run. A collision would need a chosen pair of origins, and the origin line in the file (S13) still
/// keeps one origin from reading the other's items.
fn origin_file(origin: &str) -> String {
    let mut name = String::with_capacity(origin.len() * 3);
    for byte in origin.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_') {
            name.push(byte as char);
        } else {
            name.push_str(&format!("%{byte:02X}"));
        }
    }
    if name.len() + ".json".len() <= MAX_FILE_NAME {
        return name;
    }
    // Every byte of `name` is ASCII, so cutting at 120 is on a character boundary.
    format!(
        "{}~{:016x}{:016x}",
        &name[..120],
        fnv(origin, FNV_BASIS),
        fnv(origin, FNV_BASIS_SECOND)
    )
}

/// What a document's scripts have handed to Blitz beyond the JS heap: text bytes and nodes created
/// by script (J3). One budget per document; past either cap the binding throws `DOM budget exceeded`.
#[derive(Default)]
struct DomBudget {
    bytes: usize,
    nodes: usize,
}

impl DomBudget {
    /// Charge `n` text bytes; past [`DOM_TEXT_BYTES`] the document is over budget (J3). Checked
    /// before Blitz copies the text.
    fn text(&mut self, ctx: &Ctx<'_>, n: usize) -> rquickjs::Result<()> {
        if self.bytes.saturating_add(n) > DOM_TEXT_BYTES {
            return throw(ctx, "DOM budget exceeded");
        }
        self.bytes += n;
        Ok(())
    }

    /// [`text`](Self::text) for a call whose single input is also capped at [`MAX_STRING_BYTES`] (J2).
    fn capped_text(&mut self, ctx: &Ctx<'_>, n: usize) -> rquickjs::Result<()> {
        if n > MAX_STRING_BYTES {
            return throw_range(ctx, "string is larger than 1 MiB");
        }
        self.text(ctx, n)
    }

    /// Charge `n` nodes created by script; past [`DOM_NODES`] the document is over budget (J3). The
    /// charge is recorded before the check (S8): `setHtml` charges nodes Blitz already added, so a
    /// charge that goes over must keep the budget exhausted rather than be forgotten.
    fn nodes(&mut self, ctx: &Ctx<'_>, n: usize) -> rquickjs::Result<()> {
        self.nodes = self.nodes.saturating_add(n);
        if self.nodes > DOM_NODES {
            return throw(ctx, "DOM budget exceeded");
        }
        Ok(())
    }

    /// [`text`](Self::text) for `setHtml`'s input, capped at [`MAX_HTML_BYTES`] (S7).
    fn html_text(&mut self, ctx: &Ctx<'_>, n: usize) -> rquickjs::Result<()> {
        if n > MAX_HTML_BYTES {
            return throw_range(ctx, "HTML is larger than 16 KiB");
        }
        self.text(ctx, n)
    }

    /// Refuse a call that could still build nodes when the budget is already gone. The charge for a
    /// parse that went over is kept (S8), so without this a later `setHtml` parsed its whole 16 KiB
    /// input and built hundreds of thousands of nodes before failing.
    fn spent(&self, ctx: &Ctx<'_>) -> rquickjs::Result<()> {
        if self.nodes > DOM_NODES {
            return throw(ctx, "DOM budget exceeded");
        }
        Ok(())
    }
}

const ENCODING_CRYPTO: &str = include_str!("encoding_crypto.js");
const PRELUDE: &str = include_str!("prelude.js");

type Doc = Rc<RefCell<BaseDocument>>;

// Counts the `setHtml` parses that reached Blitz on this thread: a test seam for the pre-parse
// estimate, never read by the browser itself. Thread-local because each test builds its pages on
// its own thread (the same pattern as `write_atomic_calls`).
thread_local! {
    static SET_INNER_HTML_CALLS: Cell<usize> = const { Cell::new(0) };
}

/// How many `setHtml` calls this thread has handed to Blitz's parser; a `#[doc(hidden)]` test seam.
#[doc(hidden)]
pub fn set_inner_html_calls() -> usize {
    SET_INNER_HTML_CALLS.with(Cell::get)
}

// The engine's natives need a `BaseDocument` to borrow while JS runs, but the window owns the
// real one. That placeholder used to be built per script page, and `BaseDocument::new` scans the
// system fonts; make one per thread and swap the real document in and out of it instead.
thread_local! {
    static PLACEHOLDER: Doc = Rc::new(RefCell::new(BaseDocument::new(DocumentConfig::default())));
}

/// Callbacks one `tick` may run, so a 0 ms `setInterval` cannot freeze the UI.
pub const MAX_TIMERS_PER_TICK: usize = 100;

/// A value in an event's init data (`key`, `clientX`, ...).
pub enum Val {
    Num(f64),
    Str(String),
    Bool(bool),
}

/// What the page's listeners did to an event.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub prevented: bool,
    pub stopped: bool,
}

/// The `form.submit()`/`requestSubmit()`s waiting for the shell's tick: the form and, for a
/// `requestSubmit()`, the submitter its `submit` event ran for.
type PendingForms = Rc<RefCell<Vec<(NodeId, Option<NodeId>)>>>;

/// One viewport scroll a script asked for with `window.scrollTo`/`scrollBy`, waiting for the shell's
/// tick: the engine holds the document while a script runs, so the move is the shell's to apply, and
/// only the shell can clamp it to the document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollRequest {
    /// Put the viewport top left at this `(x, y)` offset.
    To(f64, f64),
    /// Move the viewport by this many pixels from where it is.
    By(f64, f64),
}

/// An element's own scroll the page asked for (Box scrolls glide): to `(x, y)`, already clamped to
/// +/-1e9. A smooth one is the shell's to glide; an instant one has already moved the box, and tells
/// the shell to end any glide that box has running.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxScroll {
    pub node: NodeId,
    pub x: f64,
    pub y: f64,
    pub smooth: bool,
    /// `(x, y)` is a distance from where the box's running glide is going (a smooth `scrollBy`), not
    /// an offset.
    pub by: bool,
    /// An instant scroll moved the box, so the page hears one `scroll` and one `scrollend` at it.
    pub moved: bool,
}

/// The pending move, whether the request that set it asked for `behavior: 'smooth'`, and the element
/// scrolls asked for since the shell last took them.
type PendingScroll = Rc<RefCell<(Option<ScrollRequest>, bool, Vec<BoxScroll>)>>;

/// Queue an element's scroll for the shell, one entry per box (A box holds one pending scroll): a new
/// offset replaces the one waiting, a distance adds to it. When [`MAX_PENDING_BOX_SCROLLS`] other boxes
/// wait already, a smooth scroll moves its box at once instead; an instant one has moved it already.
fn queue_box_scroll(d: &mut BaseDocument, queue: &mut Vec<BoxScroll>, mut new: BoxScroll) {
    let bound = |v: f64| v.clamp(-MAX_SCROLL_OFFSET, MAX_SCROLL_OFFSET);
    let here = d
        .get_node(new.node)
        .map_or((0.0, 0.0), |n| (n.scroll_offset().x, n.scroll_offset().y));
    if let Some(old) = queue.iter_mut().find(|q| q.node == new.node) {
        if new.by && old.by {
            new.x = bound(old.x + new.x);
            new.y = bound(old.y + new.y);
        } else if new.by {
            // A waiting instant scroll ends the box's glide, so the distance counts from where it left
            // the box; a waiting smooth one glides no further than the box scrolls, and counts from there.
            let (_, max) = d.node_scroll_bounds(new.node, true);
            let (x, y) = if old.smooth { (old.x, old.y) } else { here };
            new.x += x.clamp(0.0, max.x.max(0.0));
            new.y += y.clamp(0.0, max.y.max(0.0));
            new.by = false;
        }
        new.moved |= old.moved;
        *old = new;
    } else if queue.len() < MAX_PENDING_BOX_SCROLLS {
        queue.push(new);
    } else if new.smooth {
        let from = if new.by { here } else { (0.0, 0.0) };
        d.scroll_to(
            new.node,
            from.0 + new.x,
            from.1 + new.y,
            blitz_dom::ScrollBehavior::Instant,
        );
    }
}

/// The page's running dedicated workers, oldest first.
type Workers = Rc<RefCell<Vec<worker::WorkerHandle>>>;

/// One document's JavaScript engine.
pub struct Js {
    // Field order matters: the context drops before the runtime.
    ctx: Context,
    _rt: Runtime,
    deadline: Rc<Cell<Instant>>,
    shared: Doc,
    errors: Rc<RefCell<Vec<String>>>,
    /// The `fetch()`es the page has started that have not settled yet (M6).
    fetches: Rc<RefCell<Vec<InFlight>>>,
    /// The page's open `WebSocket`s, drained by [`Js::poll_fetches`].
    sockets: Sockets,
    /// The page's JavaScript modules: its address, the sources fetched ahead, what was loaded.
    modules: modules::Modules,
    /// The page's running dedicated workers; dropping one stops its thread.
    workers: Workers,
    /// The bitmaps of the canvases the page draws on; [`Js::enter`] copies a changed one onto its element.
    canvases: Rc<RefCell<canvas::Canvases>>,
    /// The site's `indexedDB` save waiting to be written (at most once a second, and on drop).
    idb: Rc<RefCell<idb_disk::IdbDisk>>,
    t0: Instant,
    /// Time spent inside JS so far (S6). The page budget is this, not time since load: an idle page
    /// must keep working when the user clicks 5 s after it loaded.
    spent: Cell<Duration>,
    load_spent: Cell<Duration>,
    in_load_slice: Rc<Cell<bool>>,
    /// When the last call into JS ended (or the engine started): idle time since then refills `spent`.
    last: Cell<Instant>,
    /// Whether this page is the active tab (D129); a hidden tab refills at [`PAGE_REFILL_HIDDEN`].
    visible: Cell<bool>,
    /// The viewport offset the page's `scrollY`/`pageYOffset` read: the shell writes it at the start of
    /// every call into JS and after a move, so a script sees the offset as of its start.
    scroll_y: Rc<Cell<f64>>,
    /// The end of the current Rust-to-JS call's share of the page or load budget: callbacks
    /// inside one call never run past it, however often a budget is reset.
    page_deadline: Rc<Cell<Instant>>,
    /// The address the document was loaded from, as `location` reports it: [`Js::run_scripts`]
    /// collects the page's scripts against it, and the policy judges their URLs against it.
    base: Option<url::Url>,
    /// Calls to natives that may have changed the document (P2-8): see [`Js::tree_changes`].
    tree_changes: Rc<Cell<u64>>,
    /// What [`Js::tree_changes`] read at the last pass over the scripts the page added (F4); `None` before
    /// the first, so the first pass always runs.
    added_pass: Cell<Option<u64>>,
    /// This page's node handles (P2-11); see [`ACTIVE`].
    handles: Handles,
    /// Script elements the page made and has not had run yet (M6): see [`Added`].
    added: Rc<RefCell<Added>>,
    /// Added scripts whose `src` is being fetched; [`Js::poll_fetches`] runs each when it arrives.
    script_fetches: RefCell<Vec<AddedFetch>>,
    /// The document's external scripts, fetching off this thread since [`Js::prefetch_scripts`];
    /// [`Js::run_scripts`] takes their bodies from here.
    prefetch: Option<ScriptFetch>,
    /// The document's parser-ordered scripts still to run, from [`Js::begin_scripts`] until the slice
    /// that runs the last one and fires `DOMContentLoaded` and `load` (Heavy pages run their scripts in
    /// slices). `None` when no run is under way.
    // bounded: one entry per script the document's markup held, collected once.
    script_queue: RefCell<Option<VecDeque<Script>>>,
    /// `localStorage`'s map, file and dirty bit: written once a second from [`Js::tick`] and once on drop.
    storage: Rc<RefCell<Storage>>,
    /// The document's `Content-Security-Policy` (S13), as `meow-net` read it: a script this refuses
    /// does not run, whether the parser found it or the page adds it later. A policy that restricts
    /// nothing is the default, so a page without the header behaves as it always did.
    policy: Rc<RefCell<meow_net::ScriptPolicy>>,
    /// Whether this engine's inline `on…=` handlers may run (b1f914c review 1). The prelude's native
    /// reads this cell, not a thread-local, so two live pages keep their own policies.
    inline_handlers: Rc<Cell<bool>>,
    /// The `el.click()`s the page's scripts asked for, waiting for the shell to play them: the engine
    /// holds the document while a script runs, so the dispatch cannot happen inside the call.
    clicks: Rc<RefCell<Vec<NodeId>>>,
    /// Set by the shell around each synthetic click it dispatches — the HTML standard's
    /// click-in-progress flag. A `click()` on that element from its own listener is a no-op, which is
    /// what ends a handler that clicks itself (review of ac8b4f6).
    click_flag: Rc<Cell<Option<NodeId>>>,
    /// The `form.submit()`/`requestSubmit()`s the page's scripts asked for, waiting for the shell's
    /// tick: the engine holds the document while a script runs, so the data set and the navigation are
    /// the shell's to build, as a queued `el.click()` is. The second member is the submitter a
    /// `requestSubmit(submitter)` named, when one did.
    forms: PendingForms,
    /// The `window.scrollTo`/`scrollBy` the page asked for, waiting for the shell's tick: the engine
    /// holds the document while a script runs, so the viewport move is applied after it returns.
    scrolls: PendingScroll,
    /// The [`SCHEME_GEN`] this document last walked its `MediaQueryList`s for; see [`Js::tick`].
    scheme_gen: Cell<u64>,
    /// The page lifecycle's stage, which `document.readyState` reads: [`ReadyState::Loading`] while the
    /// parser's own and `async` scripts run, `Interactive` from the deferred batch to `load`,
    /// `Complete` after. The prelude's getter asks through a native, so the value is the engine's, not
    /// a script's.
    ready: Rc<Cell<ReadyState>>,
}

/// `document.readyState`, as the engine's lifecycle calls move it. An engine made by [`prepare`] starts
/// at `Loading`; an engine that never ran a page lifecycle — a document built by hand — stays at
/// `Complete`, which is what the getter answered before it read a state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadyState {
    Loading,
    Interactive,
    Complete,
}

impl ReadyState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Interactive => "interactive",
            Self::Complete => "complete",
        }
    }
}

impl Drop for Js {
    fn drop(&mut self) {
        if let Err(e) = self.idb.borrow_mut().flush(true, Instant::now()) {
            self.log_error(format!("meow-js: indexedDB: {e}"));
        }
        let (result, dropped) = {
            let mut storage = self.storage.borrow_mut();
            (storage.flush(true, Instant::now()), storage.take_dropped())
        };
        if let Err(e) = result {
            self.log_error(format!("meow-js: storage: {e}"));
        }
        if let Some(message) = dropped {
            self.log_error(message);
        }
    }
}

/// One `<script>` taken out of [`Added`] for a run: the element, its source (`None`: not a classic
/// script), the document's base URL, its number — which labels an inline one and says when the cap
/// has been passed — and whether `document.write` wrote it.
type TakenScript = (NodeId, Option<ScriptSource>, Option<url::Url>, usize, bool);

/// The `<script>` elements the page made with `createElement` (M6). Only these run when inserted: a script
/// parsed by `innerHTML` never runs, as in a browser. Each runs once, the first time a pass finds it in the
/// document, in the order the page first inserted them, however often it is moved after that.
#[derive(Default)]
struct Added {
    /// Made and not run yet, with the order of their first insertion.
    waiting: Vec<Waiting>,
    inserted: u64,
    /// How many have been started, against [`MAX_ADDED_SCRIPTS`].
    started: usize,
}

/// A `<script>` the page made and has not run: when it was first inserted (`None`: not yet), and
/// whether `document.write` wrote it. A written one is parser-inserted, so CSP3's `'strict-dynamic'`
/// does not trust it without a nonce; one the page appended is trusted.
struct Waiting {
    id: NodeId,
    order: Option<u64>,
    written: bool,
}

/// An added script's `src` on its way: the element, its log label, and the channel the fetch answers on.
struct AddedFetch {
    id: NodeId,
    label: String,
    rx: std::sync::mpsc::Receiver<Result<String, String>>,
}

/// One `fetch()` the page made: the id its promise is keyed by, and the channel its thread posts the
/// result on. `ignored` marks a `sendBeacon`: its entry bounds the in-flight count like any fetch, and
/// the poller then drops the result, so the page has no promise and is not woken by the response.
/// The page's live sockets, shared by the natives that open, send on and close them and the poller.
type Sockets = Rc<RefCell<Vec<socket::Socket>>>;

struct InFlight {
    id: f64,
    rx: std::sync::mpsc::Receiver<Fetched>,
    ignored: bool,
}

/// What a fetch thread sends back: a response's status, headers and body text, or the message a
/// rejected promise carries.
struct Fetched {
    status: u16,
    headers: Vec<(String, String)>,
    final_url: String,
    redirected: bool,
    /// The body decoded to text, as `text()` reads it.
    body: Option<String>,
    /// The bytes the server sent, kept only when the text above does not hold them exactly (not
    /// UTF-8, a BOM, or bytes UTF-8 rejects): `arrayBuffer()` reads these, and otherwise encodes the
    /// text back to the same bytes, so a text body is not held twice.
    bytes: Option<Vec<u8>>,
    error: Option<String>,
}

/// A response body as the page holds it: the text `text()` reads, and the raw bytes only when the
/// text does not hold them exactly, since then encoding the text back to UTF-8 gives them anyway.
fn body_parts(bytes: Vec<u8>, charset: Option<&str>) -> (String, Option<Vec<u8>>) {
    let (text, _) = meow_net::decode(&bytes, charset);
    let exact = text.as_bytes() == bytes.as_slice();
    (text, (!exact).then_some(bytes))
}

/// What a `fetch()` POST body is declared as when the page named no content type (the Fetch
/// standard's default for a string body).
const DEFAULT_FETCH_CONTENT_TYPE: &str = "text/plain;charset=UTF-8";

/// Most `fetch()` calls a page may have in flight at once (F4): each is a thread that can hold a 32 MiB body.
const MAX_PENDING_FETCHES: usize = 16;

/// Whether `fetch()`'s target is the page's own origin: the same scheme, host and port. Anything else
/// goes through CORS. A `file://` page's origin is opaque, so it is never the same origin.
fn same_origin(doc: &url::Url, target: &url::Url) -> bool {
    let http = |u: &url::Url| matches!(u.scheme(), "http" | "https");
    http(doc) && http(target) && doc.origin() == target.origin()
}

/// The page's `fetch()` headers as name/value pairs, or the message for a header that cannot be sent:
/// a name is an HTTP token and a value carries no CR, LF or NUL, so a page cannot smuggle another
/// header (or a request line) into the request. A forbidden header is dropped, as the Fetch standard
/// does, not refused.
fn header_pairs(flat: &[String]) -> Result<Vec<(String, String)>, String> {
    if !flat.len().is_multiple_of(2) {
        return Err("invalid headers".to_owned());
    }
    let mut pairs = Vec::with_capacity(flat.len() / 2);
    for pair in flat.chunks(2) {
        let (name, value) = (&pair[0], &pair[1]);
        if !valid_header(name, value) {
            return Err(format!("invalid header {name}"));
        }
        if !forbidden_header(name, value) {
            pairs.push((name.clone(), value.clone()));
        }
    }
    Ok(pairs)
}

/// `fetchStart`'s flags argument, the prelude's `FETCH_BINARY_BODY`, `FETCH_IGNORE_RESPONSE` and
/// `FETCH_OMIT_CREDENTIALS`: bit 1 says the body is packed one byte per JS code unit
/// (`unpack_binary_body`), bit 2 says the response is nobody's to read (a beacon, whose result the
/// poller drops), bit 4 says the request carries no cookies and keeps none (`credentials: "omit"`).
const FETCH_BINARY_BODY: u32 = 1;
const FETCH_IGNORE_RESPONSE: u32 = 2;
const FETCH_OMIT_CREDENTIALS: u32 = 4;

/// A binary `fetch()` body — the prelude's multipart body when a `FormData` holds a `Blob` or `File`
/// (`multipartBody` in prelude.js) — is packed one byte per JS code unit, because the native takes
/// the body as a string. Read those code units back as the bytes they stand for; a code unit over
/// 0xFF never comes from the prelude, and is refused rather than truncated.
fn unpack_binary_body(text: &str) -> Option<Vec<u8>> {
    UNPACKED_BODIES.with(|n| n.set(n.get() + 1));
    text.chars()
        .map(|ch| u8::try_from(u32::from(ch)).ok())
        .collect()
}

/// Standard base64 with padding (RFC 4648 section 4), as `btoa` gives for the same bytes.
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The Fetch standard's forbidden request-header names, lowercase. The browser owns these (framing, the
/// target host, cookies, the origin): a page that could set them could smuggle a second request past a
/// proxy or speak for another origin.
const FORBIDDEN_HEADERS: &[&str] = &[
    "accept-charset",
    "accept-encoding",
    "access-control-request-headers",
    "access-control-request-method",
    "connection",
    "content-length",
    "cookie",
    "cookie2",
    "date",
    "dnt",
    "expect",
    "host",
    "keep-alive",
    "origin",
    "referer",
    "set-cookie",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "via",
];

/// The method-override headers, forbidden only when they name a forbidden method.
const METHOD_OVERRIDES: &[&str] = &[
    "x-http-method",
    "x-http-method-override",
    "x-method-override",
];

/// True for a request header the Fetch standard forbids a page to set: a listed name, a `proxy-` or
/// `sec-` prefix, or a method override naming `CONNECT`, `TRACE` or `TRACK`.
fn forbidden_header(name: &str, value: &str) -> bool {
    let name = name.to_ascii_lowercase();
    FORBIDDEN_HEADERS.contains(&name.as_str())
        || name.starts_with("proxy-")
        || name.starts_with("sec-")
        || (METHOD_OVERRIDES.contains(&name.as_str()) && forbidden_method(value))
}

/// True when the comma-separated `value` names `CONNECT`, `TRACE` or `TRACK`, in any case.
fn forbidden_method(value: &str) -> bool {
    value.split(',').any(|method| {
        let method = method.trim();
        ["CONNECT", "TRACE", "TRACK"]
            .iter()
            .any(|forbidden| method.eq_ignore_ascii_case(forbidden))
    })
}

/// True when `name` is an HTTP token and `value` has no CR, LF or NUL.
fn valid_header(name: &str, value: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?={} \t".contains(&b))
        && !value.contains(['\r', '\n', '\0'])
}

/// The page's clock in whole 100 µs steps since `t0`: the one quantisation behind the `now` a script
/// reads, the `now` a timer's tick compares a due against, and the deadline [`Js::next_due`] hands
/// back. One source matters rather than three roundings: a due value has to be reachable through its
/// own deadline, or a timer at it is never due and a page that waits on it (`setTimeout(f, 0)` around
/// a `fetch`, say) never settles.
fn page_ms(t0: Instant, now: Instant) -> f64 {
    (now.saturating_duration_since(t0).as_micros() / 100) as f64 / 10.0
}

/// Whole 100 µs steps at or past `m` page-ms; `None` when no `Duration` of whole microseconds holds
/// it. A page can pass any delay, so the due time can be past what a `u64` of microseconds reaches:
/// the checked multiply reports that instead of wrapping into a deadline 384 µs away (a loop that
/// wakes at once for ever, at full CPU) or panicking on the overflow in a debug build (the whole
/// browser). `as` saturates, so a due past `u64::MAX` steps is the same answer as the overflow.
fn due_offset(m: f64) -> Option<Duration> {
    if !m.is_finite() {
        return None;
    }
    let mut steps = (m.max(0.0) * 10.0).ceil() as u64;
    // `m * 10` can round down to the whole step just below `m` — a due a sub-ulp above `k / 10` —
    // and that deadline reads back short, so its timer is never due while the loop wakes on it every
    // turn. The product is at most one whole step low, so one step covers it; the add is checked, so a
    // due at the very top of a `u64` is no deadline rather than a wrap.
    if (steps as f64) / 10.0 < m {
        steps = steps.checked_add(1)?;
    }
    steps.checked_mul(100).map(Duration::from_micros)
}

impl Js {
    /// `persistent` is false for a document with no address of its own: its `localStorage` lives in the
    /// prelude's map for as long as the document does and never touches the disk
    /// ([`store_file`]). An opaque origin is refused from the URL itself. A bare engine has no policy
    /// that could allow eval, so the string-to-code paths refuse; the shell builds every page through
    /// [`start_with_policy_and_name`], which passes the policy's own answer.
    pub fn new(doc: Doc, persistent: bool) -> Result<Js, String> {
        Self::named(
            doc,
            persistent,
            Rc::new(WindowName::default()),
            Rc::new(String::new()),
            Rc::new("UTF-8".to_owned()),
            Rc::new("text/html".to_owned()),
            Rc::new(String::new()),
            None,
            true,
        )
    }

    /// [`new`](Self::new) with the browsing context's `window.name` cell (the shell's tab hands the
    /// same cell to every document built there), the URL of the page whose link led here, and the
    /// response's encoding label and MIME type (what `document.characterSet`/`document.contentType`
    /// report).
    #[allow(clippy::too_many_arguments)]
    fn named(
        doc: Doc,
        persistent: bool,
        window_name: Rc<WindowName>,
        referrer: Rc<String>,
        charset: Rc<String>,
        content_type: Rc<String>,
        last_modified: Rc<String>,
        loaded: Option<url::Url>,
        eval_refused: bool,
    ) -> Result<Js, String> {
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        rt.set_memory_limit(MEMORY_LIMIT);
        let deadline = Rc::new(Cell::new(Instant::now() + script_budget()));
        let d = deadline.clone();
        rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > d.get())));
        let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
        let errors: Rc<RefCell<Vec<String>>> = Rc::default();
        let fetches: Rc<RefCell<Vec<InFlight>>> = Rc::default();
        let sockets: Sockets = Rc::default();
        let policy: Rc<RefCell<meow_net::ScriptPolicy>> = Rc::default();
        let modules = modules::for_page(loaded.clone(), policy.clone());
        rt.set_loader(
            modules::PageResolver {
                state: modules.clone(),
            },
            modules::PageLoader {
                state: modules.clone(),
                deadline: deadline.clone(),
            },
        );
        let workers: Workers = Rc::default();
        let canvases: Rc<RefCell<canvas::Canvases>> = Rc::default();
        let idb: Rc<RefCell<idb_disk::IdbDisk>> = Rc::default();
        let t0 = Instant::now();
        let page_deadline = Rc::new(Cell::new(t0 + PAGE_BUDGET));
        let handles = Handles::default();
        let active = Active::set(&handles);
        let storage: Rc<RefCell<Storage>> = Rc::default();
        let clicks: Rc<RefCell<Vec<NodeId>>> = Rc::default();
        let click_flag: Rc<Cell<Option<NodeId>>> = Rc::default();
        let forms: PendingForms = Rc::default();
        let scrolls: PendingScroll = Rc::default();
        let scroll_y: Rc<Cell<f64>> = Rc::default();
        let ready = Rc::new(Cell::new(ReadyState::Complete));
        let base = loaded.clone();
        let (tree_changes, added, inline_handlers) = ctx
            .with(|ctx| {
                install(
                    &ctx,
                    doc.clone(),
                    deadline.clone(),
                    errors.clone(),
                    fetches.clone(),
                    sockets.clone(),
                    workers.clone(),
                    canvases.clone(),
                    idb.clone(),
                    t0,
                    page_deadline.clone(),
                    persistent,
                    storage.clone(),
                    clicks.clone(),
                    click_flag.clone(),
                    forms.clone(),
                    scrolls.clone(),
                    window_name.clone(),
                    referrer,
                    charset.clone(),
                    content_type.clone(),
                    last_modified.clone(),
                    scroll_y.clone(),
                    loaded,
                    policy.clone(),
                    ready.clone(),
                    eval_refused,
                )
            })
            .map_err(|e| e.to_string())?;
        drop(active);
        Ok(Js {
            ctx,
            _rt: rt,
            deadline,
            shared: doc,
            errors,
            fetches,
            sockets,
            modules,
            workers,
            canvases,
            idb,
            t0,
            spent: Cell::new(Duration::ZERO),
            load_spent: Cell::new(Duration::ZERO),
            in_load_slice: Rc::new(Cell::new(false)),
            last: Cell::new(t0),
            visible: Cell::new(true),
            page_deadline,
            base,
            tree_changes,
            added_pass: Cell::new(None),
            handles,
            added,
            script_fetches: RefCell::default(),
            prefetch: None,
            script_queue: RefCell::new(None),
            storage,
            policy,
            inline_handlers,
            clicks,
            click_flag,
            forms,
            scrolls,
            scroll_y,
            scheme_gen: Cell::new(SCHEME_GEN.load(std::sync::atomic::Ordering::Relaxed)),
            ready,
        })
    }

    /// The `el.click()`s the page's scripts asked for since the last call, oldest first. The shell
    /// plays each one through the same pointer-event path a user's click takes; the dispatch cannot
    /// run here, because the engine holds the document while a script is executing.
    pub fn take_clicks(&self) -> Vec<NodeId> {
        std::mem::take(&mut *self.clicks.borrow_mut())
    }

    /// The flag the shell sets around each synthetic click it dispatches — the HTML standard's
    /// click-in-progress flag. A `click()` on that element from its own listener is a no-op, which is
    /// what ends a handler that clicks itself (review of ac8b4f6).
    pub fn click_flag(&self) -> Rc<Cell<Option<NodeId>>> {
        self.click_flag.clone()
    }

    /// Whether a `click()` is waiting for the shell to play it. [`Js::take_clicks`] hands out one
    /// batch per tick, so the loop must wake for the next one even when no timer is due.
    pub fn has_pending_clicks(&self) -> bool {
        !self.clicks.borrow().is_empty()
    }

    /// The `form.submit()`/`requestSubmit()`s the page's scripts asked for since the last call, oldest
    /// first. The shell plays each one on the event loop, where it can build the data set and queue the
    /// navigation; the engine holds the document while a script runs, so neither can happen inside the
    /// call. The second member is the submitter a `requestSubmit()` named, if any.
    pub fn take_form_submits(&self) -> Vec<(NodeId, Option<NodeId>)> {
        std::mem::take(&mut *self.forms.borrow_mut())
    }

    /// Whether a `form.submit()` is waiting for the shell to play it: the loop must wake for it even
    /// when no timer is due.
    pub fn has_pending_form_submits(&self) -> bool {
        !self.forms.borrow().is_empty()
    }

    /// The `window.scrollTo`/`scrollBy` the page asked for since the last call, coalesced the way a
    /// browser's pending scroll is. The shell applies it to the viewport after the script returns; the
    /// engine holds the document while it runs, so it cannot move it here.
    pub fn take_scroll(&mut self) -> Option<ScrollRequest> {
        self.scrolls.borrow_mut().0.take()
    }

    /// Whether the last `scrollTo`/`scrollBy`/`scrollIntoView` since the previous call asked for
    /// `behavior: 'smooth'`, which the shell then glides to (Smooth scrolling is the shell's); the
    /// answer is cleared by the call.
    pub fn take_scroll_smooth(&mut self) -> bool {
        std::mem::take(&mut self.scrolls.borrow_mut().1)
    }

    /// The element scrolls the page asked for since the last call, oldest first (Box scrolls glide).
    pub fn take_box_scrolls(&mut self) -> Vec<BoxScroll> {
        std::mem::take(&mut self.scrolls.borrow_mut().2)
    }

    /// When a page listening for `storage` events next polls the origin file for another tab's
    /// writes ([`STORAGE_POLL_GAP`] after the last poll, or now before the first): the loop must wake
    /// for it even when no timer is due. `None` for a page that is not listening, has no store file, or
    /// holds a write not yet flushed: the poll cannot run until the flush lands, so a deadline then
    /// would be in the past and wake the loop over and over.
    pub fn next_storage_poll(&self) -> Option<Instant> {
        let storage = self.storage.borrow();
        (storage.watching && storage.path.is_some() && !storage.dirty).then(|| {
            storage
                .last_poll
                .map_or_else(Instant::now, |last| last + STORAGE_POLL_GAP)
        })
    }

    /// When a store holding a write the flush throttle held back may write it: a second after the
    /// last write it tried. The loop must wake for it even when no timer is due, or the write waits
    /// for the user's next key or click. `None` for a clean store or one with no file.
    pub fn next_storage_flush(&self) -> Option<Instant> {
        let storage = self.storage.borrow();
        (storage.dirty && storage.path.is_some()).then(|| {
            storage
                .last_attempt
                .map_or_else(Instant::now, |last| last + Duration::from_secs(1))
        })
    }

    /// Bytes the page's canvases keep in clips saved by `save()`; a `#[doc(hidden)]` test seam.
    #[doc(hidden)]
    pub fn canvas_saved_clip_bytes(&self) -> u64 {
        self.canvases.borrow().saved_clip_bytes()
    }

    /// Whether a `scrollTo`/`scrollBy` is waiting for the shell: the loop must wake for it even when
    /// no timer is due.
    pub fn has_pending_scroll(&self) -> bool {
        let scrolls = self.scrolls.borrow();
        scrolls.0.is_some() || !scrolls.2.is_empty()
    }

    /// Give the engine the document's `Content-Security-Policy` (S13). Called once, right after the
    /// engine is built and before any script runs. The inline-handler answer lives on this engine, so
    /// building another page never changes it (b1f914c review 1). A handler is judged by
    /// `script-src-attr`, which is a different list from the one the page's `<script>` elements read.
    /// The eval refusal is not installed here: the engine builds the prelude with the policy's answer
    /// ([`Js::named`]), so there is no way for a refusal to fail to install and leave eval open.
    pub fn set_script_policy(&mut self, policy: meow_net::ScriptPolicy) {
        self.inline_handlers.set(policy.allows_inline_handler());
        *self.policy.borrow_mut() = policy;
    }

    /// A count that moves whenever a native that may have changed the document ran (P2-8), so the shell
    /// measures the tree again only then, not after every event and tick. Reads never move it; Blitz's own
    /// default actions are not counted.
    pub fn tree_changes(&self) -> u64 {
        self.tree_changes.get()
    }

    /// Whether this call's time comes out of the load allowance: a finite slice of the document's
    /// scripts. The shell slices a parked tab's scripts too, so the tab is scripted before the user
    /// switches to it; a slice is one call, and the allowance is the same total a visible tab gets.
    fn load_slice(&self) -> bool {
        self.in_load_slice.get()
    }

    /// Start of a call into JS: it gets at most `SCRIPT_BUDGET`, and never more than what is left of
    /// the current page or load allowance. Returns the start, for [`charge`](Self::charge).
    fn reset_budget(&self) -> Instant {
        let now = Instant::now();
        self.refill(now);
        let left = if self.load_slice() {
            LOAD_BUDGET.saturating_sub(self.load_spent.get())
        } else {
            let budget = PAGE_BUDGET_OVERRIDE.with(Cell::get).unwrap_or(PAGE_BUDGET);
            budget.saturating_sub(self.spent.get())
        };
        let script = script_budget();
        self.page_deadline.set(now + left);
        self.deadline.set((now + script).min(now + left));
        now
    }

    /// Settle the idle time up to `now` at the current rate. A visibility change settles it too, so
    /// time spent hidden is never credited at the visible rate when the tab is shown again.
    fn refill(&self, now: Instant) {
        let rate = if self.visible.get() {
            PAGE_REFILL
        } else {
            PAGE_REFILL_HIDDEN
        };
        let earned = now
            .saturating_duration_since(self.last.get())
            .mul_f64(rate * idle_scale());
        self.spent.set(self.spent.get().saturating_sub(earned));
        self.last.set(now);
    }

    /// Tell the engine whether its page is the active tab (D129). The shell calls this on a tab
    /// switch; while hidden the page earns no idle refill at all ([`PAGE_REFILL_HIDDEN`]), so a
    /// background page only runs what wakes it (a landed script, a due timer, a message) and a
    /// `setInterval` stops until the tab is shown. Budget already earned is kept: the switch settles
    /// the idle stretch at the rate that was in force before it.
    pub fn set_visible(&self, visible: bool) {
        let now = Instant::now();
        self.refill(now);
        self.visible.set(visible);
        self.last.set(now);
    }

    /// Whether the shell last called this page's tab visible ([`Js::set_visible`]).
    pub fn is_visible(&self) -> bool {
        self.visible.get()
    }

    /// The page's tab went on or off screen: `document.hidden` follows [`Js::is_visible`], and the
    /// page's `visibilitychange` listeners run once, at the document and the window. A page that has
    /// started to unload hears nothing more.
    pub fn visibility_changed(&self) {
        let visible = self.visible.get();
        let _: Option<()> = self.host("visibilityChanged", |ctx| {
            Ok(rquickjs::Value::new_bool(ctx.clone(), visible))
        });
    }

    /// The viewport offset a script's `scrollY`/`pageYOffset` read until the next one: the shell writes
    /// it at the start of a call into JS and before a scroll event is dispatched, so a listener woken by
    /// a move sees the new offset.
    pub fn set_scroll_y(&self, y: f64) {
        self.scroll_y.set(y);
    }

    /// End of a call into JS: charge the allowance that supplied its deadline.
    fn charge(&self, start: Instant) {
        let now = Instant::now();
        let spent = if self.load_slice() {
            &self.load_spent
        } else {
            &self.spent
        };
        spent.set(spent.get() + now.duration_since(start));
        self.last.set(now);
    }

    /// Run `f` with the page's document swapped into the engine's `Rc` (what the natives read), then swap it
    /// back. Everything that can call into JS (events, timers) goes through here.
    pub fn enter<R>(&self, doc: &mut BaseDocument, f: impl FnOnce(&Doc) -> R) -> R {
        std::mem::swap(doc, &mut *self.shared.borrow_mut());
        let r = f(&self.shared);
        self.flush_canvases();
        std::mem::swap(doc, &mut *self.shared.borrow_mut());
        r
    }

    /// Puts each canvas the page drew on since the last call onto its element as the image the painter
    /// draws, while the page's document is entered.
    fn flush_canvases(&self) {
        let dirty = self.canvases.borrow_mut().take_dirty();
        if dirty.is_empty() {
            return;
        }
        let mut doc = self.shared.borrow_mut();
        for (id, width, height, rgba) in dirty {
            doc.set_element_raster_image(NodeId::from_u64(id as u64), width, height, rgba);
        }
    }

    /// Errors logged since the last call (handlers, timers; each is `meow-js: <what>: <message>`).
    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut *self.errors.borrow_mut())
    }

    fn log_error(&self, e: String) {
        to_stderr(&e);
        push_error(&mut self.errors.borrow_mut(), e);
    }

    /// Call `__meow.<name>` (the prelude's host object) under the interrupt budget, then drain microtasks.
    fn host<R: for<'js> rquickjs::FromJs<'js>>(
        &self,
        name: &str,
        args: impl for<'js> FnOnce(&Ctx<'js>) -> rquickjs::Result<rquickjs::Value<'js>>,
    ) -> Option<R> {
        let start = self.reset_budget();
        let timed_out = || Instant::now() > self.deadline.get();
        let _active = Active::set(&self.handles);
        let r = self.ctx.with(|ctx| {
            let run = || -> rquickjs::Result<R> {
                let host: Object = ctx.globals().get("__meow")?;
                let f: Function = host.get(name)?;
                f.call((args(&ctx)?,))
            };
            let out = run()
                .catch(&ctx)
                .map_err(|e| describe(name, &e.to_string(), timed_out()))?;
            if let Err(job) = ctx.drain_jobs() {
                let msg = job
                    .into_value(&ctx)
                    .map(|v| coerce(&v))
                    .unwrap_or_else(|e| e.to_string());
                return Err(describe(name, &msg, timed_out()));
            }
            Ok(out)
        });
        self.charge(start);
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.log_error(e);
                None
            }
        }
    }

    /// Deliver one event to the page: target first, then up `chain` (ancestors, target first) and, when it
    /// bubbles, `document` and `window`. Listener exceptions are logged, never thrown. Scripts the listeners
    /// added run after it (M6).
    pub fn dispatch(
        &self,
        ty: &str,
        bubbles: bool,
        chain: &[NodeId],
        init: &[(&str, Val)],
    ) -> Outcome {
        // The user's own press is the one moment a page may open a tab (`window.open`), and only
        // once per press: the mark lives for this dispatch and the first open takes it.
        // A held key's repeated keydowns are not new presses, and neither is a click the shell plays
        // for a script's `el.click()` (the click flag names that case).
        let repeat = init
            .iter()
            .any(|(name, v)| *name == "repeat" && matches!(v, Val::Bool(true)));
        let activates = !repeat
            && self.click_flag.get().is_none()
            && matches!(
                ty,
                "click" | "dblclick" | "mousedown" | "mouseup" | "keydown" | "keyup" | "submit"
            );
        if activates {
            USER_ACTIVATION.with(|flag| flag.set(true));
        }
        let outcome = self.fire(ty, bubbles, chain, init);
        if activates {
            USER_ACTIVATION.with(|flag| flag.set(false));
        }
        self.run_added();
        outcome
    }

    /// [`Js::dispatch`] without running the scripts the listeners added.
    fn fire(&self, ty: &str, bubbles: bool, chain: &[NodeId], init: &[(&str, Val)]) -> Outcome {
        let bits: Option<u32> = self.host("dispatch", |ctx| {
            let o = Object::new(ctx.clone())?;
            o.set("type", ty)?;
            o.set("bubbles", bubbles)?;
            o.set("chain", chain.iter().map(|&i| fid(i)).collect::<Vec<_>>())?;
            for (k, v) in init {
                match v {
                    Val::Num(x) => o.set(*k, *x)?,
                    Val::Str(x) => o.set(*k, x.as_str())?,
                    Val::Bool(x) => o.set(*k, *x)?,
                }
            }
            Ok(o.into_value())
        });
        let bits = bits.unwrap_or(0);
        Outcome {
            prevented: bits & 1 != 0,
            stopped: bits & 2 != 0,
        }
    }

    /// `DOMContentLoaded` (on document) or `load` (on window).
    pub fn lifecycle(&self, ty: &str) {
        // `document.readyState` moves first, so a listener reads the stage its event marks.
        match ty {
            "DOMContentLoaded" => self.ready.set(ReadyState::Interactive),
            "load" => self.ready.set(ReadyState::Complete),
            _ => {}
        }
        let _: Option<()> = self.host("lifecycle", |ctx| {
            Ok(rquickjs::String::from_str(ctx.clone(), ty)?.into_value())
        });
    }

    /// The viewport moved: one `scroll` event at the document and window, with the new offset as
    /// `scrollY`. A scroll that moved nothing is the shell's business to filter out.
    pub fn scrolled(&self, y: f64) {
        // The listener this wakes reads `window.scrollY` as the new offset.
        self.scroll_y.set(y);
        let _: Option<()> = self.host("scrolled", |ctx| {
            Ok(rquickjs::Value::new_number(ctx.clone(), y))
        });
    }

    /// A glide the shell ran has ended: one `scrollend` event at the document and window, once, after
    /// the last `scroll` of the glide.
    pub fn scroll_ended(&self) {
        let _: Option<()> = self.host("scrollEnded", |ctx| {
            Ok(rquickjs::Value::new_undefined(ctx.clone()))
        });
    }

    /// The viewport's CSS size changed (a window resize or a zoom): one `resize` event at the window.
    /// Folding several changes into one event is the shell's business.
    pub fn resized(&self) {
        let _: Option<()> = self.host("resized", |ctx| {
            Ok(rquickjs::Value::new_undefined(ctx.clone()))
        });
    }

    /// Run the timers due at `now`, at most [`MAX_TIMERS_PER_TICK`] callbacks, and give the page the
    /// `MediaQueryList` `change`s a scheme flip owes it; returns how many callbacks ran.
    pub fn tick(&self, now: Instant) -> usize {
        // Heavy pages run their scripts in slices: while parser scripts are still due, nothing of the
        // page's own runs between two of them — no timer, no added script — so the page sees the order
        // one uninterrupted run gives it. The tick after `load` runs what waited.
        let loading = self.scripts_running();
        let ran = if loading {
            0
        } else {
            let ran = self.run_timers(now) + usize::from(self.media_scheme_changed());
            self.run_added();
            ran
        };
        if let Err(e) = self.idb.borrow_mut().flush(false, now) {
            self.log_error(format!("meow-js: indexedDB: {e}"));
        }
        // After the callbacks: a timer's `setItem` is part of this tick, and the file is written at most
        // once a second. A failed write keeps the map dirty and the next tick retries it; a batched
        // write the merge dropped for the quota is reported once. Only a clean store that asked for a
        // `storage` listener polls the origin file, at most once each `STORAGE_POLL_GAP`, and reads it
        // only when its size or modification time may have moved.
        let (result, dropped, events) = {
            let mut storage = self.storage.borrow_mut();
            let result = storage.flush(false, now);
            let dropped = storage.take_dropped();
            let events = if !loading && result.is_ok() {
                storage.poll(now)
            } else {
                Vec::new()
            };
            (result, dropped, events)
        };
        if let Err(e) = result {
            self.log_error(format!("meow-js: storage: {e}"));
        }
        if let Some(message) = dropped {
            self.log_error(message);
        }
        self.dispatch_storage(events);
        ran
    }

    /// Dispatch another tab's `localStorage` changes on the window as one non-bubbling `storage`
    /// event per changed key; the prelude builds each event with this tab's URL and `localStorage`.
    fn dispatch_storage(&self, events: Vec<(String, Option<String>, Option<String>)>) {
        if events.is_empty() {
            return;
        }
        let _: Option<()> = self.host("storageChanged", |ctx| {
            let init = Object::new(ctx.clone())?;
            init.set(
                "keys",
                events
                    .iter()
                    .map(|(key, _, _)| key.clone())
                    .collect::<Vec<_>>(),
            )?;
            init.set(
                "oldValue",
                events
                    .iter()
                    .map(|(_, old, _)| old.clone())
                    .collect::<Vec<_>>(),
            )?;
            init.set(
                "newValue",
                events
                    .iter()
                    .map(|(_, _, new)| new.clone())
                    .collect::<Vec<_>>(),
            )?;
            Ok(init.into_value())
        });
    }

    /// Walk the page's `MediaQueryList`s when the shell's scheme changed since this document last
    /// looked: the native is asked again, and every list whose answer flipped gets one `change`. This
    /// runs on the event loop's tick, not in the caller that set the scheme, so no handler runs inside
    /// [`set_prefers_dark`]. The walk is bounded by the lists the page has given a `change` listener
    /// to, and it lives in the document's own prelude, so a page that is gone keeps nothing alive.
    fn media_scheme_changed(&self) -> bool {
        let changed = SCHEME_GEN.load(std::sync::atomic::Ordering::Relaxed);
        if changed == self.scheme_gen.get() {
            return false;
        }
        self.scheme_gen.set(changed);
        let _: Option<()> = self.host("mediaSchemeChanged", |ctx| {
            Ok(rquickjs::Value::new_undefined(ctx.clone()))
        });
        true
    }

    /// [`Js::tick`] without running the scripts the callbacks added.
    fn run_timers(&self, now: Instant) -> usize {
        let ms = page_ms(self.t0, now);
        self.host::<u32>("tick", |c| Ok(rquickjs::Value::new_number(c.clone(), ms)))
            .unwrap_or(0) as usize
    }

    /// When the next timer is due (a timer in the past is due now); `None` if there is none or it is too far off.
    pub fn next_due(&self) -> Option<Instant> {
        let ms: Option<f64> = self
            .host::<Option<f64>>("next", |c| Ok(rquickjs::Value::new_undefined(c.clone())))
            .flatten();
        // Up to the next whole step of the coarse clock, so the deadline's own page time is at or past
        // the due it was built from (see `page_ms`). A due no `Duration` or `Instant` can hold — a page
        // can ask for `setTimeout(f, Infinity)`, and a due that is no number at all is no deadline
        // either — is no deadline rather than a panic in the event loop; a deadline in the past would
        // only spin it.
        ms.and_then(due_offset).and_then(|d| self.t0.checked_add(d))
    }

    /// Adds a worker whose outbox already holds `messages` messages, as a worker that outran the
    /// page's polls leaves it; the page has no `Worker` object for it, so its messages go nowhere.
    /// A `#[doc(hidden)]` test seam: it lets a test fill a worker's queue before a poll, so the batch
    /// one poll takes is counted without racing a worker thread.
    #[doc(hidden)]
    pub fn queue_worker_messages(&self, messages: usize) {
        let id = -1.0 - self.workers.borrow().len() as f64;
        self.workers
            .borrow_mut()
            .push(worker::WorkerHandle::backlog(id, messages));
    }

    /// Settle every `fetch()` whose response has arrived: the page's promise resolves or rejects, and
    /// the microtasks it queued run before this returns. The event loop calls this; it returns how many
    /// fetches settled (the caller redraws if any did).
    pub fn poll_fetches(&self) -> usize {
        let done: Vec<(f64, Fetched)> = {
            let mut in_flight = self.fetches.borrow_mut();
            let mut done = Vec::new();
            in_flight.retain(|fetch| match fetch.rx.try_recv() {
                Ok(result) => {
                    // A beacon's result is dropped here: the page has no promise to settle and must
                    // not be woken as if a response had arrived.
                    if !fetch.ignored {
                        done.push((fetch.id, result));
                    }
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                // The thread ended without answering: nothing will settle this promise, and keeping the
                // entry would have the loop wake for it forever.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
            });
            done
        };
        for (id, result) in &done {
            let _: Option<()> = self.host("fetchDone", |ctx| {
                let init = Object::new(ctx.clone())?;
                init.set("id", *id)?;
                init.set("status", result.status)?;
                let headers: Vec<String> = result
                    .headers
                    .iter()
                    .flat_map(|(name, value)| [name.clone(), value.clone()])
                    .collect();
                init.set("headers", headers)?;
                init.set("url", result.final_url.as_str())?;
                init.set("redirected", result.redirected)?;
                match (&result.error, &result.body) {
                    (Some(error), _) => init.set("error", error.as_str())?,
                    (None, Some(body)) => {
                        init.set("body", body.as_str())?;
                        if let Some(bytes) = &result.bytes {
                            init.set("bytes", ArrayBuffer::new_copy(ctx.clone(), bytes)?)?;
                        }
                    }
                    (None, None) => {}
                }
                Ok(init.into_value())
            });
        }
        // Added scripts whose `src` arrived run now, each before the next is looked at (M6).
        let scripts: Vec<(NodeId, String, Result<String, String>)> = {
            let mut in_flight = self.script_fetches.borrow_mut();
            let mut arrived = Vec::new();
            in_flight.retain(|fetch| match fetch.rx.try_recv() {
                Ok(result) => {
                    arrived.push((fetch.id, fetch.label.clone(), result));
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let lost = Err("the script fetch ended without an answer".to_owned());
                    arrived.push((fetch.id, fetch.label.clone(), lost));
                    false
                }
            });
            arrived
        };
        let settled = done.len() + scripts.len() + self.poll_workers();
        for (id, label, source) in scripts {
            self.run_added_script(id, &label, source, true);
        }
        let socket_events = self.poll_sockets();
        self.run_added();
        settled + socket_events
    }

    /// Hand the page what its sockets received since the last poll: at most
    /// [`socket::EVENTS_PER_POLL`] events a socket, each one dispatched before the next is taken.
    /// A socket that closed, or whose thread ended, leaves the list. Returns how many were handed over.
    fn poll_sockets(&self) -> usize {
        let mut events: Vec<(f64, socket::SocketEvent)> = Vec::new();
        self.sockets.borrow_mut().retain(|s| {
            for _ in 0..socket::EVENTS_PER_POLL {
                match s.events.try_recv() {
                    Ok(event) => {
                        s.taken(&event);
                        let closed = matches!(event, socket::SocketEvent::Closed(..));
                        events.push((s.id, event));
                        if closed {
                            return false;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => return true,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        events.push((
                            s.id,
                            socket::SocketEvent::Closed(1006, String::new(), false),
                        ));
                        return false;
                    }
                }
            }
            true
        });
        let count = events.len();
        for (id, event) in events {
            let _: Option<()> = self.host("wsEvent", |ctx| {
                let o = Object::new(ctx.clone())?;
                o.set("id", id)?;
                match event {
                    socket::SocketEvent::Open(protocol) => {
                        o.set("kind", "open")?;
                        o.set("protocol", protocol)?;
                    }
                    socket::SocketEvent::Text(text) => {
                        o.set("kind", "message")?;
                        o.set("data", text)?;
                    }
                    socket::SocketEvent::Binary(bytes) => {
                        o.set("kind", "message")?;
                        o.set(
                            "bytes",
                            rquickjs::ArrayBuffer::new_copy(ctx.clone(), &bytes)?,
                        )?;
                    }
                    socket::SocketEvent::Error => o.set("kind", "error")?,
                    socket::SocketEvent::Closed(code, reason, clean) => {
                        o.set("kind", "close")?;
                        o.set("code", code)?;
                        o.set("reason", reason)?;
                        o.set("clean", clean)?;
                    }
                }
                Ok(o.into_value())
            });
        }
        count
    }

    /// True while a `fetch()`, or the `src` of a script the page added, is still in flight, so the event
    /// loop knows to wake and collect it.
    pub fn has_pending_fetches(&self) -> bool {
        !self.fetches.borrow().is_empty()
            || !self.script_fetches.borrow().is_empty()
            || !self.sockets.borrow().is_empty()
            || !self.workers.borrow().is_empty()
    }

    /// Hand the page what its workers sent since the last poll, in order: a `message` or an `error` on
    /// the `Worker` object. A worker whose thread has ended leaves the list. Returns how many events.
    fn poll_workers(&self) -> usize {
        let (events, gone) = {
            let mut workers = self.workers.borrow_mut();
            let mut events = Vec::new();
            let mut gone = Vec::new();
            // A bounded batch per worker and poll, as for sockets: a worker refills its queue while
            // this drains it, so draining until empty need not end.
            workers.retain(|w| {
                for _ in 0..socket::EVENTS_PER_POLL {
                    match w.rx.try_recv() {
                        Ok(event) => events.push((w.id, event)),
                        Err(std::sync::mpsc::TryRecvError::Empty) => return true,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            gone.push(w.id);
                            return false;
                        }
                    }
                }
                true
            });
            (events, gone)
        };
        let count = events.len();
        for (id, event) in events {
            let _: Option<()> = self.host("workerEvent", |ctx| {
                let init = Object::new(ctx.clone())?;
                init.set("id", id)?;
                match event {
                    worker::FromWorker::Message(json) => {
                        init.set("type", "message")?;
                        init.set("data", json)?;
                    }
                    worker::FromWorker::Error(why) => {
                        init.set("type", "error")?;
                        init.set("data", why)?;
                    }
                }
                Ok(init.into_value())
            });
        }
        for id in gone {
            let _: Option<()> = self.host("workerGone", |ctx| {
                Ok(rquickjs::Value::new_number(ctx.clone(), id))
            });
        }
        count
    }

    /// Run the scripts the page added since the last pass (M6, [`Added`]): the inline ones now, in the order
    /// they were inserted; an external one is fetched on its own thread, through the loader the parsed
    /// scripts use, and runs when [`Js::poll_fetches`] collects it. Past [`MAX_ADDED_SCRIPTS`] a script is
    /// refused with an error. Call with the page's document entered ([`Js::enter`]).
    ///
    /// F4: a pass costs the tree, not everything the page ever created. Only a tree change can add an entry
    /// or connect one, so a page that has not touched the document pays one counter read here (P2-8), and the
    /// connected entries are taken in a single scan and then run in insertion order — before that, every turn
    /// rescanned every entry and walked its parent chain, so one append could hold the window thread for
    /// seconds outside the budget.
    fn run_added(&self) {
        let mut changes = self.tree_changes.get();
        if self.added_pass.replace(Some(changes)) == Some(changes) {
            return;
        }
        // F4: the pass is Rust, where the interrupt handler cannot reach, so it is held to the page's budget
        // like any JS — its time is charged and it stops at the end of this call's slice. The tracking cap
        // bounds how many passes a document can make in all; this bounds each one.
        let start = self.reset_budget();
        loop {
            let batch = self.take_connected_added();
            if batch.is_empty() {
                break;
            }
            for (id, source, base, number, written) in batch {
                self.run_one_added(id, source, base, number, written);
            }
            // Only a script that ran can have made and inserted another, so a pass that changed nothing
            // ends here and the next one waits for the next tree change.
            if self.tree_changes.get() == changes || Instant::now() > self.deadline.get() {
                break;
            }
            changes = self.tree_changes.get();
            self.added_pass.set(Some(changes));
        }
        self.charge(start);
    }

    /// Every waiting script that is in the document, taken out of the list in the order the page inserted
    /// them, with its source (`None`: not a classic script), the document's base URL, its number, which
    /// labels an inline one and says when the cap has been passed, and whether `document.write` wrote it.
    fn take_connected_added(&self) -> Vec<TakenScript> {
        let d = self.shared.borrow();
        let mut added = self.added.borrow_mut();
        let mut batch: Vec<(u64, NodeId, bool)> = added
            .waiting
            .iter()
            .filter_map(|w| Some((w.order?, w.id, w.written)))
            .filter(|&(_, id, _)| connected(&d, id))
            .collect();
        batch.sort_unstable();
        batch
            .into_iter()
            .map(|(_, id, written)| {
                added.waiting.retain(|w| w.id != id);
                added.started += 1;
                (
                    id,
                    d.get_node(id).and_then(classic_source),
                    Some(d.url().clone()),
                    added.started,
                    written,
                )
            })
            .collect()
    }

    fn read_import_map(&self, node: &blitz_dom::Node, base: &url::Url, after_module: bool) {
        let ignored = |why| {
            push_error(
                &mut self.errors.borrow_mut(),
                format!("meow-js: import map ignored: {why}"),
            );
        };
        if node.attr(LocalName::from("src")).is_some() {
            ignored("it must be inline");
            return;
        }
        let text = node.text_content();
        if !self
            .policy
            .borrow()
            .allows_inline_script(&text, node.attr(LocalName::from("nonce")))
        {
            return;
        }
        {
            let mut state = self.modules.borrow_mut();
            if after_module || state.started {
                ignored("a module has already started");
                return;
            }
            if state.import_map_seen {
                ignored("only one import map is allowed");
                return;
            }
            state.import_map_seen = true;
        }
        let start = self.reset_budget();
        let map = self.ctx.with(|ctx| {
            modules::ImportMap::parse(&ctx, base, &text)
                .catch(&ctx)
                .ok()
        });
        self.charge(start);
        match map {
            Some(map) => self.modules.borrow_mut().import_map = map,
            None => ignored("invalid JSON or import map structure"),
        }
    }

    /// One taken script: run it, fetch it, or refuse it past the cap. A script of another type (a data
    /// block) is dropped, and so is an inline one with no text yet — shortcut: a browser would still run
    /// the latter once text is added.
    fn run_one_added(
        &self,
        id: NodeId,
        source: Option<ScriptSource>,
        base: Option<url::Url>,
        number: usize,
        written: bool,
    ) {
        if source.is_none() && number <= MAX_ADDED_SCRIPTS {
            let doc = self.shared.borrow();
            if let Some(node) = doc.get_node(id).filter(|node| is_import_map(node)) {
                self.read_import_map(node, doc.url(), false);
            }
        }
        let Some(source) = source else {
            return;
        };
        let label = match &source {
            ScriptSource::External { src, .. } => src.clone(),
            ScriptSource::Inline(_) => format!("added #{number}"),
        };
        let external = matches!(source, ScriptSource::External { .. });
        if number > MAX_ADDED_SCRIPTS {
            let why = format!("too many scripts added (over {MAX_ADDED_SCRIPTS})");
            self.run_added_script(id, &label, Err(why), external);
            return;
        }
        // S13: a script the page's policy refuses never runs. One the page appended is held to the
        // added rule (which admits it under `'strict-dynamic'`, CSP3); one `document.write` wrote is
        // parser-inserted, and that trust does not reach it, so it is judged as a parsed
        // `<script src>` and needs the nonce. A refused inline one is dropped silently (a browser
        // fires nothing for it); a refused external one is a failed load, so it gets the `error`
        // event that carries.
        let nonce = self
            .shared
            .borrow()
            .get_node(id)
            .and_then(|node| node.attr(LocalName::from("nonce")).map(str::to_owned));
        match &source {
            ScriptSource::Inline(text)
                if !self
                    .policy
                    .borrow()
                    .allows_inline_script(text, nonce.as_deref()) =>
            {
                return;
            }
            ScriptSource::External { src, .. } => {
                let refused = match (
                    base.as_ref(),
                    base.as_ref().and_then(|base| script_url(base, src)),
                ) {
                    (Some(base), Some(url)) => {
                        let policy = self.policy.borrow();
                        !if written {
                            policy.allows_external(base.as_str(), url.as_str(), nonce.as_deref())
                        } else {
                            policy.allows_added_external(
                                base.as_str(),
                                url.as_str(),
                                nonce.as_deref(),
                            )
                        }
                    }
                    _ => false,
                };
                if refused {
                    let why = "refused by the page's Content-Security-Policy".to_owned();
                    self.run_added_script(id, &label, Err(why), true);
                    return;
                }
            }
            ScriptSource::Inline(_) => {}
        }
        if self.shared.borrow().get_node(id).is_some_and(is_module) {
            self.modules.borrow_mut().started = true;
        }
        match source {
            ScriptSource::Inline(text) if !text.trim().is_empty() => {
                self.run_added_script(id, &label, Ok(text), false);
            }
            ScriptSource::Inline(_) => {}
            ScriptSource::External { src, integrity, .. } => {
                // F4: each added `src` is a thread of its own that a server can hold open to its timeout, so
                // they are held to the same limit `fetch()` has; past it the script gets `error` instead of
                // another blocked thread (a page adding hundreds, then reloading, would pile them up).
                let busy = self.script_fetches.borrow().len() >= MAX_PENDING_FETCHES;
                if busy {
                    let why =
                        format!("too many script fetches in flight (limit {MAX_PENDING_FETCHES})");
                    self.run_added_script(id, &label, Err(why), true);
                    return;
                }
                let (tx, rx) = std::sync::mpsc::channel();
                let cross_origin = {
                    let d = self.shared.borrow();
                    cross_origin_module(&d, base.as_ref(), id, &src)
                };
                let referrer = self.policy.borrow().referrer();
                let spawned = thread::Builder::new()
                    .name("meow-js".into())
                    .spawn(move || {
                        tx.send(
                            fetch(
                                base.as_ref(),
                                &src,
                                integrity.as_deref(),
                                cross_origin,
                                referrer,
                            )
                            .map(|(text, _)| text),
                        )
                        .ok();
                    });
                match spawned {
                    Ok(_) => {
                        let pending = AddedFetch { id, label, rx };
                        self.script_fetches.borrow_mut().push(pending);
                    }
                    Err(e) => self.run_added_script(id, &label, Err(e.to_string()), true),
                }
            }
        }
    }

    /// Run one added script as `document.currentScript`, or log why it has no text; an external one then
    /// gets `load`, or `error` when it could not be fetched or was refused.
    fn run_added_script(
        &self,
        id: NodeId,
        label: &str,
        source: Result<String, String>,
        external: bool,
    ) {
        // A module the page added runs as a module, under the URL its imports resolve against; one
        // from another origin is refused, as a parsed one is.
        let module = {
            let d = self.shared.borrow();
            let page = d.url().clone();
            d.get_node(id).filter(|node| is_module(node)).map(|_| {
                if external {
                    let base = self.base.as_ref().or(Some(&page));
                    match page.join(label) {
                        Ok(url) => match modules::refusal(base, &url) {
                            None => Ok(url.to_string()),
                            Some(why) => Err(why),
                        },
                        Err(e) => Err(format!("cannot resolve '{label}': {e}")),
                    }
                } else {
                    let mut name = page;
                    name.set_fragment(Some(&format!("added-module-{}", fid(id))));
                    Ok(name.to_string())
                }
            })
        };
        let (source, module) = match module {
            Some(Err(why)) => (Err(why), None),
            Some(Ok(name)) => (source, Some(name)),
            None => (source, None),
        };
        let loaded = match source {
            Ok(text) => {
                CURRENT_SCRIPT.with(|c| c.set(Some(id)));
                let r = match &module {
                    Some(name) => self.eval_module(name, label, &text),
                    None => self.eval_script(label, &text, external),
                };
                CURRENT_SCRIPT.with(|c| c.set(None));
                if let Err(e) = r {
                    self.log_error(e);
                }
                true
            }
            Err(e) => {
                self.log_error(format!("meow-js: {label}:0: {e}"));
                false
            }
        };
        if external {
            let ty = if loaded { "load" } else { "error" };
            self.fire(ty, false, &[id], &[]);
        }
    }

    /// Run one script, then its microtasks. A throw is reported to the page first — `window.onerror`,
    /// then the window's `error` event — and a throw a handler took is not an error here. One no
    /// handler took is the bounded `meow-js: <label>:<line>: <message>` line.
    pub fn eval(&self, label: &str, src: &str) -> Result<(), String> {
        self.eval_script(label, src, false)
    }

    /// [`eval`](Self::eval) with the page-facing report it wants. `muted` is a `src` script: its bytes
    /// come from a URL the page did not author — another origin, a cookie-carrying same-site URL, a
    /// `file:` sibling — and QuickJS puts the source text in its message (`x is not defined`), so the
    /// page hears the browser's `"Script error."` with no source and line 0 while the engine's own log
    /// line keeps the real message for the user. Every `src` script is muted: a same-origin `src` can
    /// redirect cross-origin and the final URL is not kept.
    fn eval_script(&self, label: &str, src: &str, muted: bool) -> Result<(), String> {
        let start = self.reset_budget();
        let timed_out = || Instant::now() > self.deadline.get();
        let _active = Active::set(&self.handles);
        let r = self.ctx.with(|ctx| -> Result<(), String> {
            let mut opts = rquickjs::context::EvalOptions::default();
            opts.strict = false;
            opts.filename = Some(label.to_owned());
            if let Err(e) = ctx.eval_with_options::<(), _>(src, opts).catch(&ctx) {
                return Err(e.to_string());
            }
            if let Err(job) = ctx.drain_jobs() {
                return Err(job
                    .into_value(&ctx)
                    .map(|v| coerce(&v))
                    .unwrap_or_else(|e| e.to_string()));
            }
            Ok(())
        });
        self.charge(start);
        let Err(raw) = r else { return Ok(()) };
        let timed_out = timed_out();
        let (line, first) = describe_parts(label, &raw);
        let heard = if muted {
            self.report_exception("", "0", "Script error.")
        } else {
            self.report_exception(label, &line, first)
        };
        if heard {
            return Ok(());
        }
        Err(describe(label, &raw, timed_out))
    }

    /// Link and run one module script under the name its imports resolve against: its imports load
    /// through the page's module loader first, and a top-level `await` settles before this returns
    /// (with the jobs it queued). A module's error is not muted: its imports come from the page's
    /// own origin.
    fn eval_module(&self, name: &str, label: &str, src: &str) -> Result<(), String> {
        self.modules.borrow_mut().started = true;
        let start = self.reset_budget();
        let timed_out = || Instant::now() > self.deadline.get();
        let _active = Active::set(&self.handles);
        let r = self.ctx.with(|ctx| -> Result<(), String> {
            let module = modules::declare(&ctx, name, src).and_then(rquickjs::Module::eval);
            let promise = match module.catch(&ctx) {
                Ok((_, promise)) => promise,
                Err(e) => return Err(e.to_string()),
            };
            if let Err(job) = ctx.drain_jobs() {
                return Err(job
                    .into_value(&ctx)
                    .map(|v| coerce(&v))
                    .unwrap_or_else(|e| e.to_string()));
            }
            match promise.result::<rquickjs::Value>() {
                Some(Err(rquickjs::Error::Exception)) => Err(coerce(&ctx.catch())),
                Some(Err(e)) => Err(e.to_string()),
                _ => Ok(()),
            }
        });
        self.charge(start);
        let Err(raw) = r else { return Ok(()) };
        let timed_out = timed_out();
        let (line, first) = describe_parts(label, &raw);
        if self.report_exception(label, &line, first) {
            return Ok(());
        }
        Err(describe(label, &raw, timed_out))
    }

    /// Report a throw that unwound to Rust (a `<script>`'s) to the page: the legacy
    /// `window.onerror(message, source, line, col, error)` first, then the window's `error` event,
    /// both through the prelude. Returns whether a handler took it. The thrown value is gone by the
    /// time the engine returns, so the event carries the message and the script's name and line, and
    /// a null `error`.
    fn report_exception(&self, label: &str, line: &str, message: &str) -> bool {
        // A page whose budget is gone cannot run a handler, and calling into it would only throw:
        // the caller's log line is the report then.
        if Instant::now() >= self.page_deadline.get() {
            return false;
        }
        let line = line.parse::<u64>().unwrap_or(0);
        let handled: Option<bool> = self.host("error", |ctx| {
            let o = Object::new(ctx.clone())?;
            o.set("message", message)?;
            o.set("source", label)?;
            o.set("line", line)?;
            o.set("col", 0)?;
            Ok(o.into_value())
        });
        handled.unwrap_or(false)
    }
}

/// Whether every cached layout link Blitz's rect walk follows from `node` (`layout_parent` and
/// `containing_block()`, transitively) names a live node. A script that moves `node` and then drops
/// its old ancestors (`innerHTML`, `textContent`) before the next layout leaves a freed key there,
/// and `get_client_bounding_rect` indexes it and panics. The visited set bounds the walk by the tree
/// size and survives a link that cycles. Public so a geometry caller outside this crate (the shell's
/// find-in-page step) can refuse the same dead link before it reads a rect.
pub fn layout_links_live(doc: &BaseDocument, node: NodeId) -> bool {
    let mut seen = std::collections::HashSet::new();
    let mut todo = vec![node];
    while let Some(id) = todo.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(n) = doc.get_node(id) else {
            return false;
        };
        todo.extend(n.layout_parent.get());
        todo.extend(n.containing_block());
    }
    true
}

/// Scroll the viewport to align `node` in the requested block mode, and sideways in the nearest
/// alignment (a page's `scrollIntoView` default). The rect is the one
/// the layout already has, so no style or layout pass runs, and a node with no box (`display:none`, or
/// not in the document) leaves the scroll where it was. A node whose cached layout links a script has
/// invalidated is refused rather than handed to Blitz's panicking walk; a non-atomic inline scrolls
/// its paragraph, because its own fragments are read from a cached text layout the same script can
/// leave naming a freed element.
pub fn scroll_into_view(doc: &mut BaseDocument, node: NodeId, block: &str) {
    let dy = scroll_into_view_delta(doc, node, block);
    let dx = scroll_into_view_x_delta(doc, node);
    if dx.is_none() && dy.is_none() {
        return;
    }
    // `scroll_viewport_by`'s offsets are inverted, as `interact::apply_scroll` and `scroll_to` write
    // them. Both axes are written in one move, as the viewport's glide carries both.
    doc.scroll_viewport_by(-dx.unwrap_or(0.0), -dy.unwrap_or(0.0));
    doc.shell_provider.request_redraw();
}

/// How far `scroll_into_view` would move the viewport sideways for `node`: its box brought into the
/// window in the nearest alignment (`inline` is not read yet), already held to +/-1e9; `None` when
/// it would not move it (no box, not in the document, or already in view).
fn scroll_into_view_x_delta(doc: &BaseDocument, node: NodeId) -> Option<f64> {
    let (_, rect) = into_view_box(doc, node)?;
    let viewport_w = f64::from(doc.viewport().window_size.0) / doc.viewport().scale_f64();
    let start = rect.x;
    let end = start + rect.width - viewport_w;
    let delta = if start > 0.0 && end > 0.0 {
        start.min(end)
    } else if start < 0.0 && end < 0.0 {
        start.max(end)
    } else {
        0.0
    };
    let delta = delta.clamp(-1e9, 1e9);
    (delta != 0.0).then_some(delta)
}

/// How far `scroll_into_view` would move the viewport down for `node` and `block`, already held to
/// +/-1e9; `None` when it would not move it (no box, not in the document, or already in place).
pub fn scroll_into_view_delta(doc: &BaseDocument, node: NodeId, block: &str) -> Option<f64> {
    scroll_into_view_delta_shifted(doc, node, block, 0.0)
}

/// [`scroll_into_view_delta`] for `node` as it will stand once its scroll container has moved its
/// content up by `shift` px (`box_into_view`'s glide), so the viewport aims at where the element lands.
pub fn scroll_into_view_delta_shifted(
    doc: &BaseDocument,
    node: NodeId,
    block: &str,
    shift: f64,
) -> Option<f64> {
    let (_, rect) = into_view_box(doc, node)?;
    let viewport_h = f64::from(doc.viewport().window_size.1) / doc.viewport().scale_f64();
    let start = rect.y - shift;
    let end = start + rect.height - viewport_h;
    let delta = match block {
        "center" => start + (rect.height - viewport_h) / 2.0,
        "end" => end,
        "nearest" if start > 0.0 && end > 0.0 => start.min(end),
        "nearest" if start < 0.0 && end < 0.0 => start.max(end),
        "nearest" => 0.0,
        _ => start,
    };
    let delta = delta.clamp(-1e9, 1e9);
    (delta != 0.0).then_some(delta)
}

/// One scroll container's move that brings an element into its view (Box scrolls glide).
#[derive(Debug, Clone, Copy)]
struct BoxIntoView {
    node: NodeId,
    x: f64,
    y: f64,
    /// How far the move carries the element up the page.
    shift: f64,
}

/// The move of the innermost scroll container around `node` that aligns it in that box's padding box
/// for `block`, as the viewport aligns it; `None` when no ancestor below the root scrolls on y, or the
/// box is already where it would go.
fn box_into_view(doc: &BaseDocument, node: NodeId, block: &str) -> Option<BoxIntoView> {
    let (target, rect) = into_view_box(doc, node)?;
    let root = doc.try_root_element().map(|r| r.id);
    let mut at = doc.get_node(target)?.parent;
    while let Some(id) = at {
        if Some(id) == root {
            return None;
        }
        let found = doc.get_node(id)?;
        let (_, max) = doc.node_scroll_bounds(id, true);
        if max.y > 0.0 && found.is_element() {
            // Blitz's rect for a scroll container is already moved up by the box's own offset, as
            // its content is, so the element's place in the box's content is the plain difference.
            let outer = doc.get_client_bounding_rect(id)?;
            let border = f64::from(found.final_layout().border.top);
            let client_h = f64::from(found.client_height());
            let here = *found.scroll_offset();
            let top = rect.y - (outer.y + border);
            let start = top;
            let end = top + rect.height - client_h;
            let y = match block {
                "center" => top + (rect.height - client_h) / 2.0,
                "end" => end,
                "nearest" if start < here.y => start,
                "nearest" if end > here.y => end,
                "nearest" => here.y,
                _ => start,
            }
            .clamp(0.0, max.y);
            if y == here.y {
                return None;
            }
            return Some(BoxIntoView {
                node: id,
                x: here.x,
                y,
                shift: y - here.y,
            });
        }
        at = found.parent;
    }
    None
}

/// The node whose box `scrollIntoView` aims at for `node`, and that box: `None` for no box, a node
/// out of the document, or a cached layout a script has invalidated.
fn into_view_box(doc: &BaseDocument, node: NodeId) -> Option<(NodeId, blitz_dom::BoundingRect)> {
    let found = doc.get_node(node)?;
    if !found.flags.is_in_document() {
        return None;
    }
    let inline = found.is_non_atomic_inline();
    if !layout_links_live(doc, node) {
        return None;
    }
    // A non-atomic inline has no box: Blitz would union its fragments by walking the inline root's
    // cached text layout, whose span ids a script can free before the next layout (a panicking
    // unwrap). The root's own box is reached only through the links just checked, and the root is
    // never a non-atomic inline, so the rect read below takes the plain geometry path.
    let target = if inline {
        doc.get_node(node)
            .and_then(|n| n.inline_root_ancestor())?
            .id
    } else {
        node
    };
    let rect = doc.get_client_bounding_rect(target)?;
    // A `display:none` box has no size of its own, and a detached node has no layout at all: neither
    // is scrolled to.
    if rect.width <= 0.0 && rect.height <= 0.0 {
        return None;
    }
    Some((target, rect))
}

/// `s` with control characters escaped (`\u{1b}`), except `\n` and `\t`. Page text reaches the terminal
/// through stderr, and a raw ESC from a page runs as an escape sequence (OSC 52 sets the clipboard, OSC 8
/// a hyperlink, `[2J` clears the screen), so every page-controlled string is printed through [`to_stderr`].
/// The bidi embeddings, overrides and isolates (U+202A-202E, U+2066-2069) are escaped too: they are not
/// `is_control`, yet they reorder the text after them in the terminal and the window title.
pub fn sanitize(s: &str) -> Cow<'_, str> {
    SANITIZED.with(|n| n.set(n.get() + s.len()));
    let control = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    if !s.contains(control) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if control(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// `s` cut to [`MAX_LOG_BYTES`] with [`LOG_CUT`] in place of the tail. A shorter line is borrowed
/// unchanged, and a line already cut is short enough to come back unchanged: `start` logs its errors
/// again after they were retained, and must not append a second marker.
fn cut_log(s: &str) -> Cow<'_, str> {
    if s.len() <= MAX_LOG_BYTES {
        return Cow::Borrowed(s);
    }
    let mut end = MAX_LOG_BYTES - LOG_CUT.len();
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    Cow::Owned(format!("{}{LOG_CUT}", &s[..end]))
}

/// A selection ask in chars, clamped to `text` and turned into the byte offsets the editor counts
/// in: reversed input is normalised to a range the same way round, a range past the end lands at
/// the end, and a value that is not a number counts as 0 — the HTML standard's clamping.
fn clamp_selection(text: &str, start: f64, end: f64) -> (usize, usize) {
    let chars = text.chars().count();
    let index = |n: f64| {
        if n.is_nan() {
            0
        } else {
            n.clamp(0.0, chars as f64) as usize
        }
    };
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(at, _)| at);
    let (start, end) = (index(start), index(end));
    (byte(start.min(end)), byte(start.max(end)))
}

/// Keep the newest [`MAX_ERRORS`] errors, each cut to [`MAX_LOG_BYTES`]. Both error paths (the
/// native `__meow.err` and `Js::log_error`) share this so neither can grow the list without bound.
fn push_error(errors: &mut Vec<String>, e: String) {
    let e = log_text(&e).into_owned();
    if errors.len() == MAX_ERRORS {
        errors.remove(0);
    }
    errors.push(e);
}

/// One line of output, with the page-controlled text escaped ([`sanitize`]) and cut to
/// [`MAX_LOG_BYTES`] ([`cut_log`]).
///
/// Public as the test seam for the stderr cap: a page's `console.log` reaches stderr through here.
pub fn write_line(out: &mut impl std::io::Write, line: &str) -> std::io::Result<()> {
    writeln!(out, "{}", log_text(line))
}

/// `line` escaped ([`sanitize`]) and cut ([`cut_log`]), escaping only the part that can show: escaping
/// never shortens text, so the first [`MAX_LOG_BYTES`] bytes of the escaped line come from at most that
/// many bytes of it. One byte more is kept, so a line that was longer still comes out cut and marked,
/// as it did when the whole line was escaped first; a page that throws a 1 MiB string pays for 4 KiB.
fn log_text(line: &str) -> Cow<'_, str> {
    if line.len() <= MAX_LOG_BYTES {
        return match sanitize(line) {
            Cow::Borrowed(clean) => cut_log(clean),
            Cow::Owned(clean) => Cow::Owned(cut_log(&clean).into_owned()),
        };
    }
    let head = &line[..line.ceil_char_boundary(MAX_LOG_BYTES + 1)];
    Cow::Owned(cut_log(&sanitize(head)).into_owned())
}

/// The components of `url`, in the order the prelude's `URL` and `location` read them (D90): the
/// serialised URL, then protocol with its `:`, hostname, port (`""` when there is none), host (hostname
/// and port), pathname, search with its `?`, hash with its `#`, origin, username and password.
fn url_parts(url: &url::Url) -> Vec<String> {
    vec![
        url.as_str().to_owned(),
        url.scheme().to_owned() + ":",
        url.host_str().unwrap_or_default().to_owned(),
        url.port().map(|p| p.to_string()).unwrap_or_default(),
        url.host_str()
            .map_or_else(String::new, |host| match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            }),
        url.path().to_owned(),
        url.query().map_or_else(String::new, |q| format!("?{q}")),
        url.fragment().map_or_else(String::new, |f| format!("#{f}")),
        url.origin().ascii_serialization(),
        url.username().to_owned(),
        url.password().unwrap_or_default().to_owned(),
    ]
}

/// What the DOM's `createElement` accepts, which is the XML `Name` production: a letter or `_` first,
/// then letters, digits, `_`, `.` and `-` (D90). A browser builds `document.createElement("_")` — the
/// feature test every Modernizr bundle runs — and a name outside this rule is an `InvalidCharacterError`
/// there too. `:` is left out on purpose: this shell has no namespaced tag creation for a page.
fn valid_tag_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// What the shell last told us about the desktop's preference (D90).
fn prefers_dark() -> bool {
    PREFERS_DARK.load(std::sync::atomic::Ordering::Relaxed)
}

/// Does `query` match, given the desktop's colour preference? A media query list is comma-separated
/// alternatives, each a media type and `and`-joined `(feature: value)` clauses. Only the features this
/// shell can answer are answered — `prefers-color-scheme` and `prefers-reduced-motion` — and a feature
/// it cannot know does not match, which is what a browser answers for a feature it has no support for.
fn media_query_matches(query: &str, dark: bool) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    query
        .split(',')
        .any(|alternative| media_alternative_matches(alternative, dark))
}

fn media_alternative_matches(alternative: &str, dark: bool) -> bool {
    // `and` joins clauses; a clause is `(feature: value)`, `(feature)` or a bare media type. Every
    // clause has to hold, so a single miss ends the alternative.
    for clause in alternative.split(" and ") {
        let clause = clause.trim();
        if clause.is_empty() {
            continue;
        }
        let Some(open) = clause.strip_prefix('(') else {
            // A media type: `screen` and `all` match, `print` and anything unknown does not.
            if !clause.eq_ignore_ascii_case("screen") && !clause.eq_ignore_ascii_case("all") {
                return false;
            }
            continue;
        };
        let inner = open.strip_suffix(')').unwrap_or(open);
        let (name, value) = match inner.split_once(':') {
            Some((name, value)) => (name.trim().to_ascii_lowercase(), value.trim().to_owned()),
            None => (inner.trim().to_ascii_lowercase(), String::new()),
        };
        let ok = match name.as_str() {
            // This shell sets no reduced-motion preference, so motion is allowed: `reduce` is the one
            // value that does not match, and `no-preference` (and the bare feature) does.
            "prefers-reduced-motion" => !value.eq_ignore_ascii_case("reduce"),
            "prefers-color-scheme" => {
                if value.eq_ignore_ascii_case("dark") {
                    dark
                } else if value.eq_ignore_ascii_case("light") {
                    !dark
                } else {
                    false
                }
            }
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    // Every clause held; an alternative that named no media type is `all and …`, which matches.
    true
}

/// [`write_line`] to stderr, for the page-controlled strings meow-js logs.
fn to_stderr(line: &str) {
    let _ = write_line(&mut std::io::stderr(), line);
}

/// The stderr line for a page's `console.*` call: `meow-js console: <level>: <message>`.
fn console_line(level: &str, msg: &str) -> String {
    format!("meow-js console: {level}: {msg}")
}

fn coerce(v: &rquickjs::Value<'_>) -> String {
    let text = v.get::<Coerced<String>>().map(|c| c.0);
    let stack = v
        .as_object()
        .and_then(|o| o.get::<_, Coerced<String>>("stack").ok());
    match (text, stack) {
        (Ok(t), Some(s)) => format!("{t}\n{}", s.0),
        (Ok(t), None) => t,
        _ => "unprintable exception".into(),
    }
}

/// `msg` is "Name: message\n    at <eval> (label:LINE:COL)..." (rquickjs CaughtError's Display, or `coerce`).
fn describe(label: &str, msg: &str, timed_out: bool) -> String {
    let (line, first) = describe_parts(label, msg);
    let note = if timed_out {
        " (script budget exceeded)"
    } else {
        ""
    };
    format!("meow-js: {label}:{line}: {first}{note}")
}

/// The place the engine named and the first line of its message: `(<label>:<line>)` in `msg`, and the
/// text before the first newline.
fn describe_parts<'a>(label: &str, msg: &'a str) -> (String, &'a str) {
    let line = msg
        .split_once(&format!("({label}:"))
        .map(|(_, rest)| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "?".into());
    (line, msg.lines().next().unwrap_or("").trim())
}

fn throw<T>(ctx: &Ctx<'_>, msg: &str) -> rquickjs::Result<T> {
    Err(rquickjs::Exception::throw_message(ctx, msg))
}

/// A `RangeError`, for an input past a size cap (J2).
fn throw_range<T>(ctx: &Ctx<'_>, msg: &str) -> rquickjs::Result<T> {
    Err(rquickjs::Exception::throw_range(ctx, msg))
}

/// Refuse a DOM name past [`MAX_NAME_BYTES`] with a `RangeError` (J3). Blitz and stylo store the name
/// outside the JS heap, so the caller charges its bytes to the text budget before the copy.
fn capped_name(ctx: &Ctx<'_>, name: &str) -> rquickjs::Result<()> {
    if name.len() > MAX_NAME_BYTES {
        return throw_range(ctx, "name is longer than 1 KiB");
    }
    Ok(())
}

/// Refuse a selector or a class list past [`MAX_SELECTOR_BYTES`] with a `RangeError`: the parse and
/// the match run inside one native call, which the script interrupt cannot cut.
fn capped_selector(ctx: &Ctx<'_>, s: &str) -> rquickjs::Result<()> {
    if s.len() > MAX_SELECTOR_BYTES {
        return throw_range(ctx, "selector is longer than 4 KiB");
    }
    Ok(())
}

/// Fill `buf` from the OS random source: Linux's `/dev/urandom`, opened and read through std (no
/// dependency). One `crypto.getRandomValues`/`crypto.randomUUID` call is the only caller, and the
/// buffer is already bounded to [`RANDOM_MAX`] there.
fn os_random(buf: &mut [u8]) -> std::io::Result<()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")?.read_exact(buf)
}

fn random_bytes(c: Ctx<'_>, count: f64) -> rquickjs::Result<Vec<u8>> {
    let len = count.max(0.0) as usize;
    if len > RANDOM_MAX {
        return Err(rquickjs::Exception::throw_dom(
            &c,
            "QuotaExceededError",
            "The quota has been exceeded.",
        ));
    }
    let mut buf = vec![0u8; len];
    os_random(&mut buf)
        .map_err(|e| rquickjs::Exception::throw_message(&c, &format!("random: {e}")))?;
    Ok(buf)
}

fn qn(name: &str) -> QualName {
    QualName::new(None, ns!(), LocalName::from(name))
}

/// A live element, or a JS exception: the id may be stale (its node was dropped from the document).
fn element(ctx: &Ctx<'_>, d: &BaseDocument, id: f64) -> rquickjs::Result<NodeId> {
    // Ids cross as `fid` handles; NodeId is versioned, so a dropped node never resolves.
    match d.get_node(unfid(id)) {
        Some(n) if n.is_element() => Ok(n.id),
        _ => throw(ctx, "stale or invalid node handle"),
    }
}

/// Whether a style pass has run on the document: its root element has styles. A document whose root
/// a script took out (into a fragment) has none, and answers no, never a panic (`root_element`
/// unwraps).
fn styled(d: &BaseDocument) -> bool {
    d.try_root_element()
        .is_some_and(|root| root.primary_styles().is_some())
}

/// The geometry list the `geometry` native returns, or `None` when the element has no box.
fn geometry(d: &BaseDocument, id: NodeId) -> Option<Vec<f64>> {
    // No style pass has run yet, so there is no layout to read.
    if !styled(d) {
        return None;
    }
    let node = d.get_node(id)?;
    if !node.flags.is_in_document() {
        return None;
    }
    // A box exists only when this element and every element above it is styled and displayed.
    let mut up = Some(node);
    while let Some(n) = up.filter(|n| n.is_element()) {
        if n.display_style().is_none_or(|s| s.is_none()) {
            return None;
        }
        up = n.parent.and_then(|p| d.get_node(p));
    }
    // The border-box origin in document coordinates: the box's own location, then up through the
    // containing blocks (each of which subtracts its own scroll offset).
    let origin = |n: &blitz_dom::Node| {
        let l = n.final_layout().location;
        match n.containing_block() {
            Some(cb) => n.with(cb).absolute_position(l.x, l.y),
            None => blitz_dom::util::Point { x: l.x, y: l.y },
        }
    };
    let (x, y, w, h) = match node.inline_fragment_boxes() {
        // A non-atomic inline has no box of its own: the union of its line fragments, which sit
        // relative to the inline root's border box.
        Some(frags) => {
            let root = node.inline_root_ancestor()?;
            let at = origin(root);
            let mut r: Option<(f32, f32, f32, f32)> = None;
            for f in frags {
                r = Some(match r {
                    None => (f.left, f.top, f.right, f.bottom),
                    Some((l, t, rr, b)) => (
                        l.min(f.left),
                        t.min(f.top),
                        rr.max(f.right),
                        b.max(f.bottom),
                    ),
                });
            }
            let (l, t, rr, b) = r.unwrap_or_default();
            (at.x + l, at.y + t, rr - l, b - t)
        }
        None => {
            let at = origin(node);
            let size = node.final_layout().size;
            (at.x, at.y, size.width, size.height)
        }
    };
    let scroll = d.viewport_scroll();
    let offset = node.offset_top_left();
    // CSSOM View falls back to `body` when no positioned ancestor qualifies, except for the root,
    // `body` itself and a fixed box; blitz-dom walks containing blocks, which skips `body` for an
    // absolutely placed box.
    let root = d.try_root_element()?.id;
    let parent = node.offset_parent().map(|p| p.id).or_else(|| {
        let body = d.get_node(root)?.children.iter().copied().find(|&k| {
            d.get_node(k)
                .is_some_and(|k| k.data.is_element_with_tag_name(&LocalName::from("body")))
        })?;
        let fixed = d.resolved_style_value(id, "position") == "fixed";
        (id != body && id != root && !fixed).then_some(body)
    });
    let parent = parent.map_or(-1.0, fid);
    Some(vec![
        f64::from(x) - scroll.x,
        f64::from(y) - scroll.y,
        f64::from(w),
        f64::from(h),
        f64::from(offset.x),
        f64::from(offset.y),
        f64::from(w),
        f64::from(h),
        f64::from(node.client_width()),
        f64::from(node.client_height()),
        f64::from(node.scroll_width()),
        f64::from(node.scroll_height()),
        parent,
    ])
}

/// Any live node (element, text or comment), or a JS exception.
fn node(ctx: &Ctx<'_>, d: &BaseDocument, id: f64) -> rquickjs::Result<NodeId> {
    match d.get_node(unfid(id)) {
        Some(n) if n.is_element() || n.is_text_node() || is_comment(n) => Ok(n.id),
        _ => throw(ctx, "stale or invalid node handle"),
    }
}

/// Whether this node is a comment: blitz has no `is_comment` predicate, and its data is the only place
/// the kind says so.
fn is_comment(n: &blitz_dom::Node) -> bool {
    matches!(n.data, NodeData::Comment { .. })
}

/// The deepest a script may make the tree: meow-shell's `depth::MAX_DEPTH + depth::IMPLIED`, which a test in
/// meow-shell keeps equal. The document counts as level 1, as in `depth::measure` (P2-1).
pub const MAX_TREE_DEPTH: usize = 8192 + 3;

/// How deep `id` sits: the node itself and every ancestor up to the document, so the document is 1.
fn depth_of(d: &BaseDocument, id: NodeId) -> usize {
    let mut depth = 0;
    let mut up = Some(id);
    while let Some(a) = up {
        depth += 1;
        up = d.get_node(a).and_then(|n| n.parent);
    }
    depth
}

/// The levels of the subtree at `from`, `from` itself being 1. Iterative, and it stops once past `limit`, so a
/// deep subtree costs at most `limit` levels of walking and cannot overflow the stack.
fn subtree_height(d: &BaseDocument, from: NodeId, limit: usize) -> usize {
    let mut deepest = 0;
    let mut stack = vec![(from, 1usize)];
    while let Some((id, depth)) = stack.pop() {
        deepest = deepest.max(depth);
        if deepest > limit {
            break;
        }
        if let Some(node) = d.get_node(id) {
            stack.extend(node.children.iter().map(|child| (*child, depth + 1)));
        }
    }
    deepest
}

/// Clear every `style` attribute in the subtree at `from`: a fragment a page inserts is inline CSS
/// like the markup the parser read at load, so the page's `style-src-attr` judges it, and the load
/// path's rule applies — the attribute goes, the markup around it stays. Iterative, and the caller
/// has already held the subtree to the node and depth caps, so it is bounded by a tree that exists.
fn drop_style_attributes(d: &mut BaseDocument, from: NodeId) {
    let mut styled = Vec::new();
    let mut stack = vec![from];
    while let Some(id) = stack.pop() {
        let Some(node) = d.get_node(id) else { continue };
        if node.attr(LocalName::from("style")).is_some() {
            styled.push(id);
        }
        stack.extend(node.children.iter().copied());
    }
    if styled.is_empty() {
        return;
    }
    let name = qn("style");
    let mut m = d.mutate();
    for id in styled {
        m.clear_attribute(id, name.clone());
    }
}

/// One thread counted in a browser-wide count until it is dropped: socket, worker and worker-fetch
/// threads can wait on the network after their page let go of them, so their caps count the
/// threads that are alive, not the handles a page still lists. The thread owns its slot, and drops
/// it when it ends (or when it could not be started).
pub(crate) struct LiveSlot(&'static std::sync::atomic::AtomicUsize);

impl LiveSlot {
    /// A slot of `count`, or `None` when `cap` threads already hold one.
    pub(crate) fn take(count: &'static std::sync::atomic::AtomicUsize, cap: usize) -> Option<Self> {
        use std::sync::atomic::Ordering;
        count
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < cap).then_some(n + 1)
            })
            .ok()
            .map(|_| LiveSlot(count))
    }
}

impl Drop for LiveSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

/// HTML-escape `s` for text content the way Blitz's serializer does (`html_escape::encode_text`):
/// `&`, `<` and `>`.
fn push_text_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

/// HTML-escape `s` for a double-quoted attribute value the way Blitz's serializer does
/// (`html_escape::encode_quoted_attribute`): text's three plus `"` and `'`.
fn push_attr_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
}

/// An attribute's name as the HTML fragment serializer writes it (Blitz's `write_attr_name`).
fn push_attr_name(name: &QualName, out: &mut String) {
    match name.ns {
        ns!() | ns!(html) => {}
        ns!(xml) => out.push_str("xml:"),
        ns!(xmlns) if name.local.as_str() == "xmlns" => {}
        ns!(xmlns) => out.push_str("xmlns:"),
        ns!(xlink) => out.push_str("xlink:"),
        _ => {
            if let Some(prefix) = name.prefix.as_deref() {
                out.push_str(prefix);
                out.push(':');
            }
        }
    }
    out.push_str(&name.local);
}

/// Whether a text node's parent is an HTML raw-text element: its text is written unescaped.
fn in_raw_text_element(d: &BaseDocument, node: &blitz_dom::Node) -> bool {
    node.parent
        .and_then(|id| d.get_node(id))
        .and_then(|p| p.element_data())
        .is_some_and(|el| {
            el.name.ns == ns!(html)
                && matches!(
                    el.name.local.as_ref(),
                    "style" | "script" | "xmp" | "iframe" | "noembed" | "noframes" | "plaintext"
                )
        })
}

/// Write `id` and its subtree to `out` as HTML, walking with an explicit stack: the depth cap is
/// 8192, so a recursive serializer would overflow the thread's stack on a page-built tree. The
/// markup is Blitz's `Node::outer_html` (attributes in their stored order, a childless element
/// written `<tag />`, a raw-text element's text unescaped, an anonymous block or the document
/// written as nothing), plus a comment written `<!--data-->` at every depth — Blitz's serializer
/// leaves one out, so `innerHTML` and `outerHTML` lost any comment below the top level.
fn write_html(d: &BaseDocument, id: NodeId, out: &mut String) {
    enum Step {
        Open(NodeId),
        Close(NodeId),
    }
    let mut stack = vec![Step::Open(id)];
    while let Some(step) = stack.pop() {
        let id = match step {
            Step::Open(id) => id,
            Step::Close(id) => {
                if let Some(el) = d.get_node(id).and_then(|n| n.element_data()) {
                    out.push_str("</");
                    out.push_str(&el.name.local);
                    out.push('>');
                }
                continue;
            }
        };
        let Some(node) = d.get_node(id) else { continue };
        match &node.data {
            NodeData::Comment { contents } => {
                out.push_str("<!--");
                out.push_str(contents);
                out.push_str("-->");
            }
            NodeData::Text(data) => {
                if in_raw_text_element(d, node) {
                    out.push_str(data.content.as_str());
                } else {
                    push_text_escaped(out, data.content.as_str());
                }
            }
            NodeData::Element(data) => {
                out.push('<');
                out.push_str(&data.name.local);
                for attr in data.attrs() {
                    out.push(' ');
                    push_attr_name(&attr.name, out);
                    out.push_str("=\"");
                    push_attr_escaped(out, &attr.value);
                    out.push('"');
                }
                if node.children.is_empty() {
                    out.push_str(" />");
                } else {
                    out.push('>');
                    stack.push(Step::Close(id));
                    stack.extend(node.children.iter().rev().copied().map(Step::Open));
                }
            }
            NodeData::AnonymousBlock(_) | NodeData::Document(_) => {}
        }
    }
}

/// How many bytes of markup one `innerHTML` parse is fed between two looks at the script deadline
/// (An innerHTML call stops at the budget). The parse costs what it builds, so the overrun past the
/// deadline is at most one piece's work: about 13 ms in a debug build for the heaviest markup the node
/// budget admits (16 KiB that reopens 42 formatting elements per paragraph, 411 ms whole).
const HTML_PIECE: usize = 512;

/// `element`'s children replaced by `html` parsed in its context, or `false` and nothing changed when
/// `deadline` passed first (An innerHTML call stops at the budget). html5ever builds the fragment under
/// a root of its own beside the document's, fed [`HTML_PIECE`] bytes at a time with the deadline checked
/// before each piece; only a parse that finished replaces the children, so a cut one leaves the element
/// exactly as it was and drops what it built. The same parser, options and move as Blitz's own
/// `set_inner_html`, in the order that makes the cut free: parse first, then swap.
fn set_inner_html_until(
    d: &mut BaseDocument,
    element: NodeId,
    html: &str,
    deadline: Instant,
) -> bool {
    use html5ever::tendril::{ByteTendril, TendrilSink};
    let mut m = d.mutate();
    let document = m.doc.root_node().id;
    let opts = html5ever::ParseOpts {
        tokenizer: html5ever::tokenizer::TokenizerOpts::default(),
        tree_builder: html5ever::tree_builder::TreeBuilderOpts {
            exact_errors: false,
            scripting_enabled: false,
            iframe_srcdoc: false,
            drop_doctype: true,
            quirks_mode: html5ever::tree_builder::QuirksMode::NoQuirks,
        },
    };
    let finished = {
        let sink = blitz_html::DocumentHtmlParser::new(&mut m);
        let mut parser =
            html5ever::driver::parse_fragment_for_element(sink, opts, element, false, None)
                .from_utf8();
        let mut cut = false;
        for piece in html.as_bytes().chunks(HTML_PIECE) {
            if Instant::now() > deadline {
                cut = true;
                break;
            }
            parser.process(ByteTendril::from_slice(piece));
        }
        if !cut {
            parser.finish();
        }
        !cut
    };
    let Some(fragment) = m.last_child_id(document) else {
        return finished;
    };
    if finished {
        m.remove_and_drop_all_children(element);
        let children = m.child_ids(fragment);
        m.append_children(element, &children);
    }
    m.remove_and_drop_node(fragment);
    finished
}

/// The nodes one `setHtml` parse can add, estimated from the markup before the parse: one per start
/// tag plus, for each non-formatting start tag, one clone per open formatting element (the
/// active-formatting reconstruction). An estimate, not a measurement: the list is simpler than the
/// parser's adoption agency, and a `<` in text or an attribute over-counts; over-counting only
/// refuses sooner. A formatting start tag itself does not reconstruct the other entries — they are
/// still on the parser's open stack — so counting them made 4 000 nested `<i>` estimate millions
/// and refused a real fragment (`tree_depth`); only the tags that can reopen a closed entry count.
fn estimated_nodes(s: &str) -> usize {
    // HTML's formatting elements: the list a block start tag reconstructs.
    const FORMATTING: [&[u8]; 14] = [
        b"a", b"b", b"big", b"code", b"em", b"font", b"i", b"nobr", b"s", b"small", b"strike",
        b"strong", b"tt", b"u",
    ];
    let bytes = s.as_bytes();
    let mut estimated = 0usize;
    let mut open: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'<' {
            at += 1;
            continue;
        }
        let end = bytes.get(at + 1) == Some(&b'/');
        let name_at = at + if end { 2 } else { 1 };
        let Some(first) = bytes.get(name_at) else {
            break;
        };
        if !first.is_ascii_alphabetic() {
            at += 1;
            continue;
        }
        let mut name_end = name_at + 1;
        while bytes
            .get(name_end)
            .is_some_and(|byte| !matches!(*byte, b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'>'))
        {
            name_end += 1;
        }
        let name = &bytes[name_at..name_end];
        if end {
            // A well-formed close removes its entry; anything above stays open, which over-counts.
            if let Some(open_at) = open
                .iter()
                .rposition(|open_name| open_name.eq_ignore_ascii_case(name))
            {
                open.remove(open_at);
            }
        } else {
            let formatting = FORMATTING
                .iter()
                .any(|formatting| name.eq_ignore_ascii_case(formatting));
            estimated = if formatting {
                estimated.saturating_add(1)
            } else {
                estimated.saturating_add(1).saturating_add(open.len())
            };
            if formatting {
                open.push(name);
            }
        }
        at = name_end;
    }
    estimated
}

/// A `RangeError` when putting `child`'s subtree under a parent `parent_depth` levels deep would pass
/// [`MAX_TREE_DEPTH`]. Style, layout and the tree's own drop recurse per level, so a deeper tree must never
/// exist, not only be found after the script returns (P2-1).
fn check_depth(
    ctx: &Ctx<'_>,
    d: &BaseDocument,
    parent_depth: usize,
    child: NodeId,
) -> rquickjs::Result<()> {
    if parent_depth + subtree_height(d, child, MAX_TREE_DEPTH) > MAX_TREE_DEPTH {
        return throw_range(ctx, "the tree would nest too deeply");
    }
    Ok(())
}

thread_local! {
    /// The ceiling `setHtml`'s post-parse guard enforces: [`MAX_TREE_DEPTH`], except inside
    /// [`with_measured_depth_limit`]. No markup that passes the two-levels-a-tag precheck has been found
    /// that builds deeper (probed: `<table><td>` pairs build four levels between them, reconstructed
    /// formatting elements about one a tag), so a test can only reach the guard by lowering this.
    static MEASURED_DEPTH: Cell<usize> = const { Cell::new(MAX_TREE_DEPTH) };
}

/// Run `f` with `setHtml`'s measured-depth guard at `limit`. The precheck keeps using
/// [`MAX_TREE_DEPTH`], so the test's string still passes it. This is a test seam, not a setting: the
/// guard it proves is otherwise unreachable through markup that the precheck lets through.
#[doc(hidden)]
pub fn with_measured_depth_limit<T>(limit: usize, f: impl FnOnce() -> T) -> T {
    /// Puts the previous ceiling back even when `f` panics.
    struct Restore(usize);
    impl Drop for Restore {
        fn drop(&mut self) {
            MEASURED_DEPTH.with(|cell| cell.set(self.0));
        }
    }
    let previous = MEASURED_DEPTH.with(|cell| cell.replace(limit));
    let _restore = Restore(previous);
    f()
}

thread_local! {
    /// The page budget a call is clamped to: [`PAGE_BUDGET`], or the value [`with_page_budget`] set.
    static PAGE_BUDGET_OVERRIDE: Cell<Option<Duration>> = const { Cell::new(None) };
    /// The one-script budget: [`SCRIPT_BUDGET`], or the value [`with_script_budget`] set.
    static SCRIPT_BUDGET_OVERRIDE: Cell<Option<Duration>> = const { Cell::new(None) };
    /// How many idle seconds the refill credits per real second: one, or the value
    /// [`with_idle_scale`] set.
    static IDLE_SCALE: Cell<f64> = const { Cell::new(1.0) };
    /// The external-script batch deadline: [`SCRIPT_BATCH_TIMEOUT`], or the value
    /// [`with_batch_deadline`] set.
    static BATCH_DEADLINE: Cell<Option<Duration>> = const { Cell::new(None) };
    /// The external-script body budget: [`MAX_EXTERNAL_BYTES`], or the value
    /// [`with_external_bytes`] set.
    static EXTERNAL_BYTES_OVERRIDE: Cell<Option<usize>> = const { Cell::new(None) };
}

/// The external-script body budget: [`MAX_EXTERNAL_BYTES`], or the value [`with_external_bytes`] set.
/// [`ScriptFetch::start`] and [`collect`] read it on the page's own thread, so a test's budget
/// reaches the workers.
fn external_bytes_cap() -> usize {
    EXTERNAL_BYTES_OVERRIDE
        .with(Cell::get)
        .unwrap_or(MAX_EXTERNAL_BYTES)
}

/// Why the script bodies are refused: the page has spent `cap` bytes of them.
fn body_budget_reason(cap: usize) -> String {
    if cap >= 1 << 20 {
        format!("script bodies over {} MiB", cap >> 20)
    } else {
        format!("script bodies over {cap} bytes")
    }
}

/// The external-script batch deadline: [`SCRIPT_BATCH_TIMEOUT`], or the value [`with_batch_deadline`]
/// set. [`collect`] reads it once, before its workers start, so a test's deadline reaches every one.
fn batch_deadline() -> Duration {
    BATCH_DEADLINE
        .with(Cell::get)
        .unwrap_or(SCRIPT_BATCH_TIMEOUT)
}

/// How many idle seconds the refill credits per real second: one, or the value [`with_idle_scale`]
/// set.
fn idle_scale() -> f64 {
    IDLE_SCALE.with(Cell::get)
}

/// The one-script budget: [`SCRIPT_BUDGET`], or the value [`with_script_budget`] set. Both the call
/// into JS and each callback's reset read it, so a test seam covers the whole call, not its entry.
fn script_budget() -> Duration {
    SCRIPT_BUDGET_OVERRIDE
        .with(Cell::get)
        .unwrap_or(SCRIPT_BUDGET)
}

/// Run `f` with the page budget set to `budget` instead of [`PAGE_BUDGET`]. The page budget charges the
/// wall time a call into JS takes, and a test that spends the node budget has to build ~200 000
/// elements in one native call: how much of the default 5 s that eats is a machine-speed bet, and on a
/// loaded laptop it is all of it, which leaves the next script cut before it can record anything. This
/// is a test seam, not a setting; every other caller keeps [`PAGE_BUDGET`].
#[doc(hidden)]
pub fn with_page_budget<T>(budget: Duration, f: impl FnOnce() -> T) -> T {
    /// Puts the previous budget back even when `f` panics.
    struct Restore(Option<Duration>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PAGE_BUDGET_OVERRIDE.with(|cell| cell.set(self.0));
        }
    }
    let previous = PAGE_BUDGET_OVERRIDE.with(|cell| cell.replace(Some(budget)));
    let _restore = Restore(previous);
    f()
}

/// Run `f` with one script's budget set to `budget` instead of [`SCRIPT_BUDGET`]. The script budget
/// charges the wall time a single call into JS takes, and a hostile-page test whose page builds
/// thousands of elements in a loop spends it on a loaded laptop: the interrupt then cuts the script
/// before it can assert anything. This is a test seam, not a setting; every other caller keeps
/// [`SCRIPT_BUDGET`].
#[doc(hidden)]
pub fn with_script_budget<T>(budget: Duration, f: impl FnOnce() -> T) -> T {
    /// Puts the previous ceiling back even when `f` panics.
    struct Restore(Option<Duration>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCRIPT_BUDGET_OVERRIDE.with(|cell| cell.set(self.0));
        }
    }
    let previous = SCRIPT_BUDGET_OVERRIDE.with(|cell| cell.replace(Some(budget)));
    let _restore = Restore(previous);
    f()
}

/// Run `f` with the `data:` module body cap set to `bytes` instead of [`meow_net::MAX_BODY_BYTES`].
/// A test proving an over-cap `data:` module is refused cannot write 32 MiB of module into a page.
/// This is a test seam, not a setting; every other caller keeps the cap.
#[doc(hidden)]
pub fn with_data_module_cap<T>(bytes: usize, f: impl FnOnce() -> T) -> T {
    /// Puts the previous cap back even when `f` panics.
    struct Restore(Option<usize>);
    impl Drop for Restore {
        fn drop(&mut self) {
            modules::BODY_CAP.with(|cell| cell.set(self.0));
        }
    }
    let previous = modules::BODY_CAP.with(|cell| cell.replace(Some(bytes)));
    let _restore = Restore(previous);
    f()
}

/// Run `f` with the refill crediting `scale` idle seconds per real second. The page budget gives a
/// quarter of a second of JS back per idle second, so a test that watches a spent page come back has
/// to sit out seconds it cannot pay for in a gate; a faster clock buys the same credit for less wall
/// time. The rate itself is unchanged. This is a test seam, not a setting; every other caller keeps a
/// real clock.
#[doc(hidden)]
pub fn with_idle_scale<T>(scale: f64, f: impl FnOnce() -> T) -> T {
    // A NaN, infinite, negative or absurdly large scale would travel into `Duration::mul_f64` inside
    // `refill` and panic on the first call into JS; fail here, where the typo is. A test wants a
    // faster clock, not a billionfold one.
    assert!(
        scale.is_finite() && (0.0..=1e6).contains(&scale),
        "with_idle_scale: {scale} is not a rate between 0 and 1e6"
    );
    /// Puts the real clock back even when `f` panics.
    struct Restore(f64);
    impl Drop for Restore {
        fn drop(&mut self) {
            IDLE_SCALE.with(|cell| cell.set(self.0));
        }
    }
    let previous = IDLE_SCALE.with(|cell| cell.replace(scale));
    let _restore = Restore(previous);
    f()
}

/// Run `f` with the external-script batch deadline set to `deadline` instead of
/// [`SCRIPT_BATCH_TIMEOUT`]. The deadline bounds a stalled batch, so the test that proves it has to
/// hold every fetch past it; a shorter deadline makes that wait short too, while the workers still
/// take no script once it has passed. This is a test seam, not a setting; every other caller keeps
/// [`SCRIPT_BATCH_TIMEOUT`].
#[doc(hidden)]
pub fn with_batch_deadline<T>(deadline: Duration, f: impl FnOnce() -> T) -> T {
    /// Puts the previous deadline back even when `f` panics.
    struct Restore(Option<Duration>);
    impl Drop for Restore {
        fn drop(&mut self) {
            BATCH_DEADLINE.with(|cell| cell.set(self.0));
        }
    }
    let previous = BATCH_DEADLINE.with(|cell| cell.replace(Some(deadline)));
    let _restore = Restore(previous);
    f()
}

/// Run `f` with the external-script body budget set to `bytes` instead of [`MAX_EXTERNAL_BYTES`].
/// A test proving a page cannot spend the budget twice cannot fetch 32 MiB of scripts; the budget
/// counts the same way, only smaller. This is a test seam, not a setting; every other caller keeps
/// [`MAX_EXTERNAL_BYTES`].
#[doc(hidden)]
pub fn with_external_bytes<T>(bytes: usize, f: impl FnOnce() -> T) -> T {
    /// Puts the previous budget back even when `f` panics.
    struct Restore(Option<usize>);
    impl Drop for Restore {
        fn drop(&mut self) {
            EXTERNAL_BYTES_OVERRIDE.with(|cell| cell.set(self.0));
        }
    }
    let previous = EXTERNAL_BYTES_OVERRIDE.with(|cell| cell.replace(Some(bytes)));
    let _restore = Restore(previous);
    f()
}

/// One document's handles: raw id by handle, handle by raw id.
type Handles = Rc<RefCell<(Vec<u64>, std::collections::HashMap<u64, u32>)>>;

thread_local! {
    /// The handle table the natives use right now (P2-11). A `NodeId` is 32 bits of version over 32 bits of
    /// slot, and an `f64` is exact only below 2^53, so once a slot's version passed 2^21 the raw id
    /// rounded and could name another node. The page gets a small sequential number instead, and this
    /// table turns it back. Each engine owns its table and makes it the active one around every call into
    /// JS ([`Active`]), so it is freed with the page and one page's handles say nothing about another's.
    /// Outside any engine (a bare `fid` in a test) this thread's own table is used.
    static ACTIVE: RefCell<Handles> = RefCell::new(Handles::default());
}

/// Makes an engine's table the active one until dropped, then puts the previous one back.
struct Active(Handles);

impl Active {
    fn set(table: &Handles) -> Active {
        Active(ACTIVE.with(|a| std::mem::replace(&mut *a.borrow_mut(), table.clone())))
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        ACTIVE.with(|a| *a.borrow_mut() = self.0.clone());
    }
}

/// Clears [`Js::in_load_slice`] however the slice's call into JS ends. A panic unwinds past any
/// trailing `set(false)`, and the page would then charge every later call to an exhausted load
/// allowance that nothing refills: after its first slice the page would be dead.
struct LoadSlice(Rc<Cell<bool>>);

impl Drop for LoadSlice {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// The number JS holds for `i`: the same for the same node, exact, and never 2^53 or more.
pub fn fid(i: NodeId) -> f64 {
    let table: Handles = ACTIVE.with(|a| a.borrow().clone());
    let (raw, index) = &mut *table.borrow_mut();
    let handle = *index.entry(i.as_u64()).or_insert_with(|| {
        raw.push(i.as_u64());
        (raw.len() - 1) as u32
    });
    f64::from(handle)
}

/// The node a handle from [`fid`] stands for. A number that is not one (negative, fractional, past the
/// table) is the null id, which never resolves to a node.
pub fn unfid(handle: f64) -> NodeId {
    let table: Handles = ACTIVE.with(|a| a.borrow().clone());
    let raw = table.borrow().0.get(handle as usize).copied();
    // `as usize` saturates NaN and negatives to 0 and the rest to a table index, so check it was whole.
    NodeId::from_u64(match raw {
        Some(raw) if handle.fract() == 0.0 && handle >= 0.0 => raw,
        _ => 0,
    })
}

/// A pattern style's bitmap ([3, source kind, source, repetition, ...]): another canvas's (kind 0) or a
/// loaded `<img>`'s (kind 1), padded for `no-repeat`; `None` for any other style or a source with no
/// pixels yet.
fn pattern_source(
    canvases: &canvas::Canvases,
    d: &BaseDocument,
    style: &[f64],
) -> Option<tiny_skia::Pixmap> {
    if style.first().copied() != Some(3.0) {
        return None;
    }
    let source = unfid(*style.get(2)?);
    let pixmap = if style.get(1).copied() == Some(0.0) {
        canvases.snapshot(source.as_u64() as usize)?
    } else {
        let img = d.get_node(source)?.element_data()?.raster_image_data()?;
        canvas::pixmap_from_rgba(img.width, img.height, img.data.as_ref())?
    };
    canvas::pattern_bitmap(pixmap, style.get(3).copied().unwrap_or(0.0) as u32)
}

/// A canvas `font` as the prelude parsed it: families, then [size px, weight, italic].
fn text_font<'a>(families: &'a str, font: &[f64]) -> canvas_text::TextFont<'a> {
    let at = |i: usize, v: f64| font.get(i).copied().filter(|x| x.is_finite()).unwrap_or(v) as f32;
    canvas_text::TextFont {
        families,
        px: at(0, 10.0),
        weight: at(1, 400.0),
        italic: at(2, 0.0) != 0.0,
    }
}

/// What [`install`] hands back to [`Js::new`]: the counter that moves when a native changed the
/// document (P2-8), the queue of scripts the page added (M6), and this engine's inline-handler gate.
type Installed = (Rc<Cell<u64>>, Rc<RefCell<Added>>, Rc<Cell<bool>>);

// The natives are installed once per engine and need every piece of that engine's state; a struct for
// them would be ceremony around one call.
#[allow(clippy::too_many_arguments)]
fn install<'js>(
    ctx: &Ctx<'js>,
    doc: Doc,
    deadline: Rc<Cell<Instant>>,
    errors: Rc<RefCell<Vec<String>>>,
    fetches: Rc<RefCell<Vec<InFlight>>>,
    sockets: Sockets,
    workers: Workers,
    canvases: Rc<RefCell<canvas::Canvases>>,
    idb: Rc<RefCell<idb_disk::IdbDisk>>,
    t0: Instant,
    page_deadline: Rc<Cell<Instant>>,
    persistent: bool,
    storage: Rc<RefCell<Storage>>,
    clicks: Rc<RefCell<Vec<NodeId>>>,
    click_flag: Rc<Cell<Option<NodeId>>>,
    forms: PendingForms,
    scrolls: PendingScroll,
    window_name: Rc<WindowName>,
    referrer: Rc<String>,
    charset: Rc<String>,
    content_type: Rc<String>,
    last_modified: Rc<String>,
    scroll_y: Rc<Cell<f64>>,
    loaded: Option<url::Url>,
    policy: Rc<RefCell<meow_net::ScriptPolicy>>,
    ready: Rc<Cell<ReadyState>>,
    eval_refused: bool,
) -> rquickjs::Result<Installed> {
    let n = Object::new(ctx.clone())?;
    let budget: Rc<RefCell<DomBudget>> = Rc::default();
    let tree_changes: Rc<Cell<u64>> = Rc::default();
    let added: Rc<RefCell<Added>> = Rc::default();
    // A native call runs outside the JS interrupt (QuickJS's handler only fires between JS
    // instructions), so a single call could outrun the whole budget (J2). Every native checks the
    // per-document deadline first and throws once it has passed.
    macro_rules! native {
        ($name:literal, |$c:ident, $d:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let doc = doc.clone();
            let deadline = deadline.clone();
            n.set(
                $name,
                Function::new(ctx.clone(), move |$c: Ctx<'js> $(, $a: $t)*| {
                    if Instant::now() > deadline.get() {
                        return throw(&$c, "script budget exceeded");
                    }
                    let $d = &mut *doc.borrow_mut();
                    // The closure types the body as an rquickjs Result so bodies can use `?` and `return`.
                    #[allow(clippy::redundant_closure_call)]
                    let r: rquickjs::Result<_> = (|| $body)();
                    r
                })?,
            )?;
        }};
    }
    // A native that reads or writes the page's storage map. The map (`$s`) is bound at the call site
    // because a macro-local binding would not be visible to the body's tokens; every call has its own
    // block, so the same name can be reused.
    macro_rules! storage_native {
        ($name:literal, $s:ident, |$c:ident, $d:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let doc = doc.clone();
            let deadline = deadline.clone();
            let $s = storage.clone();
            n.set(
                $name,
                Function::new(ctx.clone(), move |$c: Ctx<'js> $(, $a: $t)*| {
                    if Instant::now() > deadline.get() {
                        return throw(&$c, "script budget exceeded");
                    }
                    let $d = &mut *doc.borrow_mut();
                    #[allow(clippy::redundant_closure_call)]
                    let r: rquickjs::Result<_> = (|| $body)();
                    r
                })?,
            )?;
        }};
    }
    // [`native!`] plus the document's DOM budget, for every binding that changes the document (each call
    // moves `tree_changes`, P2-8: a binding that mutates through `native!` would skip the shell's depth
    // backstop). The body charges the budget through `$b` (J2's size caps, J3's totals).
    macro_rules! native_write {
        ($name:literal, |$c:ident, $d:ident, $b:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let doc = doc.clone();
            let deadline = deadline.clone();
            let budget = budget.clone();
            let changes = tree_changes.clone();
            n.set(
                $name,
                Function::new(ctx.clone(), move |$c: Ctx<'js> $(, $a: $t)*| {
                    if Instant::now() > deadline.get() {
                        return throw(&$c, "script budget exceeded");
                    }
                    // Counted before the body: one that throws halfway may already have changed the tree.
                    changes.set(changes.get().wrapping_add(1));
                    let $d = &mut *doc.borrow_mut();
                    let $b = &mut *budget.borrow_mut();
                    #[allow(clippy::redundant_closure_call)]
                    let r: rquickjs::Result<_> = (|| $body)();
                    r
                })?,
            )?;
        }};
    }
    // A native that charges the document's text budget without touching the tree: a Blob's bytes are
    // not nodes and are not held by Blitz, so the depth guard has nothing to re-measure for them.
    macro_rules! budget_native {
        ($name:literal, |$c:ident, $d:ident, $b:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let doc = doc.clone();
            let deadline = deadline.clone();
            let budget = budget.clone();
            n.set(
                $name,
                Function::new(ctx.clone(), move |$c: Ctx<'js> $(, $a: $t)*| {
                    if Instant::now() > deadline.get() {
                        return throw(&$c, "script budget exceeded");
                    }
                    let $d = &mut *doc.borrow_mut();
                    let $b = &mut *budget.borrow_mut();
                    #[allow(clippy::redundant_closure_call)]
                    let r: rquickjs::Result<_> = (|| $body)();
                    r
                })?,
            )?;
        }};
    }
    native!("byId", |_c, d, id: String| Ok::<_, Error>(
        d.get_element_by_id(&id).map(fid)
    ));
    native!("query", |c, d, s: String| {
        capped_selector(&c, &s)?;
        match d.query_selector(&s) {
            Ok(r) => Ok(r.map(fid)),
            Err(_) => throw(&c, "invalid selector"),
        }
    });
    native!("queryAll", |c, d, s: String| {
        capped_selector(&c, &s)?;
        match d.query_selector_all(&s) {
            Ok(r) => Ok(r.iter().map(|&i| fid(i)).collect::<Vec<_>>()),
            Err(_) => throw(&c, "invalid selector"),
        }
    });
    let made = added.clone();
    native_write!("create", |c, d, b, tag: String, track: bool| {
        // J3: a tag name is an atom in Blitz, outside the JS heap, so charge it and refuse an absurd one.
        capped_name(&c, &tag)?;
        // D90: the name rule is the DOM's (the XML `Name` production), not "letters and a dash".
        // Modernizr feature-tests with `document.createElement("_")`, and every browser builds that
        // element; rejecting it aborted mozilla.org's lib.js before it defined `Mozilla.Utils`.
        if !valid_tag_name(&tag) {
            return throw(&c, "invalid tag name");
        }
        let tag = tag.to_ascii_lowercase();
        b.text(&c, tag.len())?;
        b.nodes(&c, 1)?;
        let name = QualName::new(None, ns!(html), LocalName::from(tag.as_str()));
        let id = d.mutate().create_element(name, vec![]);
        // M6: a script the page makes runs once it is in the document (`Js::run_added`). F4: one that can
        // never run under the cap is not tracked at all — tracking it would make every later scan, and the
        // insert that scanned it, cost more for nothing. The count is what is waiting *plus* what it has
        // already started, so a page that has spent the cap cannot park entries and buy more passes with
        // them; the one entry over the cap is kept, so its refusal with an error stays observable.
        if track && tag == "script" {
            let mut added = made.borrow_mut();
            if added.waiting.len() + added.started <= MAX_ADDED_SCRIPTS {
                added.waiting.push(Waiting {
                    id,
                    order: None,
                    written: false,
                });
            }
        }
        Ok(fid(id))
    });
    // `document.createElementNS`: libraries build SVG icons, charts and ads through it, and every one
    // that does throws without it. The name is charged and validated exactly as `create`'s, and only
    // the two namespaces this engine builds are made — HTML (with `create`'s lowercased name) and SVG —
    // so an empty name or any other namespace is the same TypeError a bad tag name raises. A `<script>`
    // is tracked only in the HTML namespace, as `create` tracks it.
    let made_ns = added.clone();
    native_write!("createNS", |c,
                               d,
                               b,
                               ns: String,
                               tag: String,
                               track: bool| {
        capped_name(&c, &tag)?;
        if !valid_tag_name(&tag) {
            return throw(&c, "invalid tag name");
        }
        let namespace = match ns.as_str() {
            "http://www.w3.org/1999/xhtml" => ns!(html),
            "http://www.w3.org/2000/svg" => ns!(svg),
            _ => return throw(&c, "invalid tag name"),
        };
        let html = namespace == ns!(html);
        // HTML element names are lowercased (`create`'s rule); an SVG name is kept as it was written.
        let local = if html {
            tag.to_ascii_lowercase()
        } else {
            tag.clone()
        };
        b.text(&c, local.len())?;
        b.nodes(&c, 1)?;
        let name = QualName::new(None, namespace, LocalName::from(local.as_str()));
        let id = d.mutate().create_element(name, vec![]);
        if html && track && local == "script" {
            let mut added = made_ns.borrow_mut();
            if added.waiting.len() + added.started <= MAX_ADDED_SCRIPTS {
                added.waiting.push(Waiting {
                    id,
                    order: None,
                    written: false,
                });
            }
        }
        Ok(fid(id))
    });
    // A `<script>` the engine rebuilds for `document.write` is parser-inserted, and CSP3's
    // `'strict-dynamic'` does not trust parser-inserted scripts without a nonce. The prelude marks
    // what it wrote so the CSP check can tell it from one the page appended itself.
    let wrote = added.clone();
    native!("writtenScript", |_c, _d, id: f64| {
        if let Some(w) = wrote
            .borrow_mut()
            .waiting
            .iter_mut()
            .find(|w| fid(w.id) == id)
        {
            w.written = true;
        }
        Ok::<_, Error>(())
    });
    native!("tag", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        Ok(d.get_node(id)
            .and_then(|n| n.element_data())
            .map(|e| e.name.local.to_string())
            .unwrap_or_default())
    });
    native!("getText", |c, d, id: f64| {
        let id = node(&c, d, id)?;
        Ok(d.get_node(id)
            .map(|n| match &n.data {
                // A comment's text is its data: `text_content` walks children, and a comment has none.
                NodeData::Comment { contents } => contents.clone(),
                _ => n.text_content(),
            })
            .unwrap_or_default())
    });
    // A Blob's bytes, held under the text natives' 1 MiB per-blob cap but not charged to the
    // document's text budget: the bytes are JS heap, already capped by MEMORY_LIMIT, and the budget
    // only counts up — a page making a 100 KB Blob a frame used the whole 64 MiB up after ~640 of
    // them and every later text write threw, with every blob long since freed.
    budget_native!("blobBytes", |c, _d, _b, bytes: f64| {
        if bytes.max(0.0) as usize > MAX_STRING_BYTES {
            return throw_range(&c, "string is larger than 1 MiB");
        }
        Ok::<_, Error>(())
    });
    // A Blob's bytes as standard base64 (`readAsDataURL`), handed over packed one byte to a
    // character (`packedBytes`, a few native `fromCharCode` calls): the encoding is one pass here
    // instead of a JS loop of `btoa` chunks. The bytes are the Blob's own, at most 1 MiB, so the
    // answer is at most about 1.4 MB; the script budget is checked on entry.
    native!("bytesBase64", |c, _d, packed: String| {
        let Some(bytes) = packed
            .chars()
            .map(|ch| u8::try_from(u32::from(ch)).ok())
            .collect::<Option<Vec<u8>>>()
        else {
            return throw(&c, "bytesBase64: the bytes are not byte-packed");
        };
        Ok::<_, Error>(base64_encode(&bytes))
    });
    native_write!("setText", |c, d, b, id: f64, s: String| {
        b.capped_text(&c, s.len())?;
        let id = node(&c, d, id)?;
        // A comment's text is its data too: it takes the write in place, with no child to make.
        if let Some(NodeData::Comment { contents }) = d.get_node_mut(id).map(|n| &mut n.data) {
            *contents = s;
            return Ok(());
        }
        if d.get_node(id).is_some_and(|n| n.is_text_node()) {
            d.mutate().set_node_text(id, &s);
            return Ok(());
        }
        if !s.is_empty() {
            b.nodes(&c, 1)?;
        }
        let mut m = d.mutate();
        m.remove_and_drop_all_children(id);
        if !s.is_empty() {
            let t = m.create_text_node(&s);
            m.append_children(id, &[t]);
        }
        Ok(())
    });
    let html_style_policy = policy.clone();
    let html_deadline = deadline.clone();
    native_write!("setHtml", |c, d, b, id: f64, s: String| {
        b.html_text(&c, s.len())?;
        let id = element(&c, d, id)?;
        // A budget already spent refuses the call before the parse: the charge for the call that went
        // over is kept (S8), so every later `innerHTML` would otherwise rebuild the whole
        // reconstruction — 900 formatting elements reopened per `<div>` — before failing.
        b.spent(&c)?;
        // J2 residue: the post-parse charge is too late for one native call the script budget cannot
        // interrupt. Refuse before the parse when the start tags plus the formatting reconstruction
        // they ask for would pass the node budget; the estimate is conservative (see
        // `estimated_nodes`), and the post-parse charge still checks what the parse really built.
        if b.nodes.saturating_add(estimated_nodes(&s)) > DOM_NODES {
            return throw(&c, "DOM budget exceeded");
        }
        let before = d.tree().len();
        // P2-1: refuse before the parse. A tree too deep must never exist, not even briefly: dropping one
        // recurses per level and overflows the stack (found in tree_depth). Blitz parses straight into the
        // tree, so the bound comes from the markup: each start tag puts at most one element on the parser's
        // stack, and a `<td>` also its implied tbody and tr, but only under a `<table>` tag of its own, so
        // `<table><td>` (2 tags, 4 levels) is the worst and 2 levels a tag bounds it (1.5 did not,
        // sethtml_depth; 1.5 let a parent thousands deep plus a full 16 KiB string overshoot MAX_TREE_DEPTH).
        // +2: a table context's first cell, and the leaf (text, a void tag) at the bottom.
        // A string of over ~4.1k tags is refused at any depth; real markup with end tags is under half that.
        let opens = s
            .as_bytes()
            .windows(2)
            .filter(|w| w[0] == b'<' && w[1].is_ascii_alphabetic())
            .count();
        // saturating arithmetic keeps a parent thousands deep from overflowing the count, and the +2 covers
        // a table context's first cell and the leaf (text, a void tag) at the bottom.
        if depth_of(d, id)
            .saturating_add(opens.saturating_mul(2))
            .saturating_add(2)
            > MAX_TREE_DEPTH
        {
            return throw_range(&c, "the tree would nest too deeply");
        }
        SET_INNER_HTML_CALLS.with(|calls| calls.set(calls.get() + 1));
        // An innerHTML call stops at the budget: a parse still running at the script deadline is cut,
        // and the element keeps the children it had.
        if !set_inner_html_until(d, id, &s, html_deadline.get()) {
            return throw(&c, "script budget exceeded");
        }
        // P2-1: the precheck above counts opening tags, but html5ever can add elements no tag wrote
        // (implied tbody/tr, reconstructed active formatting elements), so the estimate is not a proof.
        // Measure what was built and refuse that too, before anything can recurse on it: the walk is
        // iterative and stops at the ceiling, so it cannot overflow, and a tree that does go too deep is
        // removed here rather than found after the script returns.
        let limit = MEASURED_DEPTH.with(Cell::get);
        if depth_of(d, id)
            .saturating_add(subtree_height(d, id, limit))
            .saturating_sub(1)
            > limit
        {
            d.mutate().remove_and_drop_all_children(id);
            return throw_range(&c, "the tree would nest too deeply");
        }
        let added = d.tree().len().saturating_sub(before);
        if let Err(err) = b.nodes(&c, added) {
            // The charge is kept when it goes over (S8), so this call's nodes must not stay in the
            // tree: a later call would build on top of them, and the page would never shrink.
            d.mutate().remove_and_drop_all_children(id);
            return Err(err);
        }
        // The fragment is inline CSS like the markup the parser read at load, so `style-src-attr`
        // judges a `style=` attribute in it at the write, not at the next style pass: the attribute is
        // dropped (the load path's own rule) and the rest of the markup stands. The subtree was just
        // held to the node and depth caps above, so the walk is bounded by a tree that already exists.
        if !html_style_policy.borrow().allows_style_attribute() {
            drop_style_attributes(d, id);
        }
        Ok(())
    });
    native!("getAttr", |c, d, id: f64, name: String| {
        let id = element(&c, d, id)?;
        Ok(d.get_node(id)
            .and_then(|n| n.attr(LocalName::from(name.to_ascii_lowercase().as_str())))
            .map(str::to_owned))
    });
    // `getComputedStyle` for a property the inline `style` attribute does not name: blitz-dom's
    // resolved value from the style pass (a `display: none` subtree is resolved on demand), and "" for
    // an unknown property, a node outside the document, or before the first frame, where the prelude's
    // initial display/visibility fallback applies.
    native!("computedStyle", |c, d, id: f64, prop: String| {
        let id = element(&c, d, id)?;
        // No style pass has run yet (the shell starts the page's scripts in `build_page` without one),
        // so the stylist is unflushed and every node would resolve to CSS initial values
        // (`display: inline` for a div). Answer "" and let the prelude apply the initial value.
        if !styled(d) {
            return Ok::<_, Error>(String::new());
        }
        Ok::<_, Error>(d.resolved_style_value(id, &prop))
    });
    // Element geometry from the last layout: `[left, top, width, height]` of the border box in the
    // viewport, then `offsetLeft`, `offsetTop`, `offsetWidth`, `offsetHeight`, `clientWidth`,
    // `clientHeight`, `scrollWidth`, `scrollHeight` and the offset parent's handle (-1 for none).
    // Empty for an element with no box: before the first frame, outside the document, or inside a
    // `display: none` subtree. A script that changes the tree reads the box of the last frame, as
    // `computedStyle` reads the last style pass.
    native!("geometry", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        Ok::<_, Error>(geometry(d, id).unwrap_or_default())
    });
    // `document.elementFromPoint` (`all` false) and `elementsFromPoint` (`all` true): blitz-dom's
    // hit test of the last layout at viewport coordinates, topmost first. Nothing before the first
    // style pass, when there is no layout to hit, and nothing for a point outside the viewport.
    native!("pointHit", |_c, d, x: f64, y: f64, all: bool| {
        if !styled(d) || !x.is_finite() || !y.is_finite() {
            return Ok::<_, Error>(Vec::new());
        }
        let (x, y) = (x as f32, y as f32);
        let ids = if all {
            d.elements_from_point(x, y)
        } else {
            d.element_from_point(x, y).into_iter().collect()
        };
        Ok::<_, Error>(ids.into_iter().map(fid).collect::<Vec<_>>())
    });
    // An element's own scroll offset as `[left, top]`, from the last layout: zero before the first
    // style pass and for an element outside the document.
    native!("scrollPos", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        let node = d.get_node(id).filter(|n| n.flags.is_in_document());
        Ok::<_, Error>(match node {
            Some(n) if styled(d) => {
                let o = *n.scroll_offset();
                vec![o.x, o.y]
            }
            _ => vec![0.0, 0.0],
        })
    });
    // Scroll an element's own box to `(x, y)`, clamped by blitz-dom to what it can scroll; a box with
    // nothing to scroll stays at zero. At once, or, for `behavior: 'smooth'`, queued for the shell to
    // glide (Box scrolls glide); an instant one is queued too, so it ends a glide the box has running.
    // Nothing happens before the first style pass, for a non-finite coordinate, or for an element
    // outside the document.
    let box_scrolls = scrolls.clone();
    native!(
        "scrollElement",
        |c, d, id: f64, x: f64, y: f64, smooth: bool| {
            let id = element(&c, d, id)?;
            let live = d.get_node(id).is_some_and(|n| n.flags.is_in_document());
            if live && styled(d) && x.is_finite() && y.is_finite() {
                let x = x.clamp(0.0, MAX_SCROLL_OFFSET);
                let y = y.clamp(0.0, MAX_SCROLL_OFFSET);
                let before = d.get_node(id).map(|n| *n.scroll_offset());
                if !smooth {
                    d.scroll_to(id, x, y, blitz_dom::ScrollBehavior::Instant);
                }
                let moved = !smooth && d.get_node(id).map(|n| *n.scroll_offset()) != before;
                let scroll = BoxScroll {
                    node: id,
                    x,
                    y,
                    smooth,
                    by: false,
                    moved,
                };
                queue_box_scroll(d, &mut box_scrolls.borrow_mut().2, scroll);
                d.shell_provider.request_redraw();
            }
            Ok::<_, Error>(())
        }
    );
    // An element's `scrollBy({ behavior: 'smooth' })`: the distance is queued for the shell, which
    // counts it from where the box's running glide is going, so two in a row add up (Scroll events
    // reach the page). Nothing happens for a non-finite distance or an element outside the document.
    let box_scrolls_by = scrolls.clone();
    native!("scrollElementBy", |c, d, id: f64, dx: f64, dy: f64| {
        let id = element(&c, d, id)?;
        let live = d.get_node(id).is_some_and(|n| n.flags.is_in_document());
        if live && styled(d) && dx.is_finite() && dy.is_finite() {
            let scroll = BoxScroll {
                node: id,
                x: dx.clamp(-MAX_SCROLL_OFFSET, MAX_SCROLL_OFFSET),
                y: dy.clamp(-MAX_SCROLL_OFFSET, MAX_SCROLL_OFFSET),
                smooth: true,
                by: true,
                moved: false,
            };
            queue_box_scroll(d, &mut box_scrolls_by.borrow_mut().2, scroll);
            d.shell_provider.request_redraw();
        }
        Ok::<_, Error>(())
    });
    native!("attrNames", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        Ok::<_, Error>(
            d.get_node(id)
                .and_then(|n| n.attrs())
                .map(|a| {
                    a.iter()
                        .map(|x| x.name.local.to_string())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
        )
    });
    // Every attribute as a flat `[name, value, name, value, …]` list, in document order and with the
    // name's stored case (an SVG `viewBox` is not lowercased like `getAttr` does). One native call
    // serves the whole `el.attributes` map, so reading it is one walk, not one lookup per attribute.
    native!("attrPairs", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        Ok::<_, Error>(
            d.get_node(id)
                .and_then(|n| n.attrs())
                .map(|a| {
                    let mut out = Vec::with_capacity(a.len() * 2);
                    for x in a.iter() {
                        out.push(x.name.local.to_string());
                        out.push(x.value.clone());
                    }
                    out
                })
                .unwrap_or_default(),
        )
    });
    let style_policy = policy.clone();
    native_write!("setAttr", |c, d, b, id: f64, name: String, v: String| {
        capped_name(&c, &name)?;
        b.capped_text(&c, v.len())?;
        b.text(&c, name.len())?;
        let id = element(&c, d, id)?;
        // S13: a `style` attribute is inline CSS, held to the page's `style-src-attr` however it
        // arrives — the parser drops the authored ones at load, and a whole-block write after load
        // is dropped here. A single-property CSSOM write is not the block and is not judged.
        if name.eq_ignore_ascii_case("style") && !style_policy.borrow().allows_style_attribute() {
            return Ok(());
        }
        d.mutate()
            .set_attribute(id, qn(&name.to_ascii_lowercase()), &v);
        Ok(())
    });
    native_write!("setStyle", |c, d, b, id: f64, prop: String, v: String| {
        capped_name(&c, &prop)?;
        b.capped_text(&c, v.len())?;
        b.text(&c, prop.len())?;
        let id = element(&c, d, id)?;
        // An empty value is a removal: `parse_into` rejects "" so `set_style_property` would leave the
        // old declaration in the block, and a `cssText = ''` or `removeProperty` clear would never
        // show the element again.
        if v.trim().is_empty() {
            d.mutate().remove_style_property(id, &prop);
        } else {
            d.mutate().set_style_property(id, &prop, &v);
        }
        Ok(())
    });
    let appended = added.clone();
    native_write!("append", |c, d, _b, parent: f64, child: f64| {
        let (p, ch) = (element(&c, d, parent)?, node(&c, d, child)?);
        // A node cannot go inside itself or its own descendants.
        let mut up = Some(p);
        let mut parent_depth = 0;
        while let Some(a) = up {
            if a == ch {
                return throw(&c, "cannot append a node into itself");
            }
            parent_depth += 1;
            up = d.get_node(a).and_then(|n| n.parent);
        }
        check_depth(&c, d, parent_depth, ch)?;
        let mut m = d.mutate();
        m.remove_node(ch);
        m.append_children(p, &[ch]);
        drop(m);
        note_inserted(d, &appended, ch);
        Ok(())
    });
    native_write!("remove", |c, d, _b, parent: f64, child: f64| {
        let (p, ch) = (element(&c, d, parent)?, node(&c, d, child)?);
        if d.get_node(ch).and_then(|n| n.parent) != Some(p) {
            return throw(&c, "node is not a child of this element");
        }
        d.mutate().remove_node(ch);
        Ok(())
    });
    let inserted = added.clone();
    native_write!(
        "insertBefore",
        |c, d, _b, parent: f64, child: f64, before: f64| {
            let (p, ch, b) = (
                node(&c, d, parent)?,
                node(&c, d, child)?,
                node(&c, d, before)?,
            );
            if ch == b {
                return Ok(());
            }
            // A node cannot go inside itself or its own descendants.
            let mut up = Some(p);
            let mut parent_depth = 0;
            while let Some(a) = up {
                if a == ch {
                    return throw(&c, "cannot insert a node into itself");
                }
                parent_depth += 1;
                up = d.get_node(a).and_then(|n| n.parent);
            }
            if d.get_node(b).and_then(|n| n.parent) != Some(p) {
                return throw(&c, "the reference node is not a child of this element");
            }
            check_depth(&c, d, parent_depth, ch)?;
            let mut m = d.mutate();
            m.remove_node(ch);
            m.insert_nodes_before(b, &[ch]);
            drop(m);
            note_inserted(d, &inserted, ch);
            Ok(())
        }
    );
    native!("getTitle", |_c, d| Ok::<_, Error>(
        d.find_title_node()
            .map(|n| n.text_content().trim().to_owned())
            .unwrap_or_default()
    ));
    // `window.getSelection()`: the selection blitz-dom keeps for the shell (D49) — the text Ctrl+C
    // copies. A read is a field read, so no style or layout pass runs; clearing it repaints.
    native!("selectedText", |_c, d| Ok::<_, Error>(
        d.get_selected_text()
    ));
    // `window.getSelection()`'s `rangeCount`/`isCollapsed`: whether the document holds a text selection
    // at all. The ranges are a field read; `selectedText` above builds the whole selected string, so a
    // page reading these two in a timer must not be made to pay O(page text) per read.
    native!("hasSelection", |_c, d| Ok::<_, Error>(
        !d.get_text_selection_ranges().is_empty()
    ));
    native!("clearSelection", |_c, d| {
        d.clear_text_selection();
        d.shell_provider.request_redraw();
        Ok::<_, Error>(())
    });
    // `Element.scrollIntoView`: the box the layout already has, then a viewport scroll, the same read
    // `find.rs::match_y` and the shell's scroll keys use. No style or layout pass runs.
    let into_view_scrolls = scrolls.clone();
    native!(
        "scrollIntoView",
        |c, d, id: f64, block: String, smooth: bool| {
            let id = node(&c, d, id)?;
            // The innermost scroll container around the element is scrolled first (Box scrolls
            // glide), and the viewport's move is reckoned from where the element will stand.
            let inner = box_into_view(d, id, &block);
            let shift = inner.map_or(0.0, |b| b.shift);
            if let Some(b) = inner {
                if !smooth {
                    d.scroll_to(b.node, b.x, b.y, blitz_dom::ScrollBehavior::Instant);
                }
                let scroll = BoxScroll {
                    node: b.node,
                    x: b.x,
                    y: b.y,
                    smooth,
                    by: false,
                    moved: !smooth,
                };
                queue_box_scroll(d, &mut into_view_scrolls.borrow_mut().2, scroll);
            }
            if !smooth {
                scroll_into_view(d, id, &block);
                return Ok::<_, Error>(());
            }
            // `behavior: 'smooth'`: the move is the shell's to glide, queued like a smooth `scrollBy`.
            // Both axes are aimed: the viewport's glide carries x as well as y.
            let dx = scroll_into_view_x_delta(d, id);
            let dy = scroll_into_view_delta_shifted(d, id, &block, shift);
            if dx.is_some() || dy.is_some() {
                let (dx, dy) = (dx.unwrap_or(0.0), dy.unwrap_or(0.0));
                let mut slot = into_view_scrolls.borrow_mut();
                slot.1 = true;
                let clamp = |v: f64| v.clamp(-MAX_SCROLL_OFFSET, MAX_SCROLL_OFFSET);
                slot.0 = Some(match slot.0 {
                    Some(ScrollRequest::To(x, y)) => {
                        ScrollRequest::To(clamp(x + dx), clamp(y + dy))
                    }
                    Some(ScrollRequest::By(mx, my)) => {
                        ScrollRequest::By(clamp(mx + dx), clamp(my + dy))
                    }
                    None => ScrollRequest::By(dx, dy),
                });
            }
            Ok::<_, Error>(())
        }
    );
    native_write!("setTitle", |c, d, b, s: String| {
        b.text(&c, s.len())?;
        // A page with no <title> gets one in <head>, so the assignment is not silently dropped.
        let existing = d.find_title_node().map(|n| n.id);
        let head = if existing.is_some() {
            None
        } else {
            d.query_selector("head").ok().flatten()
        };
        let mut m = d.mutate();
        let id = match existing {
            Some(id) => id,
            None => match head {
                Some(head) => {
                    let name = QualName::new(None, ns!(html), LocalName::from("title"));
                    let id = m.create_element(name, vec![]);
                    m.append_children(head, &[id]);
                    id
                }
                None => return Ok(()),
            },
        };
        b.nodes(&c, 1)?;
        m.remove_and_drop_all_children(id);
        let t = m.create_text_node(&s);
        m.append_children(id, &[t]);
        Ok(())
    });

    native!("kind", |_c, d, id: f64| Ok::<_, Error>(
        match d.get_node(unfid(id)) {
            Some(n) if n.is_element() => 1,
            Some(n) if n.is_text_node() => 3,
            Some(n) if is_comment(n) => 8,
            _ => 0,
        }
    ));
    native!("parent", |c, d, id: f64| {
        let id = node(&c, d, id)?;
        Ok(d.get_node(id)
            .and_then(|n| n.parent)
            .and_then(|p| d.get_node(p))
            .filter(|p| p.is_element())
            .map(|p| fid(p.id)))
    });
    native!("kids", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        Ok(d.get_node(id)
            .map(|n| {
                n.children
                    .iter()
                    .filter_map(|&k| d.get_node(k))
                    .filter(|k| k.is_element() || k.is_text_node() || is_comment(k))
                    .map(|k| fid(k.id))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default())
    });
    native_write!("createText", |c, d, b, s: String| {
        b.text(&c, s.len())?;
        b.nodes(&c, 1)?;
        Ok(fid(d.mutate().create_text_node(&s)))
    });
    // `document.createComment`: the same charged creation as `createTextNode`, so the node budget counts
    // it, and a comment the page makes walks the tree exactly like one the parser built.
    native_write!("createComment", |c, d, b, s: String| {
        b.text(&c, s.len())?;
        b.nodes(&c, 1)?;
        Ok(fid(d.mutate().create_comment_node(&s)))
    });
    native!("queryIn", |c, d, id: f64, s: String| {
        let id = element(&c, d, id)?;
        capped_selector(&c, &s)?;
        match d.query_selector_in(id, &s) {
            Ok(r) => Ok(r.map(fid)),
            Err(_) => throw(&c, "invalid selector"),
        }
    });
    native!("queryAllIn", |c, d, id: f64, s: String| {
        let id = element(&c, d, id)?;
        capped_selector(&c, &s)?;
        match d.query_selector_all_in(id, &s) {
            Ok(r) => Ok(r.iter().map(|&i| fid(i)).collect::<Vec<_>>()),
            Err(_) => throw(&c, "invalid selector"),
        }
    });
    // The element's descendants a collection read selects, in tree order and never the element
    // itself: one iterative walk behind both `getElementsByTagName` and `getElementsByClassName`.
    // `kind` is `"tag"` (`value` a name matched ASCII case-insensitively, `*` for every element, `""`
    // for none) or `"class"` (`value` split on whitespace, every token required in `class`). An
    // argument past `MAX_SELECTOR_BYTES` is refused before the walk, and a tag read parses no
    // selector. The walk visits nodes that already exist and builds none, so a page cannot grow the
    // tree by asking for a collection.
    native!("descendants", |c,
                            d,
                            id: f64,
                            kind: String,
                            value: String| {
        let id = element(&c, d, id)?;
        capped_selector(&c, &value)?;
        let class = LocalName::from("class");
        let by_class = kind == "class";
        let wanted: HashSet<&str> = value.split_whitespace().collect();
        let mut out = Vec::new();
        let mut stack: Vec<NodeId> = d
            .get_node(id)
            .map(|n| n.children.iter().rev().copied().collect())
            .unwrap_or_default();
        while let Some(k) = stack.pop() {
            let Some(n) = d.get_node(k) else { continue };
            let Some(e) = n.element_data() else { continue };
            let keep = if by_class {
                !wanted.is_empty()
                    && n.attr(class.clone()).is_some_and(|v| {
                        // One pass over the class attribute, not one scan per wanted token: the
                        // token is looked up in the set, so the read is linear in the class text.
                        let mut hit: HashSet<&str> = HashSet::new();
                        for t in v.split_whitespace() {
                            if hit.len() == wanted.len() {
                                break;
                            }
                            if wanted.contains(t) {
                                hit.insert(t);
                            }
                        }
                        hit.len() == wanted.len()
                    })
            } else {
                value == "*" || (*e.name.local).eq_ignore_ascii_case(value.as_str())
            };
            if keep {
                out.push(fid(k));
            }
            stack.extend(n.children.iter().rev().copied());
        }
        Ok(out)
    });
    native!("getHtml", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        let mut out = String::new();
        if let Some(n) = d.get_node(id) {
            for &child in &n.children {
                write_html(d, child, &mut out);
            }
        }
        Ok::<_, Error>(out)
    });
    // `outerHTML`: the node's own markup, from the same serializer `getHtml` runs per child: an
    // element, a text node's (escaped) text, a comment as `<!--data-->`, the document as nothing.
    native!("getOuterHtml", |c, d, id: f64| {
        let id = node(&c, d, id)?;
        let mut out = String::new();
        write_html(d, id, &mut out);
        Ok::<_, Error>(out)
    });
    // Text fields hold their text in the editor, not the attribute; everything else reads `value`.
    native!("getValue", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        let Some(e) = d.get_node(id).and_then(|n| n.element_data()) else {
            return Ok(None);
        };
        Ok(match e.text_input_data() {
            Some(t) => Some(t.editor.raw_text().to_string()),
            // Before the first layout there is no editor yet; Blitz then builds it from the child text
            // for a <textarea> (not from `value`), so that is what the field holds.
            None if &*e.name.local == "textarea" => d.get_node(id).map(|n| n.text_content()),
            None => e.attr(LocalName::from("value")).map(str::to_owned),
        })
    });
    native_write!("setValue", |c, d, b, id: f64, s: String| {
        b.text(&c, s.len())?;
        let id = element(&c, d, id)?;
        let textarea_without_editor = d
            .get_node(id)
            .and_then(|n| n.element_data())
            .is_some_and(|e| &*e.name.local == "textarea" && e.text_input_data().is_none());
        if textarea_without_editor && !s.is_empty() {
            b.nodes(&c, 1)?;
        }
        let mut m = d.mutate();
        if textarea_without_editor {
            // Layout will build the editor from the child text and ignore `value`, so set the text.
            m.remove_and_drop_all_children(id);
            if !s.is_empty() {
                let t = m.create_text_node(&s);
                m.append_children(id, &[t]);
            }
        } else {
            m.set_attribute(id, qn("value"), &s);
        }
        Ok(())
    });
    // A text field's own selection, what `setSelectionRange` and `select` ask for. Blitz keeps the
    // caret in parley's editor and `with_text_input` is the public way in: it hands the driver the
    // font and layout contexts, so this runs no style or layout pass. `start`/`end` are counted in
    // chars and clamped by `clamp_selection`; a control that is not a text field refuses quietly —
    // a browser throws only for the wrong control type, and there is nothing here to refuse.
    native!("selectRange", |c, d, id: f64, start: f64, end: f64| {
        let id = element(&c, d, id)?;
        let Some(text) = d
            .get_node(id)
            .and_then(|n| n.element_data())
            .and_then(|e| e.text_input_data())
            .map(|t| t.editor.raw_text().to_string())
        else {
            return Ok(());
        };
        let (start, end) = clamp_selection(&text, start, end);
        d.with_text_input(id, |mut driver| driver.select_byte_range(start, end));
        Ok(())
    });
    // A checkbox or radio's checked state: the state Blitz keeps once the box is built, which is what
    // the shell's form data reads; before the first layout there is none yet, so the `checked`
    // attribute stands in. `None` for any other element.
    native!("getChecked", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        let Some(e) = d.get_node(id).and_then(|n| n.element_data()) else {
            return Ok(None);
        };
        if let Some(on) = e.checkbox_input_checked() {
            return Ok(Some(on));
        }
        let kind = e.attr(LocalName::from("type")).unwrap_or_default();
        let boxed = &*e.name.local == "input"
            && (kind.eq_ignore_ascii_case("checkbox") || kind.eq_ignore_ascii_case("radio"));
        Ok(boxed.then(|| e.attr(LocalName::from("checked")).is_some()))
    });
    // shortcut: before the first layout the state is the `checked` attribute, so `defaultChecked`
    // follows a script's change until the box is built; nothing a page reads after load sees it.
    native_write!("setChecked", |c, d, _b, id: f64, on: bool| {
        let id = element(&c, d, id)?;
        let built = d
            .get_node(id)
            .and_then(|n| n.element_data())
            .is_some_and(|e| e.checkbox_input_checked().is_some());
        if built {
            if let Some(e) = d.get_node_mut(id).and_then(|n| n.element_data_mut()) {
                e.set_checkbox_input_checked(on);
            }
        } else if on {
            d.mutate().set_attribute(id, qn("checked"), "");
        } else {
            d.mutate().clear_attribute(id, qn("checked"));
        }
        Ok(())
    });
    native_write!("delAttr", |c, d, _b, id: f64, name: String| {
        capped_name(&c, &name)?;
        let id = element(&c, d, id)?;
        d.mutate()
            .clear_attribute(id, qn(&name.to_ascii_lowercase()));
        Ok(())
    });
    // The address the document was loaded from, which `getHref` reports and the origin checks use.
    // blitz keeps one document URL and a same-origin `<base href>` moves it, so that URL is
    // `getBaseHref`, not this; `document.URL` reads a same-document history entry when one moved it.
    let loaded = Rc::new(loaded);
    let cookie_get_url = loaded.clone();
    let cookie_set_url = loaded.clone();
    native!("getHref", |_c, d| {
        let href = match loaded.as_ref() {
            Some(url) => url.clone(),
            None => d.url().clone(),
        };
        Ok::<_, Error>(href.to_string())
    });
    native!("getBaseHref", |_c, d| Ok::<_, Error>(d.url().to_string()));
    // `document.cookie` (Script cookies use the real jar): the document's loaded address names the
    // cookies, as it names the requests that carry them; a `<base href>` moves neither.
    native!("cookieGet", |_c, d| {
        let url = cookie_get_url
            .as_ref()
            .clone()
            .unwrap_or_else(|| d.url().clone());
        Ok::<_, Error>(match cookie_provider_for(&url) {
            Some(provider) => (provider.read)(url.as_str()),
            None => String::new(),
        })
    });
    native!("cookieSet", |_c, d, value: String| {
        let url = cookie_set_url
            .as_ref()
            .clone()
            .unwrap_or_else(|| d.url().clone());
        if let Some(provider) = cookie_provider_for(&url) {
            (provider.write)(url.as_str(), &value);
        }
        Ok::<_, Error>(())
    });
    // `element.focus()` and `document.activeElement`: the focus state is blitz's. `set_focus_to`
    // queues the `focus`/`blur`/`focusin`/`focusout` events the Tab path fires and refuses a node that
    // is not in the document; it marks the two elements' state and asks for the redraw the `:focus`
    // rule needs, and runs no style or layout pass of its own. Only a focusable element takes the
    // focus: a Tab stop, or any element with a `tabindex` at all — `-1` included, which a browser
    // means as "focus by script, skipped by Tab" — while a `<div>` with no `tabindex` and the body do
    // not, so a page's stray `container.focus()` cannot move the caret out of the field the user is
    // typing in. The prelude refuses a `disabled` control, or one an ancestor `<fieldset disabled>`
    // disables, before this is reached.
    native!("focusElement", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        let focusable = d.get_node(id).is_some_and(|node| {
            node.is_focussable()
                || node
                    .element_data()
                    .is_some_and(|el| el.attr_parsed::<i32>(LocalName::from("tabindex")).is_some())
        });
        if focusable {
            d.set_focus_to(id);
        }
        Ok::<_, Error>(())
    });
    // `element.blur()`: clear the focus without focusing anything. Blitz's `clear_focus` marks the old
    // node blurred, drops `:focus-within` on its ancestors and queues the same `blur`/`focusout` events
    // `set_focus_to` would; focusing the body instead no longer moves, because the body takes no focus.
    native!("clearFocus", |_c, d| {
        d.clear_focus();
        Ok::<_, Error>(())
    });
    // `document.activeElement`: the focused node, if it is still in this document. Blitz clears the
    // focus when the focused subtree leaves the document, but the id it keeps must never be wrapped
    // as a live element: a page's focus trap or `activeElement === field` check would read a removed
    // field no keystroke can reach. One membership check on the node it names.
    native!("activeElement", |_c, d| Ok::<_, Error>(
        d.get_focussed_node_id()
            .filter(|&id| d
                .get_node(id)
                .is_some_and(|node| node.flags.is_in_document()))
            .map(fid)
    ));
    // `document.characterSet`/`document.contentType`: the encoding the response declared (uppercased,
    // UTF-8 when it named none) and the MIME type the shell decided. The shell hands both in when the
    // document is built; a script never chooses them.
    let doc_charset = charset.clone();
    native!("characterSet", |_c, _d| Ok::<_, Error>(
        (*doc_charset).clone()
    ));
    let doc_type = content_type.clone();
    native!("contentType", |_c, _d| Ok::<_, Error>((*doc_type).clone()));
    // `document.readyState`: the page lifecycle's stage. `prepare` starts the engine at `"loading"`,
    // `Js::run_scripts` keeps it there while the page's scripts run, and `Js::lifecycle` moves it to
    // `"interactive"` at `DOMContentLoaded` and `"complete"` at `load`, before the listeners run, so a
    // handler reads the stage its event marks. An engine never given that lifecycle stays `"complete"`.
    let doc_ready = ready.clone();
    native!("readyState", |_c, _d| Ok::<_, Error>(
        doc_ready.get().as_str()
    ));
    // `document.lastModified`: the response's `Last-Modified`, as sent, or "" when it carried none
    // (the prelude answers then with the time the document was made). One string read, nothing else.
    let doc_modified = last_modified;
    native!("lastModified", |_c, _d| Ok::<_, Error>(
        (*doc_modified).clone()
    ));
    // `window.name` is the tab's, not the document's: the prelude's accessor reads and writes this
    // cell, which the shell's tab shares with every document built in it. A plain native — writing
    // a name changes no document — so it charges no DOM budget; the cap is the whole cost, and a
    // value past it is truncated instead of refused. The site the name belongs to is recorded by
    // `prepare`, where the next document is born.
    let read_name = window_name.clone();
    native!("windowName", |_c, _d| Ok::<_, Error>(
        read_name.name.borrow().clone()
    ));
    native!("setWindowName", |_c, _d, value: String| {
        *window_name.name.borrow_mut() = truncate_window_name(&value).to_owned();
        Ok::<_, Error>(())
    });
    // The one string every request sends is the one `navigator.userAgent` reports (D52), read from
    // the same constant so the page and the wire cannot disagree (F011 failure 4, D77).
    native!("userAgent", |_c, _d| Ok::<_, Error>(meow_net::USER_AGENT));
    // S13: the prelude asks before it compiles an `on…=` attribute, so a policy without
    // `'unsafe-inline'` leaves the handler unrun (6079b2b review 2).
    // The prelude asks this instead of carrying a global, so each engine reads its own page's answer.
    let inline_handlers: Rc<Cell<bool>> = Rc::new(Cell::new(true));
    let allowed = inline_handlers.clone();
    native!("inlineHandlersAllowed", |_c, _d| Ok::<_, Error>(
        allowed.get()
    ));
    // A whole `style` declaration block — the attribute, or `style.cssText` — is inline CSS, held to
    // the page's `style-src-attr` (falling back to `style-src`, then `default-src`). The prelude asks
    // before it replaces the block; a single-property CSSOM write is not judged, as a browser has it.
    let style_attr_policy = policy.clone();
    native!("styleAttrAllowed", |_c, _d| Ok::<_, Error>(
        style_attr_policy.borrow().allows_style_attribute()
    ));
    // `connect-src` (falling back to `default-src`): the prelude asks before every `fetch`, XHR and
    // beacon, so a refused target never reaches `fetchStart` — no thread, no request. The prelude hands
    // in the URL it resolved against `location` (the pushed entry included), which `fetchStart` will ask;
    // a string this build cannot resolve is left for `fetchStart` to refuse as an invalid URL.
    let connect_policy = policy.clone();
    native!("connectAllowed", |_c, d, url: String| {
        let document = d.url().clone();
        let Ok(target) = document.join(&url) else {
            return Ok::<_, Error>(true);
        };
        Ok::<_, Error>(
            connect_policy
                .borrow()
                .allows_connect(document.as_str(), target.as_str()),
        )
    });
    // `document.referrer`: the URL of the page whose link led here, empty for a typed address, a
    // bookmark, a history move or a restored tab. The shell hands it in when the document is built;
    // a script never chooses it.
    let page_referrer = referrer.clone();
    native!("referrer", |_c, _d| Ok::<_, Error>(
        (*page_referrer).clone()
    ));
    // F011 failure 5: `document.currentScript` is the `<script>` whose code is running; `start`
    // sets it around each eval, and it is empty for an inline handler or a timer, as a browser reports.
    native!("currentScript", |_c, _d| {
        Ok::<_, Error>(CURRENT_SCRIPT.with(|c| c.get().map(fid)))
    });
    // Resolve a relative `src`/`href` against the page's URL for `HTMLScriptElement.src` (D78).
    native!("resolve", |_c, d, s: String| {
        Ok::<_, Error>(
            d.url()
                .join(&s)
                .map_or_else(|_| s.clone(), |u| u.to_string()),
        )
    });
    // D90: the components `URL` and `location` are made of, from the same parser the loader uses, so
    // the page cannot see a URL the shell would fetch differently. `[href, protocol, hostname, port,
    // host, pathname, search, hash, origin, username, password]`. `base` empty means the document's
    // own URL; an unparseable input is an error, which the prelude turns into a `TypeError`.
    native!("urlParts", |c, d, input: String, base: String| {
        let url = if base.is_empty() {
            d.url().join(&input).ok()
        } else {
            match url::Url::parse(&base) {
                Ok(base) => base.join(&input).ok(),
                Err(_) => return throw(&c, "invalid url"),
            }
        };
        let Some(url) = url else {
            return throw(&c, "invalid url");
        };
        Ok::<_, Error>(url_parts(&url))
    });
    // D90: a component setter, reparsed by that same parser (`URL.prototype.pathname = …` and friends).
    native!("urlSet", |c,
                       _d,
                       href: String,
                       field: String,
                       value: String| {
        let Ok(mut url) = url::Url::parse(&href) else {
            return throw(&c, "invalid url");
        };
        let ok = match field.as_str() {
            "protocol" => url.set_scheme(value.trim_end_matches(':')).is_ok(),
            "hostname" | "host" => url.set_host(Some(&value)).is_ok(),
            "port" => url
                .set_port(if value.is_empty() {
                    None
                } else {
                    value.parse().ok()
                })
                .is_ok(),
            "pathname" => {
                url.set_path(&value);
                true
            }
            "search" => {
                let query = value.trim_start_matches('?');
                url.set_query((!query.is_empty()).then_some(query));
                true
            }
            "hash" => {
                let hash = value.trim_start_matches('#');
                url.set_fragment((!hash.is_empty()).then_some(hash));
                true
            }
            _ => false,
        };
        if !ok {
            return throw(&c, "invalid url component");
        }
        Ok::<_, Error>(url.to_string())
    });
    // D90: `window.matchMedia`'s one question — does this query match now? The page asks about its
    // own preferences and the window's size; only the two preferences F011/F013 found are answered,
    // and a feature this shell cannot know is `false`, which is what a browser answers to a feature
    // it does not support.
    native!("mediaMatches", |_c, _d, query: String| {
        Ok::<_, Error>(media_query_matches(&query, prefers_dark()))
    });
    // A responsive page's measurements: the viewport in CSS pixels — the window's physical size divided
    // by the scale it renders at, the same division `scroll_into_view` makes — and that scale as
    // `devicePixelRatio`. Asked on every read, so a resize is seen, and a document with no window
    // reports its own default viewport.
    native!("viewport", |c, d| {
        let viewport = d.viewport();
        let scale = viewport.scale_f64();
        let o = Object::new(c.clone())?;
        o.set("width", f64::from(viewport.window_size.0) / scale)?;
        o.set("height", f64::from(viewport.window_size.1) / scale)?;
        o.set("dpr", scale)?;
        Ok(o.into_value())
    });
    // F011 failure 5: in a debug build the prelude wraps the objects a page's script sees, and a
    // read of a member the bindings do not know is printed as `meow-js: missing <interface>.<member>`,
    // so the compat survey says what to implement. It is a diagnostic, not a page error: it is not
    // pushed into `errors`. The proxy is opt-in even in a debug build (`MEOW_JS_TRACE_MISSING=1`,
    // which the survey sets) so its overhead cannot move a script-budget test; a release build never
    // wraps anything.
    native!("debug", |_c, _d| {
        Ok::<_, Error>(
            cfg!(debug_assertions) && std::env::var_os("MEOW_JS_TRACE_MISSING").is_some(),
        )
    });
    native!("missing", |_c, _d, what: String| {
        to_stderr(&format!("meow-js: missing {what}"));
        Ok::<_, Error>(())
    });
    // `window.scrollTo`/`scrollBy`: the shell applies one move once this script has returned, because
    // the engine holds the document while it runs and only the shell can clamp the offset to the
    // document. Requests coalesce in one slot the way a browser's pending scroll does: a `To` replaces
    // it and a `By` adds to it, so a loop of scrolls costs one move and one `scroll` event per tick,
    // and the last request is never dropped.
    let scroll_offset = scroll_y.clone();
    // `window.scrollY`/`pageYOffset`: the shell's offset as of the start of the current script. A move
    // made later in this task is not visible until the next one, as in a browser; the prelude's
    // getters have no setter, so a page's assignment changes nothing.
    native!("scrollY", |_c, _d| Ok::<_, Error>(scroll_offset.get()));
    let queued_scrolls = scrolls.clone();
    // A page can name a coordinate the shell's clamp cannot undo: `scrollBy(0, Infinity)` followed by
    // `scrollBy(0, -Infinity)` sums to NaN in this one slot, and a NaN offset survives `clamp` for the
    // life of the document — every later key, Home and `scrollTo` then computes from it, and the
    // shell's "the offset moved" compare sees a change on every tick, so a scroll listener runs
    // forever. A non-finite request is dropped before it reaches the slot, and every coalesced sum is
    // held to the same ±1e9 the shell clamps to, so two finite requests cannot reach an infinity
    // either.
    native!("scroll", |_c,
                       _d,
                       absolute: bool,
                       x: f64,
                       y: f64,
                       smooth: bool| {
        if !x.is_finite() || !y.is_finite() {
            return Ok::<_, Error>(());
        }
        let clamp = |v: f64| v.clamp(-MAX_SCROLL_OFFSET, MAX_SCROLL_OFFSET);
        let (x, y) = (clamp(x), clamp(y));
        let mut slot = queued_scrolls.borrow_mut();
        // The last request's `behavior` is the move's, as the last one's offset is.
        slot.1 = smooth;
        let slot = &mut slot.0;
        *slot = Some(match (*slot, absolute) {
            (Some(ScrollRequest::To(x0, y0)), false) => {
                ScrollRequest::To(clamp(x0 + x), clamp(y0 + y))
            }
            (Some(ScrollRequest::By(dx0, dy0)), false) => {
                ScrollRequest::By(clamp(dx0 + x), clamp(dy0 + y))
            }
            (_, true) => ScrollRequest::To(x, y),
            (None, false) => ScrollRequest::By(x, y),
        });
        Ok::<_, Error>(())
    });
    // `HTMLElement.prototype.click`: the shell plays the click through the pointer-event path a
    // user's click takes, once this script has returned — the engine holds the document while it
    // runs, so the dispatch cannot happen inside the call.
    let queued = clicks.clone();
    let click_flag = click_flag.clone();
    native!("click", |_c, _d, id: f64| {
        let id = unfid(id);
        // The spec's click-in-progress rule: an element's `click()` while its own click is being
        // dispatched is a no-op, so `b.onclick = () => b.click()` cannot requeue forever.
        if click_flag.get() == Some(id) {
            return Ok::<_, Error>(());
        }
        let mut queue = queued.borrow_mut();
        // A page that clicks other elements from a listener is bounded per tick by the shell; this
        // bound keeps the queue itself from growing while the window thread is busy.
        if queue.len() < MAX_PENDING_CLICKS {
            queue.push(id);
        }
        Ok::<_, Error>(())
    });
    // `HTMLFormElement.prototype.submit`: the primitive that submits with no submitter and fires no
    // `submit` event. Like `click()`, the shell plays it once this script has returned — it builds the
    // data set and queues the navigation, neither of which can run here.
    let queued_forms = forms.clone();
    native!("formSubmit", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        let form = d
            .get_node(id)
            .and_then(|n| n.element_data())
            .is_some_and(|e| &*e.name.local == "form");
        if !form {
            return throw(&c, "submit is only defined on a form");
        }
        let mut queue = queued_forms.borrow_mut();
        if queue.len() < MAX_PENDING_FORMS {
            queue.push((id, None));
        }
        Ok::<_, Error>(())
    });
    // `HTMLFormElement.prototype.requestSubmit`: the submit event already ran in the prelude, so this
    // only queues the navigation; the submitter rides along so its formaction/formmethod/formenctype/
    // formtarget apply as a click's would. A submitter a listener removed is no submitter, not an error.
    let queued_forms = forms.clone();
    native!("formRequestSubmit", |c, d, id: f64, submitter: f64| {
        let id = element(&c, d, id)?;
        let form = d
            .get_node(id)
            .and_then(|n| n.element_data())
            .is_some_and(|e| &*e.name.local == "form");
        if !form {
            return throw(&c, "requestSubmit is only defined on a form");
        }
        let submitter = if submitter >= 0.0 {
            d.get_node(unfid(submitter)).map(|node| node.id)
        } else {
            None
        };
        let mut queue = queued_forms.borrow_mut();
        if queue.len() < MAX_PENDING_FORMS {
            queue.push((id, submitter));
        }
        Ok::<_, Error>(())
    });
    native!("navigate", |c, d, href: String, replace: bool| {
        let Ok(url) = d.url().join(&href) else {
            return throw(&c, "invalid url");
        };
        let opts = NavigationOptions::new(url, None, d.id());
        // The embedder takes this mark at the one navigation it makes per request
        // (`meow_shell::nav::Navigator::go`), so a script cannot start a download (S11).
        SCRIPT_NAVIGATION.with(|flag| flag.set(true));
        // `location.replace` takes the current history entry's place; the embedder carries this to
        // the one navigation it makes, like the mark above.
        SCRIPT_REPLACE.with(|flag| flag.set(replace));
        d.navigation_provider.clone().navigate_to(opts);
        Ok(())
    });
    // `window.open` to a new tab: only inside the user's own press, which the first open uses up, so a
    // page cannot open tabs on load, from a timer, or several from one click. `false` when refused.
    native!("openTab", |c, d, href: String| {
        let Ok(url) = d.url().join(&href) else {
            return throw(&c, "invalid url");
        };
        if !USER_ACTIVATION.with(Cell::take) {
            return Ok(false);
        }
        let opts = NavigationOptions::new(url, None, d.id());
        SCRIPT_NAVIGATION.with(|flag| flag.set(true));
        SCRIPT_REPLACE.with(|flag| flag.set(false));
        SCRIPT_NEW_TAB.with(|flag| flag.set(true));
        d.navigation_provider.clone().navigate_to(opts);
        Ok(true)
    });
    // `location.hash = …` is a same-document fragment move by definition (the HTML setter never
    // loads), so the request is marked as one: the shell scrolls the page it has instead of guessing
    // from the URL, which a reload can share. A copy of `navigate` with `replace = false`, plus that mark.
    native!("navigateFragment", |c, d, href: String| {
        let Ok(url) = d.url().join(&href) else {
            return throw(&c, "invalid url");
        };
        let opts = NavigationOptions::new(url, None, d.id());
        SCRIPT_NAVIGATION.with(|flag| flag.set(true));
        SCRIPT_REPLACE.with(|flag| flag.set(false));
        SCRIPT_FRAGMENT.with(|flag| flag.set(true));
        d.navigation_provider.clone().navigate_to(opts);
        Ok(())
    });
    // Storage (M6): the object surface and the JSON are the prelude's; the origin, the file and the
    // byte count are here. `storeLoad`/`storeSave` are no-ops with no data directory to write to.
    native!("storeLoad", |_c, d| {
        Ok::<_, Error>(
            store_file(d.url(), persistent).and_then(|(origin, path)| read_storage(&path, &origin)),
        )
    });
    // A file that is this origin's but not JSON is renamed aside once, so the page's next write cannot
    // destroy bytes a hand edit, a half-written file or another program left. The sibling keeps the
    // original name and adds `.aside` (or `.aside-N` when that name is taken, so a second keep does not
    // destroy the first), so it is not a `*.json` this module reads or counts. Best effort: the page
    // must keep working even when the rename cannot happen.
    native!("storeAside", |_c, d, unparseable: String| {
        let Some((origin, path)) = store_file(d.url(), persistent) else {
            return Ok::<_, Error>(());
        };
        // 65be427 after-promotion 2: another tab of this origin may have saved a good file between this page's
        // read and this call. Only the file that was read — same origin line, same bytes — is kept; one that
        // has since changed is left where it is. The keep is bounded (39c12b1 review): only the newest two
        // aside copies survive, so a store that keeps going corrupt cannot grow the profile without limit.
        if store_read_unchanged(&path, &origin, &unparseable) {
            let _ = keep_aside(&path);
        }
        Ok::<_, Error>(())
    });
    // The page's map is here, not in the prelude: a change is a map update and a dirty bit, and the
    // file is written at most once a second (Js::tick) and once when the engine is dropped. Reads come
    // from this map; the origin line, atomic write, 0600 and the total cap are unchanged.
    storage_native!("storeGet", store, |_c, d, key: String| {
        let (origin, path) = storage_slot(d.url(), persistent);
        let mut store = store.borrow_mut();
        store.init(origin, path);
        Ok::<_, Error>(store.get(&key))
    });
    storage_native!("storeKeys", store, |_c, d| {
        let (origin, path) = storage_slot(d.url(), persistent);
        let mut store = store.borrow_mut();
        store.init(origin, path);
        Ok::<_, Error>(store.keys())
    });
    // `enforce` is false while the prelude seeds the map from the file: a store that was written under
    // the caps must load even if another origin has grown since. `flush` is true for the page's own
    // change, so the first write still throws synchronously on an unwritable directory.
    storage_native!(
        "storeSet",
        store,
        |c, d, key: String, value: String, enforce: bool, flush: bool| {
            let (origin, path) = storage_slot(d.url(), persistent);
            let mut store = store.borrow_mut();
            store.init(origin, path);
            store
                .set(key, value, enforce, flush)
                .map_err(|e| rquickjs::Exception::throw_message(&c, &format!("storage: {e}")))
        }
    );
    storage_native!("storeRemove", store, |c, d, key: String, flush: bool| {
        let (origin, path) = storage_slot(d.url(), persistent);
        let mut store = store.borrow_mut();
        store.init(origin, path);
        store
            .remove(&key, flush)
            .map_err(|e| rquickjs::Exception::throw_message(&c, &format!("storage: {e}")))
    });
    storage_native!("storeClear", store, |c, d, flush: bool| {
        let (origin, path) = storage_slot(d.url(), persistent);
        let mut store = store.borrow_mut();
        store.init(origin, path);
        store
            .clear(flush)
            .map_err(|e| rquickjs::Exception::throw_message(&c, &format!("storage: {e}")))
    });
    // The page added its first `storage` listener: bind the origin store (so its file is the poll's
    // snapshot) and let `Js::tick` poll it once per clean tick for another tab's writes.
    storage_native!("watchStorage", store, |_c, d| {
        let (origin, path) = storage_slot(d.url(), persistent);
        let mut store = store.borrow_mut();
        store.init(origin, path);
        store.watch();
        Ok::<_, Error>(())
    });
    // The page asks before saving whether a value keeps the total under the cap, so `setItem` can
    // throw its own `QuotaExceededError` instead of surfacing the native's generic error (S13).
    native!("storeFits", |_c, d, items: f64| {
        let Some((origin, path)) = store_file(d.url(), persistent) else {
            return Ok::<_, Error>(true);
        };
        Ok::<_, Error>(storage_fits(&path, &origin, items.max(0.0) as usize))
    });
    native!("storeBytes", |_c, _d, s: String| Ok::<_, Error>(
        s.len() as f64
    ));
    // The bytes behind `crypto.getRandomValues` and `crypto.randomUUID`: `/dev/urandom` through std,
    // no dependency. The Web Crypto spec caps one call at [`RANDOM_MAX`] bytes with a
    // `QuotaExceededError`; the read is a native call, so it runs under the interrupt budget above.
    native!("random", |c, _d, count: f64| random_bytes(c, count));
    // `crypto.subtle.digest`: the SHA family the TLS stack already carries, over the bytes the page
    // handed in. The prelude names the algorithm in its canonical spelling and rejects any other
    // before it gets here; the hash runs under the interrupt budget like any native.
    native!("digest", |c, _d, algorithm: String, data: Vec<u8>| {
        use aws_lc_rs::digest::{SHA1_FOR_LEGACY_USE_ONLY, SHA256, SHA384, SHA512, digest};
        let algorithm = match algorithm.as_str() {
            "SHA-1" => &SHA1_FOR_LEGACY_USE_ONLY,
            "SHA-256" => &SHA256,
            "SHA-384" => &SHA384,
            "SHA-512" => &SHA512,
            _ => {
                return Err(rquickjs::Exception::throw_dom(
                    &c,
                    "NotSupportedError",
                    "Unrecognized algorithm name",
                ));
            }
        };
        Ok::<_, Error>(digest(algorithm, &data).as_ref().to_vec())
    });
    n.set("storageQuota", STORAGE_QUOTA as f64)?;
    // The page's clock reads in whole 100 µs steps, as browsers coarsen theirs against timing
    // fingerprints. Truncation only ever holds the clock still, never moves it back, so `now()` stays
    // monotonic for a page that measures a load with it. It is `page_ms`, the same reading a timer's
    // tick is judged by, so a due the page clock reports is always due at its own deadline.
    n.set(
        "now",
        Function::new(ctx.clone(), move || page_ms(t0, Instant::now()))?,
    )?;
    // Each handler/timer callback gets a fresh interrupt budget, still capped by the page's total.
    // Its own handle: the native below reads `deadline` too.
    let budget_deadline = deadline.clone();
    n.set(
        "budget",
        Function::new(ctx.clone(), move || {
            budget_deadline.set((Instant::now() + script_budget()).min(page_deadline.get()))
        })?,
    )?;
    // What the prelude asks before it reports a throw to the page: past the deadline not even the
    // error event could run, so the engine's log line is the report (D166) and the report must not
    // become another throw.
    let report_deadline = deadline.clone();
    n.set(
        "hasBudget",
        Function::new(ctx.clone(), move || Instant::now() < report_deadline.get())?,
    )?;
    n.set(
        "err",
        Function::new(ctx.clone(), move |what: String, msg: String| {
            let e = format!("meow-js: {what}: {msg}");
            to_stderr(&e);
            push_error(&mut errors.borrow_mut(), e);
        })?,
    )?;
    n.set(
        "log",
        Function::new(ctx.clone(), |level: String, msg: String| {
            to_stderr(&console_line(&level, &msg));
        })?,
    )?;
    // `WebSocket`. `wsOpen` resolves the URL against the document, refuses a scheme, a mixed
    // ws: socket, a policy's `connect-src` and a page over its socket cap before any thread starts, and
    // otherwise hands the connection to a socket thread; it returns the refusal, or null. `wsSend` and
    // `wsClose` queue for that thread and never block the page.
    {
        let doc = doc.clone();
        let deadline = deadline.clone();
        let sockets = sockets.clone();
        let policy = policy.clone();
        n.set(
            "wsOpen",
            Function::new(
                ctx.clone(),
                move |c: Ctx<'js>, id: f64, url: String, protocols: Vec<String>| {
                    if Instant::now() > deadline.get() {
                        return throw(&c, "script budget exceeded");
                    }
                    let base = doc.borrow().url().clone();
                    let target = match meow_net::ws_target(base.as_str(), &url) {
                        Ok(target) => target,
                        Err(why) => return Ok(Some(why)),
                    };
                    // `connect-src` names http(s) sources, and a socket's scheme maps onto them.
                    let mut as_http = target.clone();
                    let _ = as_http.set_scheme(if target.scheme() == "wss" {
                        "https"
                    } else {
                        "http"
                    });
                    if !policy
                        .borrow()
                        .allows_connect(base.as_str(), as_http.as_str())
                    {
                        return Ok(Some("refused by the page's connect-src".to_owned()));
                    }
                    if sockets.borrow().len() >= socket::MAX_SOCKETS {
                        return Ok(Some(format!(
                            "too many WebSockets open (limit {})",
                            socket::MAX_SOCKETS
                        )));
                    }
                    let sock =
                        match socket::open(id, base.to_string(), target.to_string(), protocols) {
                            Ok(sock) => sock,
                            Err(why) => return Ok(Some(why)),
                        };
                    sockets.borrow_mut().push(sock);
                    Ok::<Option<String>, Error>(None)
                },
            )?,
        )?;
    }
    {
        let sockets = sockets.clone();
        let deadline = deadline.clone();
        n.set(
            "wsSend",
            Function::new(
                ctx.clone(),
                move |c: Ctx<'js>, id: f64, text: Option<String>, bytes: Option<Vec<u8>>| {
                    if Instant::now() > deadline.get() {
                        return throw(&c, "script budget exceeded");
                    }
                    let mut sockets = sockets.borrow_mut();
                    let Some(at) = sockets.iter().position(|s| s.id == id) else {
                        return Ok(0.0);
                    };
                    let sock = &sockets[at];
                    let (len, message) = match (text, bytes) {
                        (Some(text), _) => (text.len(), socket::Outgoing::Text(text)),
                        (None, Some(bytes)) => (bytes.len(), socket::Outgoing::Binary(bytes)),
                        (None, None) => return Ok(0.0),
                    };
                    if len > meow_net::WS_MAX_MESSAGE {
                        return Err(rquickjs::Exception::throw_range(
                            &c,
                            "WebSocket message is larger than this build sends",
                        ));
                    }
                    let queued = sock.buffered.load(std::sync::atomic::Ordering::Relaxed);
                    if queued + len > socket::MAX_BUFFERED {
                        // A full buffer fails the socket: it leaves the page's list, so its thread
                        // sees the page gone, closes and ends, and the prelude reports an error and
                        // an unclean close. Nothing more is queued.
                        sockets.remove(at);
                        return Ok(-1.0);
                    }
                    let total = sock
                        .buffered
                        .fetch_add(len, std::sync::atomic::Ordering::Relaxed)
                        + len;
                    sock.send(message);
                    Ok::<f64, Error>(total as f64)
                },
            )?,
        )?;
    }
    {
        let sockets = sockets.clone();
        native!("wsClose", |_c, _d, id: f64, code: f64, reason: String| {
            if let Some(sock) = sockets.borrow().iter().find(|s| s.id == id) {
                sock.send(socket::Outgoing::Close(code as u16, reason));
            }
            Ok::<_, Error>(())
        });
    }
    {
        let sockets = sockets.clone();
        native!("wsBuffered", |_c, _d, id: f64| {
            Ok::<_, Error>(
                sockets
                    .borrow()
                    .iter()
                    .find(|s| s.id == id)
                    .map_or(0.0, |s| {
                        s.buffered.load(std::sync::atomic::Ordering::Relaxed) as f64
                    }),
            )
        });
    }
    // Dedicated workers: the script must be the page's own origin, and allowed by its `worker-src`
    // (falling back to `child-src`, then `default-src`) and by the `script-src` list the page already
    // holds it to; each worker is a thread and a runtime, at most `worker::MAX_WORKERS` at once. A
    // refusal comes back as the [name, message] of the `DOMException` the prelude throws.
    {
        let workers = workers.clone();
        let policy = policy.clone();
        native!("workerStart", |_c, d, id: f64, url: String| {
            let refuse = |name: &str, why: &str| Ok(Some(vec![name.to_owned(), why.to_owned()]));
            let base = d.url().clone();
            let Ok(target) = base.join(&url) else {
                return refuse("SyntaxError", "invalid worker url");
            };
            if !same_origin(&base, &target) {
                return refuse(
                    "SecurityError",
                    "a worker's script must be the page's own origin",
                );
            }
            if !policy
                .borrow()
                .allows_worker(base.as_str(), target.as_str())
            {
                return refuse("SecurityError", "blocked by Content-Security-Policy");
            }
            if !policy
                .borrow()
                .allows_added_external(base.as_str(), target.as_str(), None)
            {
                return refuse("SecurityError", "blocked by Content-Security-Policy");
            }
            if workers.borrow().len() >= worker::MAX_WORKERS {
                return refuse(
                    "QuotaExceededError",
                    &format!("too many workers (limit {})", worker::MAX_WORKERS),
                );
            }
            let page_policy = policy.borrow().clone();
            match worker::spawn(id, base.to_string(), target.to_string(), page_policy) {
                Ok(handle) => {
                    workers.borrow_mut().push(handle);
                    Ok::<_, Error>(None)
                }
                Err(why) => refuse("OperationError", &why),
            }
        });
    }
    {
        let workers = workers.clone();
        native!("workerPost", |_c, _d, id: f64, json: String| {
            if json.len() > worker::MAX_WORKER_MESSAGE {
                return Ok(Some(vec![
                    "DataCloneError".to_owned(),
                    "the message is over the 1 MiB limit".to_owned(),
                ]));
            }
            let workers = workers.borrow();
            let Some(w) = workers.iter().find(|w| w.id == id) else {
                return Ok::<_, Error>(None);
            };
            Ok(w.post(json)
                .err()
                .map(|why| vec!["QuotaExceededError".to_owned(), why]))
        });
    }
    {
        let workers = workers.clone();
        native!("workerTerminate", |_c, _d, id: f64| {
            workers.borrow_mut().retain(|w| w.id != id);
            Ok::<_, Error>(())
        });
    }
    // `<canvas>` 2D drawing: the prelude's context keeps the state and builds paths in device
    // coordinates; these natives draw into the canvas's bitmap. A canvas past its size cap has no
    // bitmap, and every one of these leaves it alone.
    {
        let canvases = canvases.clone();
        native!("canvasInit", |_c, _d, id: f64, width: f64, height: f64| {
            let size = |v: f64| {
                if v.is_finite() && v >= 0.0 {
                    v.min(f64::from(u32::MAX)) as u32
                } else {
                    0
                }
            };
            Ok::<_, Error>(canvases.borrow_mut().init(
                unfid(id).as_u64() as usize,
                size(width),
                size(height),
            ))
        });
    }
    {
        let canvases = canvases.clone();
        native!(
            "canvasPath",
            |_c, d, id: f64, kind: u32, path: Vec<f64>, style: Vec<f64>, opts: Vec<f64>| {
                let pattern = pattern_source(&canvases.borrow(), d, &style);
                canvases.borrow_mut().path(
                    unfid(id).as_u64() as usize,
                    kind,
                    &path,
                    &style,
                    &opts,
                    pattern.as_ref(),
                );
                Ok::<_, Error>(())
            }
        );
    }
    {
        let canvases = canvases.clone();
        native!("canvasShadow", |_c, _d, id: f64, shadow: Vec<f64>| {
            canvases
                .borrow_mut()
                .set_shadow(unfid(id).as_u64() as usize, &shadow);
            Ok::<_, Error>(())
        });
    }
    {
        let canvases = canvases.clone();
        native!("canvasState", |_c, _d, id: f64, op: u32| {
            canvases.borrow_mut().state(unfid(id).as_u64() as usize, op);
            Ok::<_, Error>(())
        });
    }
    {
        let canvases = canvases.clone();
        native!("canvasRead", |c,
                               _d,
                               id: f64,
                               x: f64,
                               y: f64,
                               w: f64,
                               h: f64| {
            let (w, h) = (w.max(0.0) as u32, h.max(0.0) as u32);
            if u64::from(w) * u64::from(h) > canvas::MAX_CANVAS_PIXELS {
                return throw_range(&c, "the image data is over the canvas size cap");
            }
            let bytes =
                canvases
                    .borrow()
                    .read(unfid(id).as_u64() as usize, x as i64, y as i64, w, h);
            rquickjs::ArrayBuffer::new(c.clone(), bytes)
        });
    }
    {
        let canvases = canvases.clone();
        native!(
            "canvasWrite",
            |c, _d, id: f64, x: f64, y: f64, w: f64, h: f64, packed: String| {
                let (w, h) = (w.max(0.0) as u32, h.max(0.0) as u32);
                let Some(bytes) = unpack_binary_body(&packed) else {
                    return throw(&c, "image data is not byte-packed");
                };
                // ImageData's width and height are plain properties a page can rewrite.
                let pixels = u64::from(w) * u64::from(h);
                if pixels > canvas::MAX_CANVAS_PIXELS || pixels * 4 != bytes.len() as u64 {
                    return throw_range(&c, "the image data does not match its size");
                }
                canvases.borrow_mut().write(
                    unfid(id).as_u64() as usize,
                    x as i64,
                    y as i64,
                    w,
                    h,
                    &bytes,
                );
                Ok::<_, Error>(())
            }
        );
    }
    {
        let canvases = canvases.clone();
        native!(
            "canvasImage",
            |_c, d, id: f64, kind: u32, source: f64, rect: Vec<f64>, opts: Vec<f64>| {
                // 0: another canvas's bitmap; 1: an `<img>`'s decoded pixels (none yet: nothing drawn).
                let pixmap = if kind == 0 {
                    canvases.borrow().snapshot(unfid(source).as_u64() as usize)
                } else {
                    d.get_node(unfid(source))
                        .and_then(|n| n.element_data())
                        .and_then(|e| e.raster_image_data())
                        .and_then(|img| {
                            canvas::pixmap_from_rgba(img.width, img.height, img.data.as_ref())
                        })
                };
                if let Some(pixmap) = pixmap {
                    canvases
                        .borrow_mut()
                        .image(unfid(id).as_u64() as usize, &pixmap, &rect, &opts);
                }
                Ok::<_, Error>(())
            }
        );
    }
    native!("canvasHit", |_c,
                          _d,
                          kind: u32,
                          path: Vec<f64>,
                          x: f64,
                          y: f64,
                          opts: Vec<f64>| {
        Ok::<_, Error>(canvas::hit(kind, &path, x, y, &opts))
    });
    // Canvas text: `families` and `font`'s [size px, weight, italic] are the context's `font` as the
    // prelude parsed it; for drawing, `font` goes on with x, y, align (0 start/left, 1 end/right,
    // 2 center), baseline (0 alphabetic, 1 top, 2 hanging, 3 middle, 4 ideographic/bottom), the
    // maximum width (negative: none) and 1 to stroke.
    native!(
        "canvasMeasure",
        |_c, d, text: String, families: String, font: Vec<f64>| {
            let shaped = canvas_text::shape(
                &d.font_context(),
                &text,
                &text_font(&families, &font),
                false,
            );
            Ok::<_, Error>(vec![
                f64::from(shaped.width),
                f64::from(shaped.ascent),
                f64::from(shaped.descent),
                f64::from(shaped.ink_ascent),
                f64::from(shaped.ink_descent),
            ])
        }
    );
    {
        let canvases = canvases.clone();
        native!(
            "canvasText",
            |_c,
             d,
             id: f64,
             text: String,
             families: String,
             font: Vec<f64>,
             style: Vec<f64>,
             opts: Vec<f64>| {
                // `font` carries the place after the font's own four numbers, then whether to stroke.
                let place: Vec<f64> = font.iter().skip(3).copied().collect();
                let stroke = font.get(8).is_some_and(|v| *v != 0.0);
                let pattern = pattern_source(&canvases.borrow(), d, &style);
                let shaped = canvas_text::shape(
                    &d.font_context(),
                    &text,
                    &text_font(&families, &font),
                    true,
                );
                let Some(glyphs) = shaped.path else {
                    return Ok::<_, Error>(());
                };
                let at = |i: usize, v: f64| {
                    place.get(i).copied().filter(|x| x.is_finite()).unwrap_or(v) as f32
                };
                let max = at(4, -1.0);
                let squeeze = if max >= 0.0 && shaped.width > max && shaped.width > 0.0 {
                    max / shaped.width
                } else {
                    1.0
                };
                let width = shaped.width * squeeze;
                let dx = match at(2, 0.0) as u32 {
                    1 => -width,
                    2 => -width / 2.0,
                    _ => 0.0,
                };
                let dy = match at(3, 0.0) as u32 {
                    1 => shaped.ascent,
                    2 => shaped.ascent * 0.8,
                    3 => (shaped.ascent - shaped.descent) / 2.0,
                    4 => -shaped.descent,
                    _ => 0.0,
                };
                canvases.borrow_mut().text(
                    unfid(id).as_u64() as usize,
                    stroke,
                    &glyphs,
                    at(0, 0.0) + dx,
                    at(1, 0.0) + dy,
                    squeeze,
                    &style,
                    &opts,
                    pattern.as_ref(),
                );
                Ok::<_, Error>(())
            }
        );
    }
    {
        let canvases = canvases.clone();
        native!("canvasPng", |_c, _d, id: f64| {
            use base64::Engine as _;
            let png = canvases.borrow().png(unfid(id).as_u64() as usize);
            Ok::<_, Error>(format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png)
            ))
        });
    }
    // `indexedDB` on disk: the prelude loads the site's databases once, at its first use, and hands
    // back the whole serialised set after each change; a save past the quotas answers why, and the
    // prelude aborts the transaction with a `QuotaExceededError`. A document with no store (opaque
    // origin, no data directory) keeps its databases in memory only.
    // A file that holds something but not this origin's text (a damaged byte, no rights, another
    // origin) reads as no databases, so it is marked for the next save to keep aside.
    {
        let idb = idb.clone();
        native!("idbLoad", |_c, d| {
            let Some((origin, path)) = store_file(d.url(), persistent)
                .and_then(|(origin, path)| Some((origin, idb_disk::idb_path(&path)?)))
            else {
                return Ok::<_, Error>(None);
            };
            let loaded = idb_disk::load(&path, &origin);
            if loaded.is_none() && std::fs::metadata(&path).is_ok_and(|m| m.len() > 0) {
                idb.borrow_mut().mark_damaged(path);
            }
            Ok(loaded)
        });
    }
    {
        let idb = idb.clone();
        native!("idbSave", |_c, d, text: String| {
            let Some((origin, path)) = store_file(d.url(), persistent)
                .and_then(|(origin, path)| Some((origin, idb_disk::idb_path(&path)?)))
            else {
                return Ok::<_, Error>(None);
            };
            if let Err(why) = idb_disk::admit(&path, &origin, &text) {
                return Ok(Some(why));
            }
            idb.borrow_mut().stage(path, origin, text);
            Ok(None)
        });
    }
    // The prelude reports back whether the body `idbLoad` handed it parsed. When it did not, the
    // document's next save renames the file to `<file>.bad` before writing over it, so one damaged
    // file does not cost the site the only copy of what it stored.
    {
        let idb = idb.clone();
        native!("idbLoaded", |_c, d, parsed: bool| {
            if !parsed
                && let Some((_, path)) = store_file(d.url(), persistent)
                    .and_then(|(origin, path)| Some((origin, idb_disk::idb_path(&path)?)))
            {
                idb.borrow_mut().mark_damaged(path);
            }
            Ok::<_, Error>(())
        });
    }
    // `fetch()` (M6): the request runs on its own thread, so a page waiting on the network never holds
    // up the UI thread; the event loop collects the result through `Js::poll_fetches`. The page's promise
    // is rejected, not thrown at, so a caller sees a rejection for anything this refuses. Returns the
    // rejection message, or null once the request is in flight.
    {
        let doc = doc.clone();
        let deadline = deadline.clone();
        let fetches = fetches.clone();
        let policy = policy.clone();
        n.set(
            "fetchStart",
            Function::new(
                ctx.clone(),
                move |c: Ctx<'js>,
                      id: f64,
                      url: String,
                      method: String,
                      headers: Vec<String>,
                      body: Option<String>,
                      flags: u32| {
                    let binary_body = flags & FETCH_BINARY_BODY != 0;
                    let ignore_response = flags & FETCH_IGNORE_RESPONSE != 0;
                    let omit_credentials = flags & FETCH_OMIT_CREDENTIALS != 0;
                    if Instant::now() > deadline.get() {
                        return throw(&c, "script budget exceeded");
                    }
                    // F4: each in-flight fetch is a thread holding up to 32 MiB, so a loop inside the page's
                    // script budget cannot start an unbounded number of them. Judged first, so a fetch
                    // refused for it unpacks and copies nothing of its body.
                    if fetches.borrow().len() >= MAX_PENDING_FETCHES {
                        return Ok(Some(format!(
                            "too many fetches in flight (limit {MAX_PENDING_FETCHES})"
                        )));
                    }
                    let base = doc.borrow().url().clone();
                    let Ok(target) = base.join(&url) else {
                        return Ok(Some("invalid url".to_owned()));
                    };
                    // Another origin goes through CORS, on http(s) only. A beacon stays
                    // same-origin: nobody reads its answer, so there is no CORS check to make.
                    let cross_origin = !same_origin(&base, &target);
                    if cross_origin {
                        let http = |u: &url::Url| matches!(u.scheme(), "http" | "https");
                        if !http(&base) || !http(&target) {
                            return Ok(Some(
                                "only an http(s) page can fetch an http(s) URL of another origin"
                                    .to_owned(),
                            ));
                        }
                        if ignore_response {
                            return Ok(Some("a beacon may not go to another origin".to_owned()));
                        }
                    }
                    let method = method.to_ascii_uppercase();
                    if !matches!(method.as_str(), "GET" | "POST") {
                        return Ok(Some(format!("fetch method {method} is not supported yet")));
                    }
                    if method == "GET" && body.is_some() {
                        return Ok(Some("a GET fetch cannot carry a body".to_owned()));
                    }
                    let body: Option<Vec<u8>> = match body {
                        Some(text) if binary_body => match unpack_binary_body(&text) {
                            Some(bytes) => Some(bytes),
                            None => {
                                return Ok(Some("binary fetch body is not byte-packed".to_owned()));
                            }
                        },
                        Some(text) => Some(text.into_bytes()),
                        None => None,
                    };
                    let pairs = match header_pairs(&headers) {
                        Ok(pairs) => pairs,
                        Err(why) => return Ok(Some(why)),
                    };
                    // The page's content type describes the POST body, so it is passed as that rather
                    // than sent twice.
                    let content_type = pairs
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                        .map(|(_, value)| value.clone())
                        .unwrap_or_else(|| DEFAULT_FETCH_CONTENT_TYPE.to_owned());
                    let headers: Vec<(String, String)> = pairs
                        .into_iter()
                        .filter(|(name, _)| !name.eq_ignore_ascii_case("content-type"))
                        .collect();
                    let (tx, rx) = std::sync::mpsc::channel();
                    let doc_url = base.to_string();
                    let target = target.to_string();
                    let referrer_policy = policy.borrow().referrer();
                    let spawned =
                        std::thread::Builder::new()
                            .name("meow-fetch".into())
                            .spawn(move || {
                                let headers: Vec<(&str, &str)> = headers
                                    .iter()
                                    .map(|(name, value)| (name.as_str(), value.as_str()))
                                    .collect();
                                let body =
                                    body.as_deref().map(|bytes| (content_type.as_str(), bytes));
                                let request = meow_net::PageRequest {
                                    url: &target,
                                    method: &method,
                                    headers: &headers,
                                    body,
                                    referrer_policy,
                                };
                                // A cross-origin request carries no cookies whatever it asks;
                                // `omit` keeps a same-origin one cookie-less too.
                                let answer = if cross_origin {
                                    meow_net::fetch_cors(&doc_url, request)
                                } else if omit_credentials {
                                    meow_net::fetch_page_without_credentials(&doc_url, request)
                                } else {
                                    meow_net::fetch_page(&doc_url, request)
                                };
                                let done = match answer {
                                    Ok(response) => {
                                        // A beacon's response is nobody's to read: skip the decode
                                        // rather than build a body that is dropped at the poller.
                                        let (body, bytes) = if ignore_response {
                                            (None, None)
                                        } else {
                                            let (text, bytes) = body_parts(
                                                response.body,
                                                response.charset.as_deref(),
                                            );
                                            (Some(text), bytes)
                                        };
                                        Fetched {
                                            status: response.status,
                                            headers: response.headers,
                                            final_url: response.final_url,
                                            redirected: response.redirected,
                                            body,
                                            bytes,
                                            error: None,
                                        }
                                    }
                                    Err(err) => Fetched {
                                        status: 0,
                                        headers: Vec::new(),
                                        final_url: String::new(),
                                        redirected: false,
                                        body: None,
                                        bytes: None,
                                        // Another origin's failure reaches the page as Fetch's bare
                                        // "Failed to fetch", so a page cannot tell a refused port from a
                                        // CORS refusal and scan with it; the reason goes to the log.
                                        error: Some(if cross_origin {
                                            to_stderr(&format!("cross-origin fetch: {err}"));
                                            "Failed to fetch".to_owned()
                                        } else {
                                            err.to_string()
                                        }),
                                    },
                                };
                                tx.send(done).ok();
                            });
                    match spawned {
                        Ok(_) => {
                            fetches.borrow_mut().push(InFlight {
                                id,
                                rx,
                                ignored: ignore_response,
                            });
                            Ok(None)
                        }
                        Err(err) => Ok(Some(format!("cannot start the fetch thread: {err}"))),
                    }
                },
            )?,
        )?;
    }
    let prelude: Function = ctx.eval(PRELUDE)?;
    let install_encoding_crypto: Function = ctx.eval(ENCODING_CRYPTO)?;
    prelude.call::<_, ()>((n, ctx.globals(), eval_refused, install_encoding_crypto))?;
    Ok((tree_changes, added, inline_handlers))
}

/// After `node` went into a parent: each waiting added script that is `node` or inside it gets its
/// insertion order, the first time ([`Added`]).
fn note_inserted(d: &BaseDocument, added: &RefCell<Added>, node: NodeId) {
    let mut added = added.borrow_mut();
    let mut next = added.inserted;
    for entry in &mut added.waiting {
        if entry.order.is_none() && within(d, node, entry.id) {
            next += 1;
            entry.order = Some(next);
        }
    }
    added.inserted = next;
}

/// True when `id` is `ancestor` or one of its descendants.
fn within(d: &BaseDocument, ancestor: NodeId, id: NodeId) -> bool {
    let mut up = Some(id);
    while let Some(at) = up {
        if at == ancestor {
            return true;
        }
        up = d.get_node(at).and_then(|n| n.parent);
    }
    false
}

/// True when `id` is in the document, not in a detached subtree.
fn connected(d: &BaseDocument, id: NodeId) -> bool {
    within(d, d.root_node().id, id)
}

/// A `<script>` we run: how it is named in logs and its source (or why it could not be read).
struct Script {
    id: NodeId,
    label: String,
    source: Result<String, String>,
    /// A `src` script: its error is muted for the page, as a non-CORS external script's is.
    external: bool,
    /// A `defer` external script: it runs after the parser's own and `async` scripts, when HTML has
    /// the document `"interactive"` — before `DOMContentLoaded`.
    deferred: bool,
    /// A module script's name, the URL its imports resolve against; `None` for a classic script.
    module: Option<String>,
}

/// When a classic external script runs: with the parser's own scripts in document order, after them
/// but still in document order (`defer`), or as soon as its bytes arrive (`async`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Timing {
    Parser,
    Defer,
    Async,
}

/// A script the page has, before its text is known: inline text is ready, an external one is a `src` to
/// fetch, with whatever `integrity` the element asked for (S-sri) and its `async`/`defer` timing.
enum ScriptSource {
    Inline(String),
    External {
        src: String,
        integrity: Option<String>,
        timing: Timing,
    },
}

/// Whether a `<script>` is a module script (`type="module"`).
fn is_module(node: &blitz_dom::Node) -> bool {
    modules::is_module_type(&script_type(node))
}

fn is_import_map(node: &blitz_dom::Node) -> bool {
    script_type(node).eq_ignore_ascii_case("importmap")
}

/// A `<script>`'s source when it is a classic or module script: its `src` to fetch, else its text.
/// Data blocks (json, templates) are skipped, and so is a classic script marked `nomodule`, which is
/// the fallback a page ships for browsers without modules.
fn classic_source(node: &blitz_dom::Node) -> Option<ScriptSource> {
    let ty = script_type(node);
    let module = modules::is_module_type(&ty);
    if !module
        && !CLASSIC_SCRIPT_TYPES
            .iter()
            .any(|classic| ty.eq_ignore_ascii_case(classic))
    {
        return None;
    }
    if !module && node.attr(LocalName::from("nomodule")).is_some() {
        return None;
    }
    Some(match node.attr(LocalName::from("src")) {
        None => ScriptSource::Inline(node.text_content()),
        Some(src) => ScriptSource::External {
            src: src.to_owned(),
            integrity: node.attr(LocalName::from("integrity")).map(str::to_owned),
            // `async` wins when both are present, as in HTML; they mean nothing on an inline script,
            // which never reaches this arm. A module is deferred unless it is `async`.
            timing: if node.attr(LocalName::from("async")).is_some() {
                Timing::Async
            } else if module || node.attr(LocalName::from("defer")).is_some() {
                Timing::Defer
            } else {
                Timing::Parser
            },
        },
    })
}

/// The 16 JavaScript MIME type essence strings (MIME Sniffing 4.6). A classic script's type must match
/// one of these whole: a parameter (`; charset=utf-8`) makes the element a data block, not JavaScript.
const CLASSIC_SCRIPT_TYPES: [&str; 16] = [
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];

/// The script's type after HTML "prepare the script element" steps 10-11: the `type` attribute when it
/// is present (an empty one is JavaScript, and `language` is ignored), else `text/` + a non-empty
/// `language`, else JavaScript. Leading and trailing ASCII whitespace is stripped; the match is ASCII
/// case-insensitive, so the value keeps its case here.
fn script_type(node: &blitz_dom::Node) -> String {
    if let Some(ty) = node.attr(LocalName::from("type")) {
        let ty = ty.trim_ascii();
        return if ty.is_empty() {
            "text/javascript".to_owned()
        } else {
            ty.to_owned()
        };
    }
    match node.attr(LocalName::from("language")).map(str::trim_ascii) {
        Some(language) if !language.is_empty() => format!("text/{language}"),
        _ => "text/javascript".to_owned(),
    }
}

/// The document's `<script>` elements a run would take, before anything is fetched: the element, its
/// log label, its source and its timing. [`prepare`] asks this to decide whether an engine is needed;
/// [`collect`] asks it again to fetch and order them.
fn plan_scripts(
    doc: &BaseDocument,
    base: Option<&url::Url>,
    policy: Option<&meow_net::ScriptPolicy>,
) -> Vec<(NodeId, String, ScriptSource, Timing)> {
    let Ok(ids) = doc.query_selector_all("script") else {
        return vec![];
    };
    let mut planned: Vec<(NodeId, String, ScriptSource, Timing)> = vec![];
    for (i, id) in ids.into_iter().enumerate() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        let Some(source) = classic_source(node) else {
            continue;
        };
        // S13: a `<script>` the document's `Content-Security-Policy` refuses is not fetched and not
        // run at all, and the page keeps going around it.
        if !policy.is_none_or(|policy| allowed_by_policy(node, &source, base, policy)) {
            continue;
        }
        let label = match &source {
            ScriptSource::Inline(_) => format!("inline #{}", i + 1),
            ScriptSource::External { src, .. } => src.clone(),
        };
        let timing = match &source {
            // An inline module is deferred, or runs as soon as it can when it is `async`.
            ScriptSource::Inline(_) if is_module(node) => {
                if node.attr(LocalName::from("async")).is_some() {
                    Timing::Async
                } else {
                    Timing::Defer
                }
            }
            ScriptSource::Inline(_) => Timing::Parser,
            ScriptSource::External { timing, .. } => *timing,
        };
        planned.push((id, label, source, timing));
    }
    planned
}

/// The `(src, integrity, on another origin)` of each external script a plan fetches, in plan order:
/// what a prefetch is matched against before its bodies are used. A module script on another origin
/// is fetched as a CORS request, so its flag says so.
fn fetch_keys(
    doc: &BaseDocument,
    base: Option<&url::Url>,
    planned: &[(NodeId, String, ScriptSource, Timing)],
) -> Vec<(String, Option<String>, bool)> {
    planned
        .iter()
        .filter_map(|(id, _, source, _)| match source {
            ScriptSource::External { src, integrity, .. }
                if module_refusal(doc, base, *id, src).is_none()
                    && data_module_src(doc, base, *id, src).is_none() =>
            {
                Some((
                    src.clone(),
                    integrity.clone(),
                    cross_origin_module(doc, base, *id, src),
                ))
            }
            _ => None,
        })
        .collect()
}

/// The URL a script's `src` names against `base`. The broken-CDN shape `/https://host/x.js`, an
/// absolute URL behind a root path, is repaired to the URL it holds, by the rule meow-net applies to
/// stylesheets, fonts and images, so a script is fetched (and judged by the page's policy) at the
/// server it names, never at the page's own host. Every other src joins as usual.
fn script_url(base: &url::Url, src: &str) -> Option<url::Url> {
    let url = base.join(src).ok()?;
    Some(meow_net::repair_root_absolute(&url).unwrap_or(url))
}

/// Why a module script's `src` may not be loaded, or `None` when it may (and for every classic
/// script): the module loader's own refusal, so a module it would not read is not fetched here. A
/// module on another origin is not refused here — its fetch is a CORS request, and that answer is
/// what decides it.
fn module_refusal(
    doc: &BaseDocument,
    base: Option<&url::Url>,
    id: NodeId,
    src: &str,
) -> Option<String> {
    if !doc.get_node(id).is_some_and(is_module) {
        return None;
    }
    let target = base.and_then(|base| script_url(base, src))?;
    modules::refusal(base, &target)
}

/// The `data:` URL a module script's `src` names, or `None` for every other script. Nothing is
/// fetched for it: its body is in the URL, decoded by the module loader's own `data:` rule (A module
/// script's data: src runs). A classic script's `data:` src is left to the fetch, which refuses it.
fn data_module_src(
    doc: &BaseDocument,
    base: Option<&url::Url>,
    id: NodeId,
    src: &str,
) -> Option<String> {
    if !doc.get_node(id).is_some_and(is_module) {
        return None;
    }
    let target = base.and_then(|base| script_url(base, src))?;
    (target.scheme() == "data").then(|| target.to_string())
}

/// Whether a module script's `src` lies on another http(s) origin: its fetch is a CORS request, and
/// only an answer that allows the page lets the module run.
fn cross_origin_module(doc: &BaseDocument, base: Option<&url::Url>, id: NodeId, src: &str) -> bool {
    doc.get_node(id).is_some_and(is_module)
        && base.is_some_and(|base| {
            script_url(base, src).is_some_and(|url| modules::cross_origin(base, &url))
        })
}

/// The document's external scripts fetching on threads of their own (F014, F019): at most
/// `SCRIPT_THREADS` at a time, and bounded in total — at most [`MAX_EXTERNAL_SCRIPTS`] fetches and
/// [`MAX_EXTERNAL_BYTES`] of bodies, and one deadline for the whole set. A worker takes no new
/// script once either is reached, or once the fetch is dropped; what is left over fails with the
/// reason named, like a failed fetch. [`collect`] waits for one it starts itself; a prefetch keeps one
/// in the engine so the page's thread is free while the bytes arrive.
struct ScriptFetch {
    keys: Vec<(String, Option<String>, bool)>,
    base: Option<url::Url>,
    shared: Arc<FetchShared>,
}

/// What the workers of a [`ScriptFetch`] fill in.
#[derive(Default)]
struct FetchSlots {
    /// One per external script, `None` until a worker fetched it.
    results: Vec<Option<Result<(String, usize), String>>>,
    /// Indices into `results`, in the order their fetches landed (`async` scripts run in it).
    landed: Vec<usize>,
    /// Workers still running.
    workers: usize,
}

struct FetchShared {
    slots: Mutex<FetchSlots>,
    ended: Condvar,
    cursor: AtomicUsize,
    bytes: AtomicUsize,
    /// The body budget the batch was started under: [`MAX_EXTERNAL_BYTES`], or the test's smaller one.
    budget: usize,
    stop: AtomicBool,
    started: Instant,
    deadline: Duration,
    /// The page's `Referrer-Policy`, which every fetch of the batch follows.
    referrer: meow_net::ReferrerPolicy,
}

/// How many external scripts are fetched at once. A burst limit, not a thread limit: one connection
/// per script makes the host throttle the whole set (bbc's CDN stalled a 50-way burst past 40 s in one
/// run of six).
const SCRIPT_THREADS: usize = 6;

impl ScriptFetch {
    /// Start fetching `keys` against `base`; `wake` is called once the last worker has ended.
    fn start(
        keys: Vec<(String, Option<String>, bool)>,
        base: Option<url::Url>,
        referrer: meow_net::ReferrerPolicy,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let workers = SCRIPT_THREADS.min(keys.len());
        let shared = Arc::new(FetchShared {
            slots: Mutex::new(FetchSlots {
                results: vec![None; keys.len()],
                landed: Vec::new(),
                workers,
            }),
            ended: Condvar::new(),
            cursor: AtomicUsize::new(0),
            bytes: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
            started: Instant::now(),
            // Read here, on the page's own thread: the workers cannot see a thread-local seam.
            budget: external_bytes_cap(),
            deadline: batch_deadline(),
            referrer,
        });
        let list = Arc::new(keys.clone());
        for _ in 0..workers {
            let (job, list, base, ping) = (
                Arc::clone(&shared),
                Arc::clone(&list),
                base.clone(),
                wake.clone(),
            );
            let worker = move || {
                job.work(&list, base.as_ref());
                job.end_worker(ping.as_ref());
            };
            // No thread to be had: one fewer worker, and `wait` fetches what is left itself.
            if thread::Builder::new()
                .name("meow-js".into())
                .spawn(worker)
                .is_err()
            {
                shared.end_worker(wake.as_ref());
            }
        }
        Self { keys, base, shared }
    }

    /// Has every worker ended? Then [`ScriptFetch::wait`] does not wait on the network (unless no
    /// worker could be started at all, when it fetches on the calling thread as before).
    fn ended(&self) -> bool {
        self.shared
            .slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .workers
            == 0
    }

    /// Wait for the workers, then fill in every script none of them took: the cap, the body budget or
    /// the deadline that stopped it, else a fetch on this thread. Answers the bodies, one per key,
    /// the keys' indices in the order their fetches landed, and the body bytes the batch spent.
    fn wait(self) -> (Vec<Result<String, String>>, Vec<usize>, usize) {
        let shared = &self.shared;
        let mut slots = shared.slots.lock().unwrap_or_else(|e| e.into_inner());
        while slots.workers > 0 {
            slots = shared.ended.wait(slots).unwrap_or_else(|e| e.into_inner());
        }
        let FetchSlots {
            results, landed, ..
        } = std::mem::take(&mut *slots);
        drop(slots);
        let bodies = results
            .into_iter()
            .zip(&self.keys)
            .enumerate()
            .map(|(at, (result, (src, integrity, cross_origin)))| {
                let result = match result {
                    Some(result) => result,
                    None => match shared.refusal(at) {
                        Some(why) => Err(why),
                        None => {
                            let result = fetch(
                                self.base.as_ref(),
                                src,
                                integrity.as_deref(),
                                *cross_origin,
                                shared.referrer,
                            );
                            if let Ok((_, size)) = &result {
                                shared.bytes.fetch_add(*size, Ordering::Relaxed);
                            }
                            result
                        }
                    },
                };
                result.map(|(text, _)| text)
            })
            .collect();
        let bytes = shared.bytes.load(Ordering::Relaxed);
        (bodies, landed, bytes)
    }
}

impl FetchShared {
    /// Why the external script at `at` may not be fetched now, if a limit says so.
    fn refusal(&self, at: usize) -> Option<String> {
        if at >= MAX_EXTERNAL_SCRIPTS {
            Some(format!(
                "too many external scripts (over {MAX_EXTERNAL_SCRIPTS})"
            ))
        } else if self.bytes.load(Ordering::Relaxed) >= self.budget {
            Some(body_budget_reason(self.budget))
        } else if self.started.elapsed() >= self.deadline {
            Some(format!(
                "script batch past its {:?} deadline",
                self.deadline
            ))
        } else {
            None
        }
    }

    /// A worker has ended (or never started): the last one wakes whoever waits for the set.
    fn end_worker(&self, wake: Option<&Arc<dyn Fn() + Send + Sync>>) {
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots.workers -= 1;
        let last = slots.workers == 0;
        drop(slots);
        if last {
            self.ended.notify_all();
            if let Some(wake) = wake {
                wake();
            }
        }
    }

    /// One worker: take the next script and fetch it until the list, a limit or a stop ends it.
    fn work(&self, list: &[(String, Option<String>, bool)], base: Option<&url::Url>) {
        loop {
            let at = self.cursor.fetch_add(1, Ordering::Relaxed);
            let Some((src, integrity, cross_origin)) = list.get(at) else {
                break;
            };
            if self.stop.load(Ordering::Relaxed) || self.refusal(at).is_some() {
                break;
            }
            let result = fetch(
                base,
                src,
                integrity.as_deref(),
                *cross_origin,
                self.referrer,
            );
            if let Ok((_, size)) = &result {
                self.bytes.fetch_add(*size, Ordering::Relaxed);
            }
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots.results[at] = Some(result);
            slots.landed.push(at);
        }
    }
}

impl Drop for ScriptFetch {
    /// A page that goes before its scripts were fetched takes no more of them: the fetches in flight
    /// end on their own timeouts, and no worker starts another.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

fn collect(
    doc: &BaseDocument,
    base: Option<&url::Url>,
    policy: Option<&meow_net::ScriptPolicy>,
    prefetched: Option<ScriptFetch>,
) -> Vec<Script> {
    let planned = plan_scripts(doc, base, policy);

    // Every external script is fetched concurrently and the results are put back in document order
    // below: execution order is the document's (which is what a classic script's order rule is
    // about), but a page with 50 script tags — `bbc.com/news` is one, 3.0 MB — otherwise spends its
    // whole load in 50 serial round-trips (F014). A prefetch of the same list is used as it stands;
    // one for another list (the tree changed since) is dropped, which stops its workers.
    let keys = fetch_keys(doc, base, &planned);
    let mut fetched: Vec<Option<Result<String, String>>> = planned.iter().map(|_| None).collect();
    // Each external script's place in `planned`, by its place among the external scripts.
    let mut places: Vec<usize> = Vec::new();
    // A `data:` module script's body is decoded after the fetches, so it spends what is left of the
    // same `MAX_EXTERNAL_BYTES` budget the fetched bodies spent (A module script's data: src runs).
    let mut data_scripts = 0usize;
    let mut data_urls: Vec<(usize, String)> = Vec::new();
    for (index, (id, _, source, _)) in planned.iter().enumerate() {
        if let ScriptSource::External { src, .. } = source {
            if let Some(url) = data_module_src(doc, base, *id, src) {
                data_scripts += 1;
                if keys.len() + data_scripts > MAX_EXTERNAL_SCRIPTS {
                    fetched[index] = Some(Err(format!(
                        "too many external scripts (over {MAX_EXTERNAL_SCRIPTS})"
                    )));
                } else {
                    data_urls.push((index, url));
                }
            } else if let Some(why) = module_refusal(doc, base, *id, src) {
                fetched[index] = Some(Err(why));
            } else {
                places.push(index);
            }
        }
    }
    let mut completed = Vec::new();
    let mut spent = 0usize;
    if !keys.is_empty() {
        let job = match prefetched {
            Some(job) if job.keys == keys && job.base.as_ref() == base => job,
            _ => {
                let referrer = policy.map(|policy| policy.referrer()).unwrap_or_default();
                ScriptFetch::start(keys, base.cloned(), referrer, None)
            }
        };
        let (bodies, landed, fetched_bytes) = job.wait();
        spent = fetched_bytes;
        for (at, body) in bodies.into_iter().enumerate() {
            fetched[places[at]] = Some(body);
        }
        completed = landed.into_iter().map(|at| places[at]).collect();
    }
    let budget = external_bytes_cap();
    for (index, url) in data_urls {
        fetched[index] = Some(modules::data_script(&url).and_then(|(text, bytes)| {
            spent += bytes;
            if spent > budget {
                Err(body_budget_reason(budget))
            } else {
                Ok(text)
            }
        }));
    }
    // Execution order: the parser's own scripts first and in document order; then `async` scripts in
    // the order their fetches landed (they hold nothing up, so document order is not theirs); then
    // `defer` scripts in document order, after every parser script. `async` and `defer` on an inline
    // script were never read, so those scripts are in the first group like any other inline one.
    let mut order: Vec<usize> = Vec::with_capacity(planned.len());
    let mut taken = vec![false; planned.len()];
    for (index, (_, _, _, timing)) in planned.iter().enumerate() {
        if *timing == Timing::Parser {
            order.push(index);
            taken[index] = true;
        }
    }
    for index in completed {
        if planned[index].3 == Timing::Async && !taken[index] {
            order.push(index);
            taken[index] = true;
        }
    }
    for (index, (_, _, _, timing)) in planned.iter().enumerate() {
        if *timing == Timing::Async && !taken[index] {
            order.push(index);
            taken[index] = true;
        }
    }
    for (index, (_, _, _, timing)) in planned.iter().enumerate() {
        if *timing == Timing::Defer {
            order.push(index);
            taken[index] = true;
        }
    }
    debug_assert_eq!(order.len(), planned.len(), "a script fell out of the order");

    let mut planned: Vec<Option<(NodeId, String, ScriptSource, bool)>> = planned
        .into_iter()
        .map(|(id, label, source, timing)| Some((id, label, source, timing == Timing::Defer)))
        .collect();
    let mut scripts = Vec::with_capacity(order.len());
    for index in order {
        let (id, label, source, deferred) =
            planned[index].take().expect("a script was ordered twice");
        let external = matches!(source, ScriptSource::External { .. });
        let module = doc
            .get_node(id)
            .is_some_and(is_module)
            .then(|| match &source {
                ScriptSource::External { src, .. } => base
                    .and_then(|base| script_url(base, src))
                    .map_or_else(|| src.clone(), |url| url.to_string()),
                ScriptSource::Inline(_) => {
                    let mut page = base.cloned().unwrap_or_else(|| {
                        url::Url::parse("about:blank").expect("about:blank parses")
                    });
                    page.set_fragment(Some(&format!("inline-module-{index}")));
                    page.to_string()
                }
            });
        scripts.push(Script {
            id,
            label,
            source: match source {
                ScriptSource::Inline(text) => Ok(text),
                ScriptSource::External { .. } => fetched[index]
                    .take()
                    .unwrap_or_else(|| Err("script was not fetched".into())),
            },
            external,
            deferred,
            module,
        });
    }
    scripts
}

/// Whether a `<script>` may run under `policy` (S13): an inline one needs `'unsafe-inline'` or its own
/// `nonce`, an external one needs a source that matches the URL its `src` resolves to. A `src` that
/// does not resolve at all is left to the loader's own error, which is what reported it before there
/// was a policy to ask.
fn allowed_by_policy(
    node: &blitz_dom::Node,
    source: &ScriptSource,
    base: Option<&url::Url>,
    policy: &meow_net::ScriptPolicy,
) -> bool {
    match source {
        ScriptSource::Inline(text) => {
            policy.allows_inline_script(text, node.attr(LocalName::from("nonce")))
        }
        ScriptSource::External { src, .. } => {
            match (base, base.and_then(|base| script_url(base, src))) {
                (Some(base), Some(url)) => policy.allows_external(
                    base.as_str(),
                    url.as_str(),
                    node.attr(LocalName::from("nonce")),
                ),
                _ => true,
            }
        }
    }
}

/// A script's text through meow-net (same body cap), and the size of the body it came from: the page's
/// budget counts the bytes fetched, not the characters they decoded to (D175). A local file is only
/// readable from a local page. A module script on another origin (`cross_origin`) is a CORS request,
/// which runs only on an answer that allows this page and carries no cookie. The `integrity` the
/// element asked for is judged on the bytes the fetch returned, before they are decoded (S-sri).
fn fetch(
    base: Option<&url::Url>,
    src: &str,
    integrity: Option<&str>,
    cross_origin: bool,
    referrer: meow_net::ReferrerPolicy,
) -> Result<(String, usize), String> {
    let base = base.ok_or("no base url")?;
    let url = base.join(src).map_err(|e| e.to_string())?;
    let url = meow_net::repair_root_absolute(&url).unwrap_or(url);
    // A module on another origin is a CORS request: only an answer that allows this page is a
    // module, and that answer is the shared check page's `fetch()` makes.
    let bytes = if cross_origin {
        modules::fetch_cors_bytes(base, &url, meow_net::MAX_BODY_BYTES, referrer)?
    } else {
        match url.scheme() {
            "http" | "https" => {
                meow_net::fetch_for_with_referrer(base.as_str(), url.as_str(), referrer)
            }
            "file" if base.scheme() == "file" => {
                let path = url
                    .to_file_path()
                    .map_err(|()| "bad file url".to_string())?;
                meow_net::read_file(&path.to_string_lossy())
            }
            s => return Err(format!("{s} scripts are not loaded from this page")),
        }
        .map_err(|e| e.to_string())?
    };
    if let Some(why) = integrity_refusal(&bytes, integrity) {
        return Err(why);
    }
    Ok((meow_net::decode(&bytes, None).0, bytes.len()))
}

/// Subresource integrity (S-sri): `None` when the script may run, `Some(why)` when it may not.
///
/// The attribute is a list of `<algorithm>-<base64 digest>` tokens. A token whose algorithm this build
/// cannot compute is skipped, not matched; a token whose digest is not base64 is the same. The script
/// runs when one of the tokens that *can* be computed matches the bytes — any one of them, in any
/// order, and an unknown algorithm beside a usable one changes nothing (the spec's rule) — and is
/// refused when the attribute names at least one algorithm this build can compute and none matched.
/// An attribute with no usable token at all (absent, empty, all unknown) is not metadata, and the
/// script runs as it did before: this check only ever refuses, it never invents a requirement.
///
/// The digest is the SHA-2 the TLS stack already carries (rustls' provider); no second hash is brought in.
fn integrity_refusal(bytes: &[u8], integrity: Option<&str>) -> Option<String> {
    use aws_lc_rs::digest::{SHA256, SHA384, SHA512, digest};

    // Only the strongest algorithm the attribute names is compared (SRI 3.3.3): a SHA-256 that matches
    // must not stand in for a SHA-512 that does not, or a page pinning both digests is held to the one
    // an attacker can forge. A token may carry options after `?` and its digest may be base64url or
    // unpadded — both spellings are read, so a right digest is never refused for how it was written.
    let mut strongest = 0u16;
    let mut tokens: Vec<(u16, &str)> = Vec::new();
    for token in integrity.unwrap_or("").split_ascii_whitespace() {
        let Some((algorithm, given)) = token.split_once('-') else {
            continue;
        };
        let size = match algorithm.to_ascii_lowercase().as_str() {
            "sha256" => 256,
            "sha384" => 384,
            "sha512" => 512,
            _ => continue,
        };
        let given = given.split('?').next().unwrap_or("");
        tokens.push((size, given));
        strongest = strongest.max(size);
    }
    let algorithm = match strongest {
        0 => return None,
        256 => &SHA256,
        384 => &SHA384,
        _ => &SHA512,
    };
    let actual = digest(algorithm, bytes);
    for (size, given) in &tokens {
        if *size == strongest && decode_digest(given).is_some_and(|given| given == actual.as_ref())
        {
            return None;
        }
    }
    Some(format!(
        "the script's bytes do not match its integrity attribute ({})",
        integrity.unwrap_or("").trim()
    ))
}

/// The bytes a token's digest spells, in any of the spellings a generator emits: standard or URL-safe
/// base64, padded or not.
fn decode_digest(given: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD]
        .into_iter()
        .find_map(|engine| engine.decode(given).ok())
}

/// True when an element carries an inline `on...=` handler, so a page without `<script>` still gets an engine.
fn has_inline_handlers(doc: &BaseDocument) -> bool {
    doc.query_selector(
        "[onclick],[ondblclick],[onmousedown],[onmouseup],[onkeydown],[onkeyup],[oninput],[onchange],[onsubmit],[onload],[onfocus],[onblur]",
    )
    .is_ok_and(|r| r.is_some())
}

thread_local! {
    /// Set by the `navigate` native just before it hands a request to Blitz's navigation provider,
    /// and taken by the embedder. A page's `location.href = …` and the user's click on a link arrive
    /// at that provider as the same request, and this mark is the only thing that tells them apart
    /// (S11: a script may not start a download). Thread-local because the thread that runs the page
    /// is the thread that follows its request.
    static SCRIPT_NAVIGATION: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// Set with [`SCRIPT_NAVIGATION`] when the request is a `location.replace`: it takes the current
    /// history entry's place instead of adding one. Taken by the same provider call, so it cannot be
    /// inherited by the next navigation.
    static SCRIPT_REPLACE: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// Set with [`SCRIPT_NAVIGATION`] when the request is a `location.hash = …` assignment: a
    /// same-document fragment move, which never loads, whatever URL it names. Taken by the same
    /// provider call as the other two marks, so it cannot be inherited by the next navigation.
    static SCRIPT_FRAGMENT: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// Set with [`SCRIPT_NAVIGATION`] when the request is a `window.open` to a new tab. Taken by the
    /// same provider call as the other marks, so it cannot be inherited by the next navigation.
    static SCRIPT_NEW_TAB: Cell<bool> = const { Cell::new(false) };
    /// Whether the user's own click or key press is being dispatched to the page right now, and no
    /// `window.open` has used it yet.
    static USER_ACTIVATION: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// The `<script>` whose code is running, for `document.currentScript` (D78); `None` in an inline
    /// handler or a timer, which is what a browser reports.
    static CURRENT_SCRIPT: Cell<Option<NodeId>> = const { Cell::new(None) };
}

/// Takes the "a script asked for this navigation" mark: `true` once, for the navigation a page's
/// `location.href = …`, `location.assign()` or `navigate()` requested on this thread, and `false`
/// after that — or when the last navigation on this thread was not a script's.
pub fn take_script_navigation() -> bool {
    SCRIPT_NAVIGATION.with(Cell::take)
}

/// Takes the "this navigation is a `location.replace`" mark: `true` once, for the same request
/// [`take_script_navigation`] answers for, so the entry it loads in place is the one both marks
/// describe. `false` after that, or when the last navigation was not a script's replace.
pub fn take_script_replace() -> bool {
    SCRIPT_REPLACE.with(Cell::take)
}

/// Takes the "this navigation is a `location.hash = …` fragment move" mark: `true` once, for the
/// same request [`take_script_navigation`] answers for. `false` after that, or when the last
/// navigation was not a fragment assignment.
pub fn take_script_fragment() -> bool {
    SCRIPT_FRAGMENT.with(Cell::take)
}

/// Takes the "this navigation is a `window.open` to a new tab" mark: `true` once, for the same
/// request [`take_script_navigation`] answers for. `false` after that, or when the last navigation
/// was not a script's new-tab open.
pub fn take_script_new_tab() -> bool {
    SCRIPT_NEW_TAB.with(Cell::take)
}

/// Marks the next navigation on this thread as the page's own (S11). The shell calls it before it
/// plays a script's `el.click()`: a navigation that click causes was started by the script, so it
/// may not save a download.
pub fn mark_script_navigation() {
    SCRIPT_NAVIGATION.with(|flag| flag.set(true));
}

/// Run every classic `<script>` of `doc` in document order against a fresh engine, then fire
/// `DOMContentLoaded` and `load`. Errors are printed to stderr and returned (one
/// `meow-js: <file/inline #n>:<line>: <message>` each); the page still shows. The engine is returned so
/// the caller can keep feeding it events and timers (`None`: the page has no script and no inline handler).
pub fn start(doc: &mut BaseDocument, base: Option<&str>) -> (Option<Js>, Vec<String>) {
    start_with_policy(doc, base, None)
}

/// [`start`] with the document's `Content-Security-Policy` (S13). A `<script>` the policy refuses is
/// not fetched and not run, and neither is one the page adds later; every script the policy allows
/// behaves exactly as it did before there was one.
pub fn start_with_policy(
    doc: &mut BaseDocument,
    base: Option<&str>,
    policy: Option<&meow_net::ScriptPolicy>,
) -> (Option<Js>, Vec<String>) {
    start_with_policy_and_name(
        doc,
        base,
        policy,
        Rc::new(WindowName::default()),
        "",
        "UTF-8",
        "text/html",
        "",
    )
}

/// [`start_with_policy`]'s first half, without the scripts: the runtime, the prelude, the natives
/// and the inline-handler scan, on the document's own `base` and policy. `window_name` is the
/// browsing context's cell (the shell hands the same one to every document in a tab); `referrer`,
/// `charset`, `content_type` and `last_modified` are the response's own answers. The window name is
/// cut to [`MAX_WINDOW_NAME_BYTES`] before any script reads it.
///
/// `None` when the page has nothing to run (no classic `<script>` the policy allows and no inline
/// `on...=` handler) or when the engine cannot start, whose error is printed. The script and page
/// budgets start here, where the engine is made: [`Js::run_scripts`] is held to what is left of
/// them, never to a fresh burst.
#[allow(clippy::too_many_arguments)]
pub fn prepare(
    doc: &BaseDocument,
    base: Option<&str>,
    policy: Option<&meow_net::ScriptPolicy>,
    window_name: Rc<WindowName>,
    referrer: &str,
    charset: &str,
    content_type: &str,
    last_modified: &str,
) -> Option<Js> {
    let initial = truncate_window_name(&window_name.name.borrow()).to_owned();
    *window_name.name.borrow_mut() = initial;
    // The address the document was loaded from, which `getHref` reports and the origin checks use:
    // blitz's own document URL moves under a same-origin `<base href>`, so the bindings get this one.
    // `document.URL` starts here and follows a same-document history entry once one moved it.
    let loaded = base.and_then(|base| url::Url::parse(base).ok());
    // A document's name belongs to its schemeful site: a navigation to another one starts the name
    // over, so a value one site leaves is not read by the next (Firefox and Safari do the same), while
    // a navigation within the schemeful site keeps it. The scheme is part of it, so the http page of a
    // host cannot read the name its https page wrote. A `file:` or `data:` document has an opaque
    // origin and is no site at all, so it starts empty and leaves nothing for whatever comes next. A
    // document with no address of its own — or one whose address does not parse — leaves it as it was.
    if let Some(url) = loaded.as_ref() {
        let site = url
            .origin()
            .is_tuple()
            .then(|| (url.scheme().to_owned(), meow_net::site_of(url.as_str())));
        let mut stored = window_name.site.borrow_mut();
        if site.is_none() || *stored != site {
            window_name.name.borrow_mut().clear();
        }
        *stored = site;
    }
    if plan_scripts(doc, loaded.as_ref(), policy).is_empty()
        && !has_inline_handlers(doc)
        && !doc.query_selector_all("script").is_ok_and(|ids| {
            ids.into_iter()
                .any(|id| doc.get_node(id).is_some_and(is_import_map))
        })
    {
        return None;
    }
    // The bindings need the document for as long as the engine lives, and a `&mut` cannot be 'static, so it
    // is moved into an Rc and swapped in and out (`Js::enter`). The placeholder is made once per thread,
    // not once per page: BaseDocument::new scans the system fonts.
    let shared = PLACEHOLDER.with(Rc::clone);
    // A page built with no usable address of its own has no store to persist to (01-opaque-document-store).
    let persistent = loaded.is_some();
    match Js::named(
        shared,
        persistent,
        window_name,
        Rc::new(referrer.to_owned()),
        Rc::new(charset.to_owned()),
        Rc::new(content_type.to_owned()),
        Rc::new(last_modified.to_owned()),
        loaded,
        !policy.cloned().unwrap_or_default().allows_eval(),
    ) {
        Err(e) => {
            to_stderr(&format!("meow-js: cannot start: {e}"));
            None
        }
        Ok(mut js) => {
            // S13: the engine keeps the document's policy, so a script the page adds later gets the
            // same answer the parsed ones got.
            js.set_script_policy(policy.cloned().unwrap_or_default());
            // F019 step 5: the engine exists and its scripts have not run yet.
            js.ready.set(ReadyState::Loading);
            Some(js)
        }
    }
}

/// [`prepare`], then every classic `<script>` of `doc` in document order and the `DOMContentLoaded`
/// and `load` events, on that one engine. Errors are printed to stderr and returned (one
/// `meow-js: <file/inline #n>:<line>: <message>` each); the page still shows. The engine is returned
/// so the caller can keep feeding it events and timers (`None`: the page has no script and no inline
/// handler).
#[allow(clippy::too_many_arguments)]
pub fn start_with_policy_and_name(
    doc: &mut BaseDocument,
    base: Option<&str>,
    policy: Option<&meow_net::ScriptPolicy>,
    window_name: Rc<WindowName>,
    referrer: &str,
    charset: &str,
    content_type: &str,
    last_modified: &str,
) -> (Option<Js>, Vec<String>) {
    let Some(mut js) = prepare(
        doc,
        base,
        policy,
        window_name,
        referrer,
        charset,
        content_type,
        last_modified,
    ) else {
        return (None, vec![]);
    };
    let errors = js.run_scripts(doc);
    for e in &errors {
        to_stderr(e);
    }
    (Some(js), errors)
}

impl Js {
    /// Start fetching `doc`'s external scripts on threads of their own and return at once, so the
    /// page's thread stays free while the bytes arrive; `wake` is called once every fetch has ended.
    /// [`Js::run_scripts`] then runs the bodies fetched here (waiting for any still in flight) rather
    /// than fetching again, as long as the page's scripts are still the ones planned now. The same
    /// limits apply as to a fetch the run starts itself. A page with no external script starts
    /// nothing and never calls `wake`; a second call while one is running does nothing.
    pub fn prefetch_scripts(
        &mut self,
        doc: &BaseDocument,
        wake: impl Fn() + Send + Sync + 'static,
    ) {
        // A run under way already took its scripts' bodies; a second fetch would be wasted bytes.
        if self.prefetch.is_some() || self.scripts_running() {
            return;
        }
        let planned = plan_scripts(doc, self.base.as_ref(), Some(&*self.policy.borrow()));
        let keys = fetch_keys(doc, self.base.as_ref(), &planned);
        if !keys.is_empty() {
            self.prefetch = Some(ScriptFetch::start(
                keys,
                self.base.clone(),
                self.policy.borrow().referrer(),
                Some(Arc::new(wake)),
            ));
        }
    }

    /// Would [`Js::run_scripts`] start without waiting on the network: no prefetch is running? True
    /// before any prefetch, and for a page with no external script.
    pub fn scripts_fetched(&self) -> bool {
        self.prefetch.as_ref().is_none_or(ScriptFetch::ended)
    }

    /// Run every classic `<script>` of `doc` in document order, then fire `DOMContentLoaded` and
    /// `load`, in one call: [`Js::begin_scripts`] and one unlimited [`Js::run_script_slice`]. The
    /// page's script and page budgets were started by [`prepare`], so each script gets what is left of
    /// them. Errors are returned (one line each) and are the caller's to log.
    pub fn run_scripts(&mut self, doc: &mut BaseDocument) -> Vec<String> {
        self.begin_scripts(doc);
        let (_, errors) = self.run_script_slice(doc, Duration::MAX);
        errors
    }

    /// Collect the document's parser-ordered scripts and put the document in `"loading"`, without
    /// running any: [`Js::run_script_slice`] runs them (Heavy pages run their scripts in slices). The
    /// module scripts' static imports are fetched here, ahead and several at once, as before. This is
    /// the one start of a document's run; a second call while one is under way does nothing.
    pub fn begin_scripts(&mut self, doc: &mut BaseDocument) {
        if self.scripts_running() {
            return;
        }
        // F019 step 5: the page's scripts run while the document is loading — `prepare` already set
        // that, and a bare engine (`Js::new`) starts complete until its scripts run. This is the one
        // start for a document: `PageDoc::run_scripts` takes `scripts_due` once, and a second start on
        // a live engine would move the state back after `load`.
        self.ready.set(ReadyState::Loading);
        let scripts = collect(
            doc,
            self.base.as_ref(),
            Some(&*self.policy.borrow()),
            self.prefetch.take(),
        );
        if let Ok(ids) = doc.query_selector_all("script") {
            let module_ids: HashSet<_> = scripts
                .iter()
                .filter(|script| script.module.is_some())
                .map(|script| script.id)
                .collect();
            let mut after_module = false;
            for id in ids {
                after_module |= module_ids.contains(&id);
                if let Some(node) = doc.get_node(id).filter(|node| is_import_map(node)) {
                    self.read_import_map(node, doc.url(), after_module);
                }
            }
        }
        // The module scripts' static imports, fetched ahead and several at once before any of them
        // is linked.
        let roots: Vec<(String, String)> = scripts
            .iter()
            .filter_map(|s| Some((s.module.clone()?, s.source.as_ref().ok()?.clone())))
            .collect();
        if !roots.is_empty() {
            // On the page's thread, so held to the page's budget rather than the network batch's
            // (shortcut: the window waits up to PAGE_BUDGET here; move this prefetch off the window
            // thread as the classic scripts' is, `prefetch_scripts`, when that wait shows on real
            // sites). An import still out at the deadline is fetched by the loader, within the
            // budget of the script that asks for it.
            let deadline = Instant::now() + batch_deadline().min(PAGE_BUDGET);
            modules::prefetch(&self.modules, &roots, deadline);
        }
        self.load_spent.set(Duration::ZERO);
        *self.script_queue.borrow_mut() = Some(scripts.into());
    }

    /// Whether a run [`Js::begin_scripts`] started still has scripts, or the `DOMContentLoaded` and
    /// `load` events, to go.
    pub fn scripts_running(&self) -> bool {
        self.script_queue.borrow().is_some()
    }

    /// Run the next of the document's scripts, in document order, until `slice` has passed: at least
    /// one script runs, and a script is never cut for the slice (its own budget still is). When the
    /// last one has run, `DOMContentLoaded` and `load` fire in this same call and the run is over.
    /// Finite slices share [`LOAD_BUDGET`], including those events. The one-call path
    /// (`Duration::MAX`) uses the page budget.
    /// Returns whether it is over, and the errors of the scripts this call ran. With no run under way
    /// it does nothing and answers `true`.
    pub fn run_script_slice(
        &mut self,
        doc: &mut BaseDocument,
        slice: Duration,
    ) -> (bool, Vec<String>) {
        if !self.scripts_running() {
            return (true, Vec::new());
        }
        self.in_load_slice.set(slice != Duration::MAX);
        let _slice = LoadSlice(Rc::clone(&self.in_load_slice));
        let started = Instant::now();
        let mut errors = vec![];
        let done = self.enter(doc, |_| {
            loop {
                let next = self
                    .script_queue
                    .borrow_mut()
                    .as_mut()
                    .and_then(VecDeque::pop_front);
                let Some(s) = next else { break };
                // A deferred script runs once the parser is done, when HTML has the document
                // `"interactive"` — before `DOMContentLoaded`; the parser's own and `async` scripts
                // still read `"loading"`.
                if s.deferred {
                    self.ready.set(ReadyState::Interactive);
                }
                CURRENT_SCRIPT.with(|c| c.set(Some(s.id)));
                let (r, refused) = match s.source {
                    Ok(src) => match &s.module {
                        Some(name) => (self.eval_module(name, &s.label, &src), false),
                        None => (self.eval_script(&s.label, &src, s.external), false),
                    },
                    Err(e) => (Err(format!("meow-js: {}:0: {e}", s.label)), true),
                };
                // S-sri: a script the loader would not run — a digest that does not match, a fetch
                // that failed — fires `error` on its element, as the added-script path already does.
                // The page goes on: the next script runs either way.
                if refused {
                    self.fire("error", false, &[s.id], &[]);
                }
                CURRENT_SCRIPT.with(|c| c.set(None));
                if let Some(e) = r.err() {
                    push_error(&mut errors, e);
                }
                self.run_added();
                if started.elapsed() >= slice {
                    break;
                }
            }
            let empty = self
                .script_queue
                .borrow()
                .as_ref()
                .is_none_or(VecDeque::is_empty);
            if empty {
                // The run is over before the events fire, so a tick a listener's work leads to is
                // not held back for a run that has nothing left.
                *self.script_queue.borrow_mut() = None;
                self.lifecycle("DOMContentLoaded");
                self.run_added();
                self.lifecycle("load");
                self.run_added();
            }
            empty
        });
        for e in self.take_errors() {
            push_error(&mut errors, e);
        }
        (done, errors)
    }
}

/// [`start`] for callers that only want the scripts' effect on the document (the engine is dropped).
pub fn run_document_scripts(doc: &mut BaseDocument, base: Option<&str>) -> Vec<String> {
    start(doc, base).1
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use blitz_html::HtmlDocument;

    use super::{
        DOM_NODES, DOM_TEXT_BYTES, DomBudget, Js, MAX_LOG_BYTES, MAX_STRING_BYTES, PAGE_BUDGET,
        PLACEHOLDER, SCRIPT_BUDGET, console_line, cut_log, due_offset, keep_store_if_unchanged,
        log_text, page_ms, sanitize, start, store_read_unchanged, tmp_path, write_line,
    };

    #[test]
    fn a_replacement_store_prevents_the_pending_aside() {
        let dir = crate::test_common::TmpDir::new("meow-aside-replaced");
        let path = dir.join("store.json");
        let broken = b"https://a.example\n{broken";
        std::fs::write(&path, broken).unwrap();
        let snapshot = std::fs::read(&path).unwrap();
        let replacement = b"https://a.example\n{\"k\":\"v\"}";
        std::fs::write(&path, replacement).unwrap();

        let err = keep_store_if_unchanged(&path, &snapshot).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
        assert_eq!(std::fs::read(&path).unwrap().as_slice(), replacement);
        assert!(!dir.join("store.json.aside").exists());
    }

    #[test]
    fn an_unparseable_store_is_kept_only_while_it_is_still_the_one_that_was_read() {
        // 65be427 after-promotion 2: another tab of this origin can save a good file between this page's
        // read and the aside that read asked for. Moving that file aside would hide a valid store, so the
        // aside happens only when the file is still exactly what the page could not parse.
        let dir = crate::test_common::TmpDir::new("meow-aside");
        let origin = "https://a.example";
        let path = dir.join("store.json");
        std::fs::write(&path, format!("{origin}\n{{not json")).unwrap();
        assert!(
            store_read_unchanged(&path, origin, "{not json"),
            "the file the page read is the one to keep"
        );
        // Another tab saved a valid store meanwhile: not ours to move.
        std::fs::write(&path, format!("{origin}\n{{\"k\":\"v\"}}")).unwrap();
        assert!(!store_read_unchanged(&path, origin, "{not json"));
        // A planted file belonging to another origin is not moved either.
        std::fs::write(&path, "https://other.example\n{not json").unwrap();
        assert!(!store_read_unchanged(&path, origin, "{not json"));
        // And a file that is gone is nothing to keep.
        std::fs::remove_file(&path).unwrap();
        assert!(!store_read_unchanged(&path, origin, "{not json"));
    }

    #[test]
    fn console_output_prints_no_raw_escape_byte() {
        // The exact text the console native writes for a page's
        // `console.log("\x1b]52;c;cHduZWQ=\x07")`: the OSC 52 clipboard payload must reach stderr only
        // as visible text, so the printed bytes carry no raw ESC (or BEL).
        let mut out = Vec::new();
        write_line(&mut out, &console_line("log", "\x1b]52;c;cHduZWQ=\x07")).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(
            !text.as_bytes().contains(&0x1b),
            "raw ESC printed: {text:?}"
        );
        assert!(
            !text.as_bytes().contains(&0x07),
            "raw BEL printed: {text:?}"
        );
        assert!(text.contains("\\u{1b}]52;c;cHduZWQ=\\u{7}"), "{text:?}");
        assert!(text.starts_with("meow-js console: log: "), "{text:?}");
    }

    #[test]
    fn base64_encode_matches_the_rfc_4648_vectors() {
        for (input, want) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(super::base64_encode(input.as_bytes()), want, "{input:?}");
        }
        assert_eq!(super::base64_encode(&[0, 200, 255]), "AMj/");
    }

    #[test]
    fn log_text_matches_escaping_the_whole_line_then_cutting() {
        let long = "y".repeat(MAX_LOG_BYTES * 3);
        let mut cases = vec![
            String::new(),
            "short\u{1b}[2J".to_owned(),
            "a".repeat(MAX_LOG_BYTES),
            "a".repeat(MAX_LOG_BYTES + 1),
            long.clone(),
        ];
        // An escape, a multi-byte character and a bidi override on each side of the cut.
        for at in [
            MAX_LOG_BYTES - 20,
            MAX_LOG_BYTES - 1,
            MAX_LOG_BYTES,
            MAX_LOG_BYTES + 1,
        ] {
            for mark in ["\u{1b}", "é", "\u{202e}", "\u{7}\u{7}"] {
                let mut s = long.clone();
                s.replace_range(at..at + 1, mark);
                cases.push(s);
            }
        }
        for s in &cases {
            assert_eq!(log_text(s), cut_log(&sanitize(s)), "{} bytes", s.len());
        }
    }

    #[test]
    fn sanitize_keeps_newline_and_tab_and_escapes_the_rest() {
        assert_eq!(sanitize("a\nb\tc"), "a\nb\tc");
        assert_eq!(
            sanitize("x\u{1b}]8;;http://e\u{7}y"),
            "x\\u{1b}]8;;http://e\\u{7}y"
        );
        assert_eq!(sanitize("plain"), "plain");
        // A cursor move from a page's console output survives only as printout.
        assert_eq!(sanitize("\u{1b}[2J"), "\\u{1b}[2J");
    }

    #[test]
    fn sanitize_escapes_bidi_controls() {
        // Full review, meow-js low 5: an embedding, override or isolate reorders the rest of the line.
        assert_eq!(
            sanitize("a\u{202e}cod.exe\u{202c}b"),
            "a\\u{202e}cod.exe\\u{202c}b"
        );
        for c in ('\u{202a}'..='\u{202e}').chain('\u{2066}'..='\u{2069}') {
            let out = sanitize(&format!("x{c}y")).into_owned();
            assert!(!out.contains(c), "{c:?} survived: {out:?}");
        }
        // Text that is only right-to-left, with no control in it, is left alone.
        assert_eq!(sanitize("שלום"), "שלום");
    }

    #[test]
    fn the_dom_budget_caps_text_nodes_and_one_input() {
        let rt = rquickjs::Runtime::new().expect("runtime");
        let ctx = rquickjs::Context::full(&rt).expect("context");
        ctx.with(|ctx| {
            let mut b = DomBudget::default();
            assert!(b.text(&ctx, DOM_TEXT_BYTES).is_ok());
            assert!(b.text(&ctx, 1).is_err(), "text past the budget throws");

            let mut b = DomBudget::default();
            assert!(b.nodes(&ctx, DOM_NODES).is_ok());
            assert!(b.nodes(&ctx, 1).is_err(), "nodes past the budget throw");

            // S8: a charge that goes over (nodes `setHtml` already added) is recorded before the
            // throw, so the budget stays exhausted instead of letting the next call do the same.
            let mut b = DomBudget::default();
            assert!(b.nodes(&ctx, DOM_NODES + 5).is_err());
            assert!(
                b.nodes(&ctx, 1).is_err(),
                "an over-budget charge is not forgotten"
            );

            let mut b = DomBudget::default();
            assert!(b.capped_text(&ctx, MAX_STRING_BYTES).is_ok());
            assert!(
                b.capped_text(&ctx, MAX_STRING_BYTES + 1).is_err(),
                "one input past 1 MiB throws (J2)"
            );
            assert_eq!(
                b.bytes, MAX_STRING_BYTES,
                "the refused input was not charged"
            );
        });
    }

    #[test]
    fn script_pages_reuse_the_placeholder_document() {
        // BaseDocument::new scans the fonts, so a page must not build its own placeholder.
        let mut a = HtmlDocument::from_html("<script>1</script>", Default::default()).into_inner();
        let (ja, _) = start(&mut a, None);
        let mut b = HtmlDocument::from_html("<script>2</script>", Default::default()).into_inner();
        let (jb, _) = start(&mut b, None);
        let (Some(ja), Some(jb)) = (ja, jb) else {
            panic!("both pages have a script");
        };
        let id = ja.shared.borrow().id();
        assert_eq!(id, jb.shared.borrow().id());
        assert_ne!(id, a.id());
        assert_ne!(id, b.id());
    }

    #[test]
    fn a_callback_budget_never_passes_what_is_left_of_the_page_budget() {
        let js = Js::new(PLACEHOLDER.with(|d| d.clone()), true).expect("engine");
        js.spent.set(PAGE_BUDGET);
        js.reset_budget();
        assert_eq!(js.deadline.get(), js.page_deadline.get());
        assert!(PAGE_BUDGET > SCRIPT_BUDGET);
    }

    #[test]
    fn idle_time_gives_a_spent_page_budget_back() {
        // FR4: a page that used its whole budget answers again after sitting idle, instead of never.
        let js = Js::new(PLACEHOLDER.with(|d| d.clone()), true).expect("engine");
        js.spent.set(PAGE_BUDGET);
        js.reset_budget();
        assert!(
            js.page_deadline.get() < Instant::now() + Duration::from_millis(100),
            "an exhausted page has almost nothing left"
        );
        js.spent.set(PAGE_BUDGET);
        js.last.set(Instant::now() - Duration::from_secs(20));
        js.reset_budget();
        assert!(
            js.page_deadline.get() > Instant::now() + Duration::from_secs(4),
            "twenty idle seconds earn the whole budget back"
        );
    }

    #[test]
    fn an_idle_half_second_earns_an_eighth_of_a_second_of_js() {
        // The rate the refill tests shorten the clock for, pinned for the shell's own: a real idle half
        // second comes back as a quarter of itself, 125 ms, where the seam's eight-times clock would
        // read about a second. The band's width is the time between this test's two clock reads.
        let js = Js::new(PLACEHOLDER.with(|d| d.clone()), true).expect("engine");
        js.spent.set(PAGE_BUDGET);
        let before = Instant::now();
        js.last.set(before - Duration::from_millis(500));
        js.reset_budget();
        let left = js.page_deadline.get().saturating_duration_since(before);
        assert!(
            left > Duration::from_millis(100) && left < Duration::from_millis(250),
            "half an idle second left {left:?} of JS, not the quarter of a second per second a page earns"
        );
    }

    #[test]
    fn due_offsets_reject_overflow_and_nonfinite_times() {
        assert_eq!(due_offset(18_446_744_073_709_552.0), None);
        assert_eq!(due_offset(f64::INFINITY), None);
        assert_eq!(due_offset(f64::NAN), None);
        assert_eq!(due_offset(4.9), Some(Duration::from_micros(4900)));
    }

    #[test]
    fn the_temp_name_appends_tmp_instead_of_replacing_the_extension() {
        let a = tmp_path(Path::new("/d/x.example.com"));
        let b = tmp_path(Path::new("/d/x.example.tmp"));
        assert_eq!(a, Path::new("/d/x.example.com.tmp"));
        assert_ne!(a, Path::new("/d/x.example.tmp"), "another origin's file");
        assert_eq!(b, Path::new("/d/x.example.tmp.tmp"));
    }

    /// A deadline must read back at or past the due it was built from, or the timer is never due while
    /// the event loop wakes on it every turn. `ceil(m * 10)` can land one step low when `m` sits a
    /// sub-ulp above `k / 10` and the product rounds down to `k`: the nearest doubles above every tenth
    /// of a millisecond in the first second must still cover the due.
    #[test]
    fn a_deadline_reads_back_at_or_past_the_due_it_was_built_from() {
        let t0 = Instant::now();
        for k in 0..10_000u32 {
            let m = (f64::from(k) / 10.0).next_up();
            let d = due_offset(m).expect("a due a second out is a deadline");
            let reads_back = page_ms(t0, t0 + d);
            assert!(
                reads_back >= m,
                "m={m:?} reads back {reads_back:?} ({d:?}): the timer would never be due"
            );
        }
    }

    #[test]
    fn eval_is_refused_before_the_policy_is_installed() {
        // 7f60b06 review Later 1: a failed `evalPolicy` host call used to leave eval allowed
        // (fail-open). A fresh engine has not heard the page's policy yet, and the string-to-code
        // paths must refuse until it does, so an engine whose install never happens is stricter,
        // never looser.
        let js = Js::new(PLACEHOLDER.with(|d| d.clone()), true).expect("engine");
        let err = js
            .eval_script("probe", "eval('1+1')", true)
            .expect_err("eval ran before the policy was installed");
        assert!(
            err.contains("eval is refused by the page's Content-Security-Policy"),
            "{err}"
        );
    }
}
