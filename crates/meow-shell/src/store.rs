//! Bookmarks and visit history as TSV files under `$XDG_DATA_HOME/meowrust`, plus the generated
//! local pages that list them. Window-free so a test can use a temporary data home.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use meow_nav::view::{BUILT_IN_STYLE, escape};

/// The internal URL shown in the title bar for the generated bookmarks page.
pub const BOOKMARKS_URL: &str = "meow://bookmarks";
/// The internal URL shown in the title bar for the generated history page.
pub const HISTORY_URL: &str = "meow://history";
/// The internal URL shown in the title bar for the generated help page (D108).
pub const HELP_URL: &str = "meow://help";
/// The internal URL shown in the title bar for the start page a new tab or a launch without a
/// target shows.
pub const START_URL: &str = "meow://start";
/// How many visits the history page shows, newest first.
pub const HISTORY_LIMIT: usize = 500;
/// How many bookmarks the start page links, newest first.
pub const START_BOOKMARKS: usize = 8;

const BOOKMARKS_FILE: &str = "bookmarks.tsv";
/// The bookmarks file as it was before the first rewrite that would lose a line of it.
const BACKUP_FILE: &str = "bookmarks.tsv.bak";
const HISTORY_FILE: &str = "history.tsv";
/// The history file's ceiling (T7, batch 6): the address bar reads and parses it on every keystroke, and
/// a page can add a record per navigation (script and refresh chains), so past this the oldest records
/// are dropped and the file rewritten. Half a megabyte is about [`HISTORY_LIMIT`] records.
const HISTORY_MAX_BYTES: u64 = 512 << 10;

/// The bookmarks file's ceilings: Ctrl+D rewrites the file, and past either the oldest records go.
pub const BOOKMARKS_MAX: usize = 5000;
const BOOKMARKS_MAX_BYTES: usize = 1 << 20;

/// The longest URL a bookmark or history record keeps (T7). Browsers' own limits are about 2 000 to 8 000.
const RECORD_URL_MAX: usize = 4096;

/// `$XDG_DATA_HOME` (or `~/.local/share` when unset), or `None` when neither names an absolute
/// directory. A relative or empty value is ignored, as the XDG spec says (S1): never the current
/// directory, which may be a sandbox, a service's working directory, or a downloads folder.
pub fn data_home() -> Option<PathBuf> {
    data_home_from(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
}

/// An absolute directory named by `var`, else an absolute `HOME` joined with `suffix`, else `None`
/// (S1). A relative or empty value never names a directory, so nothing lands in the working directory.
/// Every writer of profile data goes through this: history, bookmarks, the session, crash reports,
/// screenshots and `localStorage`.
pub fn dir_from(var: Option<OsString>, home: Option<OsString>, suffix: &str) -> Option<PathBuf> {
    let absolute = |v: OsString| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    match var.and_then(absolute) {
        Some(dir) => Some(dir),
        None => home.and_then(absolute).map(|home| home.join(suffix)),
    }
}

/// [`dir_from`] on the process environment: the absolute directory `var` names, else an absolute
/// `HOME` joined with `suffix`.
pub fn dir_from_env(var: &str, suffix: &str) -> Option<PathBuf> {
    dir_from(std::env::var_os(var), std::env::var_os("HOME"), suffix)
}

/// Point `localStorage` at this profile's storage directory (S1): the data home's `meowrust/storage`,
/// or `None` when there is no absolute data home, which makes storage a no-op instead of a write under
/// the working directory. Called on the window thread at startup, before any document is built — a
/// page's scripts write `localStorage` while it is parsed. The same call tightens a profile written
/// before the 0600/0700 rule existed (see [`tighten_profile`]).
pub fn use_profile_storage() {
    meow_js::set_storage_dir(data_home().map(|home| home.join("meowrust/storage")));
    tighten_profile();
}

/// Keep the profile's persistent cookies across runs (Saved cookies outlive the run): the data home's
/// `meowrust/cookies` folder, or `None` when there is no absolute data home, which keeps the jar in
/// memory for this run only. Called at startup by the session's owner, before any request is made, so the
/// first page's request already carries the saved login.
pub fn use_profile_cookies() {
    meow_net::set_cookie_dir(data_home().map(|home| home.join("meowrust/cookies")));
}

/// Hand `document.cookie` the network crate's cookie jar (Script cookies use the real jar): the jar a
/// page's own requests use, so a script reads what its requests carry, less the `HttpOnly` cookies,
/// and a write is filed as that page's server would file it. Called on the window thread at startup,
/// before any document is built, beside [`use_profile_storage`].
pub fn use_cookie_jar() {
    meow_js::set_cookie_provider(Some(meow_js::CookieProvider {
        read: meow_net::document_cookie,
        write: meow_net::set_document_cookie,
    }));
}

/// Tighten what an older profile already owns (167ec67 review, after promotion 2): the 0600/0700 rule
/// only reaches files written after it landed, and history is append-only — never rewritten — so a
/// profile made before it keeps a 0644 `history.tsv` and 0755 directories, and every URL and page title
/// it already recorded stays readable by every local user. One best-effort pass at startup, over the
/// names this profile owns and nothing else: a file that is already private is not touched at all (so a
/// second run does nothing, and no mtime moves), a symlink is never chmodded through, and a path that
/// cannot be changed costs one line on stderr, never startup.
pub fn tighten_profile() {
    #[cfg(unix)]
    {
        let mut failed = 0usize;
        if let Some(data) = data_home().map(|home| home.join("meowrust")) {
            let state =
                dir_from_env("XDG_STATE_HOME", ".local/state").map(|dir| dir.join("meowrust"));
            tighten_roots(&data, state.as_deref(), &mut failed);
        }
        if failed > 0 {
            eprintln!("meow-shell: could not tighten {failed} profile path(s)");
        }
    }
}

/// [`tighten_profile`]'s work, on the two roots as arguments so a test can plant a profile of its own.
#[cfg(unix)]
fn tighten_roots(data: &Path, state: Option<&Path>, failed: &mut usize) {
    let storage = data.join("storage");
    let mut dirs = vec![data.to_path_buf(), storage.clone()];
    if let Some(state) = state {
        dirs.push(state.to_path_buf());
        dirs.push(state.join("crashes"));
    }
    for dir in &dirs {
        tighten_dir(dir, failed);
    }
    for file in [HISTORY_FILE, BOOKMARKS_FILE, crate::session::SESSION_FILE] {
        tighten_file(&data.join(file), failed);
    }
    // The session's kept copies (`session.unclean`, `session.unclean-1`, …), the temp files the atomic
    // writers rename from (`history.tsv.tmp`, …) and the localStorage stores with their own derivatives
    // are the only other names the profile owns; anything else in those directories is left alone. A
    // store's kept copies (`.json.aside`, `.json.aside-N`, for a store that failed to parse) and its
    // temp (`.json.tmp`) hold the same page data as the store itself — an older build left them 0644
    // while the store beside them was tightened (5c1b04f review 1).
    tighten_files_in(data, failed, |name| {
        name.starts_with("session.unclean") || name.ends_with(".tmp")
    });
    tighten_files_in(&storage, failed, |name| {
        name.ends_with(".json") || name.contains(".json.aside") || name.ends_with(".tmp")
    });
    if let Some(state) = state {
        tighten_files_in(&state.join("crashes"), failed, |name| {
            name.ends_with(".txt")
        });
    }
}

/// Give `path` the profile's directory mode when it is one of our directories and its group or other
/// bits are set. `symlink_metadata` reports a link as a link, never as the directory it points at, so the
/// pass cannot be made to chmod something outside the profile; an error costs the mode, not startup.
#[cfg(unix)]
fn tighten_dir(path: &Path, failed: &mut usize) {
    use std::os::unix::fs::PermissionsExt as _;
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() || meta.permissions().mode() & 0o077 == 0 {
        return;
    }
    if fs::set_permissions(path, fs::Permissions::from_mode(DIR_MODE)).is_err() {
        *failed += 1;
    }
}

/// [`tighten_dir`] for a file: the profile's 0600, and the same skips.
#[cfg(unix)]
fn tighten_file(path: &Path, failed: &mut usize) {
    use std::os::unix::fs::PermissionsExt as _;
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_file() || meta.permissions().mode() & 0o077 == 0 {
        return;
    }
    if fs::set_permissions(path, fs::Permissions::from_mode(FILE_MODE)).is_err() {
        *failed += 1;
    }
}

/// [`tighten_file`] for the entries of `dir` whose name `accept` takes. A directory that cannot be read
/// is skipped: a profile that is not there costs nothing.
#[cfg(unix)]
fn tighten_files_in(dir: &Path, failed: &mut usize, accept: impl Fn(&str) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if accept(&entry.file_name().to_string_lossy()) {
            tighten_file(&entry.path(), failed);
        }
    }
}

/// The data home from the values of `XDG_DATA_HOME` and `HOME`, so the rule is testable without the
/// process environment. An absolute `XDG_DATA_HOME` wins; else an absolute `HOME`'s `~/.local/share`;
/// else `None`. A relative `HOME` counts as unset.
fn data_home_from(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    dir_from(xdg, home, ".local/share")
}

/// Set `mode` on a path this process has just created, best effort: a filesystem or platform that
/// refuses the mode costs the mode, never the save that made the file.
#[cfg(unix)]
pub(crate) fn set_mode_best_effort(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

/// The mode every profile directory this shell creates gets: 0700, so another local user cannot even
/// list the profile. The umask only ever removes bits, and its default (022) leaves 0755.
#[cfg(unix)]
pub(crate) const DIR_MODE: u32 = 0o700;
/// The mode every profile file this shell creates gets: 0600. History and bookmarks hold every URL and
/// title visited, the session every open tab, and a crash report the panic message and tab list.
#[cfg(unix)]
pub(crate) const FILE_MODE: u32 = 0o600;

/// Create `dir` and any parent it needs, with the profile's 0700 on every directory this call creates
/// (unix; elsewhere the plain `create_dir_all`, since the platform has no mode to set). A directory that
/// is already there keeps its mode here; [`tighten_profile`] is the one pass that changes an older
/// profile's modes, at startup.
pub(crate) fn ensure_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut created = Vec::new();
        let mut at = Some(dir);
        while let Some(path) = at {
            if path.exists() {
                break;
            }
            created.push(path.to_path_buf());
            at = path.parent();
        }
        std::fs::create_dir_all(dir)?;
        for path in created {
            set_mode_best_effort(&path, DIR_MODE);
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// Write `body` over `path` and make the opened file 0600 (unix). The mode is set on the file itself, so
/// a temp left 0644 by an older build or a crash does not keep it through the truncate and the rename. A
/// failed mode is not a failed write.
pub(crate) fn write_private(path: &Path, body: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        // A stale temp file is removed, never opened through: a symlink planted at this path would
        // otherwise be followed and its target truncated and chmodded (fd56c7b review). `create_new`
        // then refuses anything that appears between the remove and the open, closing the race too.
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .open(path)?;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(FILE_MODE));
        file.write_all(body)
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, body)
    }
}

/// Open `path` for appending, 0600 on the file when this call creates it (unix); an existing file keeps
/// its mode.
pub(crate) fn open_private_append(path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut options = OpenOptions::new();
        options.create(true).append(true).mode(FILE_MODE);
        options.open(path)
    }
    #[cfg(not(unix))]
    {
        OpenOptions::new().create(true).append(true).open(path)
    }
}

/// One TSV record: who (URL), what (title) and when (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub time: String,
}

/// How the store came to know an address, which decides what Enter may load (T4, batch 6). A page can
/// put any URL and any title into history through its own navigations — script, link, redirect, meta
/// refresh — so only a URL the user typed or bookmarked is a completion Enter may take; anything else
/// may be shown, but needs the explicit accept key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// The address bar: the user typed this address and pressed Enter.
    Typed,
    /// A bookmark the user made.
    Bookmarked,
    /// A navigation the page made, or one this shell made for it.
    Page,
}

/// A completion for what has been typed, and where it came from: the ranking is the store's
/// (a page may be shown for a title match), and [`Known`] is what [`crate::nav::UrlEntry::accept`]
/// decides with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub entry: Entry,
    pub known: Known,
}

/// True when a rewrite of `bytes` would lose something the file holds: a byte that is not UTF-8 (the
/// read is lossy, so a replacement character would take its place) or a line the reader skips for
/// having fewer cells than a record. It splits exactly as [`Store::read_flagged`] does, so a line it
/// calls damaged is a line the rewrite would not copy.
fn damaged(bytes: &[u8]) -> bool {
    if std::str::from_utf8(bytes).is_err() {
        return true;
    }
    String::from_utf8_lossy(bytes)
        .lines()
        .any(|line| line.splitn(4, '\t').count() < 3)
}

/// Files under one data home. `new` uses the process environment; tests pass a temp data home. A
/// store with no data home is inert: nothing is written and every read is empty (S1).
pub struct Store {
    dir: Option<PathBuf>,
}

impl Store {
    pub fn new() -> Self {
        Self::with_dir(data_home().map(|home| home.join("meowrust")))
    }

    pub fn for_data_home(home: impl AsRef<Path>) -> Self {
        Self::with_dir(Some(home.as_ref().join("meowrust")))
    }

    fn with_dir(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    /// Append one record. The fourth cell says the user typed this address (T4): files written before
    /// it have three cells, and a missing cell reads as a page's visit, which is the safe reading.
    fn append(&self, file: &str, url: &str, title: &str, typed: bool) {
        // T7: the history file is bounded by records, not bytes, and each keystroke of the address bar reads
        // it twice. A URL of tens of KiB would make 500 records tens of MB, so it is not recorded at all
        // (a truncated URL would be a different address).
        if url.len() > RECORD_URL_MAX {
            return;
        }
        let Some(dir) = &self.dir else {
            return;
        };
        let time = now_secs();
        let _ = ensure_dir(dir);
        let typed = if typed { 1 } else { 0 };
        let line = format!("{}\t{}\t{time}\t{typed}\n", cell(url), cell(title));
        let result =
            open_private_append(&dir.join(file)).and_then(|mut f| f.write_all(line.as_bytes()));
        if let Err(e) = result {
            eprintln!("meow-shell: cannot write {file}: {e}");
        }
    }

    /// Bookmark `url`: a record for the same address — compared the way [`Store::unbookmark`]
    /// compares, and by exact text for an address that does not parse — is replaced (one line, the
    /// newest title and time, moved to the end), and past [`BOOKMARKS_MAX`] records or 1 MiB the
    /// oldest are dropped. The whole file is rewritten through [`Store::rewrite`]; a malformed line
    /// is not copied, so a file holding one is kept beside the new one first ([`damaged`]).
    pub fn bookmark(&self, url: &str, title: &str) {
        if url.len() > RECORD_URL_MAX {
            return;
        }
        let Some(dir) = &self.dir else {
            return;
        };
        let Some(bytes) = self.bookmarks_bytes(dir) else {
            return;
        };
        if damaged(&bytes) && !self.backup_once(dir, &bytes) {
            return;
        }
        let url = cell(url);
        let parsed = meow_nav::Url::parse(&url).ok();
        let mut records: Vec<Entry> = Vec::new();
        // A record for the same address keeps the text it was first saved with; the newest title and
        // time replace its own.
        let mut stored = None;
        for entry in self.bookmarks() {
            if same_address(&entry.url, &url, parsed.as_ref()) {
                stored.get_or_insert(entry.url);
            } else {
                records.push(entry);
            }
        }
        records.push(Entry {
            url: stored.unwrap_or(url),
            title: cell(title),
            time: now_secs(),
        });
        self.write_bookmarks(records);
    }

    /// Remove all matching records through the capped writer, by the same match [`Store::bookmark`]
    /// uses — an address that does not parse is matched by its exact text. A missing URL leaves
    /// both files untouched. A backup is written only for a damaged file, as in [`Store::bookmark`], so a
    /// removal from a clean file leaves the one `.bak` slot for the damaged rewrite after it. Answers
    /// `Some` of the first record it removed — the URL as saved, its title and its own time, ready for
    /// [`Store::restore`] — and `None` when nothing matched or the rewrite failed; a `None` is not a
    /// promise the record went, so ask [`Store::is_bookmarked`] which one it was.
    pub fn unbookmark(&self, url: &str) -> Option<Entry> {
        if url.len() > RECORD_URL_MAX {
            return None;
        }
        let Some(dir) = &self.dir else {
            return None;
        };
        let bytes = self.bookmarks_bytes(dir)?;
        let url = cell(url);
        let target = meow_nav::Url::parse(&url).ok();
        let mut removed = None;
        let mut records = self.bookmarks();
        records.retain(|entry| {
            let same = same_address(&entry.url, &url, target.as_ref());
            if same && removed.is_none() {
                removed = Some(entry.clone());
            }
            !same
        });
        let removed = removed?;
        if damaged(&bytes) && !self.backup_once(dir, &bytes) {
            return None;
        }
        self.write_bookmarks(records).then_some(removed)
    }

    /// Put a record [`Store::unbookmark`] handed back into the file with the time it had, at the place
    /// that time names: after every record of the same or an older second, before the first newer one,
    /// so a record removed from a file whose times are ordered lands where it left. Among records of
    /// one second it joins the end of that second's run. Goes through the capped writer and copies a
    /// damaged file aside first, as [`Store::bookmark`] does. Refused without touching the file when
    /// the file is full — [`BOOKMARKS_MAX`] records, or the row would push it past 1 MiB — because
    /// the capped writer would drop a saved bookmark to make room; true only after a successful
    /// rewrite that kept the record.
    pub fn restore(&self, entry: Entry) -> bool {
        if entry.url.len() > RECORD_URL_MAX {
            return false;
        }
        let Some(dir) = &self.dir else {
            return false;
        };
        let Some(bytes) = self.bookmarks_bytes(dir) else {
            return false;
        };
        if damaged(&bytes) && !self.backup_once(dir, &bytes) {
            return false;
        }
        let at = entry.time.parse::<u64>().ok();
        let mut records = self.bookmarks();
        let after = records
            .iter()
            .position(|old| {
                at.is_some_and(|at| old.time.parse::<u64>().ok().is_some_and(|old| old > at))
            })
            .unwrap_or(records.len());
        let url = entry.url.clone();
        records.insert(after, entry);
        let rows = records.len();
        let bytes: usize = records
            .iter()
            .map(|e| e.url.len() + e.title.len() + e.time.len() + 5)
            .sum();
        if rows > BOOKMARKS_MAX || bytes > BOOKMARKS_MAX_BYTES {
            return false;
        }
        self.write_bookmarks(records) && self.is_bookmarked(&url)
    }

    /// Ctrl+Shift+B's undo: put back the record `slot` holds for `url`, and clear the slot only
    /// when the restore lands. A refused restore (the file is full) keeps the record, so the key
    /// can try again once a bookmark is freed.
    pub fn restore_removed(&self, slot: &mut Option<(String, Entry)>, url: &str) -> bool {
        let Some((_, entry)) = slot.as_ref().filter(|(page, _)| page.as_str() == url) else {
            return false;
        };
        if self.restore(entry.clone()) {
            *slot = None;
            true
        } else {
            false
        }
    }

    /// Whether a record for `url` is in the file now, by the same match [`Store::unbookmark`] uses
    /// (tab, CR and LF folded to spaces as [`Store::bookmark`] saves them).
    /// `unbookmark` answers `None` both for a URL it did not find and for a rewrite that failed; this
    /// tells the two apart, so the window can say the record is still there rather than gone.
    pub fn is_bookmarked(&self, url: &str) -> bool {
        let url = cell(url);
        let target = meow_nav::Url::parse(&url).ok();
        self.bookmarks()
            .iter()
            .any(|entry| same_address(&entry.url, &url, target.as_ref()))
    }

    /// The bookmarks file's bytes for a rewrite: `None` when there is no data home, or the file
    /// exists but cannot be read at all — a directory in its place, a permission or disk error — and
    /// the rewrite would replace it with only the new records, so it is left alone; `Some` of an
    /// empty Vec when there is no file yet. (A byte that is not UTF-8 does not stop this: the read
    /// decodes lossily, and such a file is copied aside by [`Store::backup_once`].)
    fn bookmarks_bytes(&self, dir: &Path) -> Option<Vec<u8>> {
        match fs::read(dir.join(BOOKMARKS_FILE)) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
            Err(e) => {
                eprintln!("meow-shell: cannot read {BOOKMARKS_FILE}: {e}");
                None
            }
        }
    }

    /// Preserve the original bytes before the first removal or damaged rewrite.
    fn backup_once(&self, dir: &Path, bytes: &[u8]) -> bool {
        if dir.join(BACKUP_FILE).exists() {
            return true;
        }
        if let Err(e) = self.rewrite_bytes(BACKUP_FILE, bytes) {
            eprintln!("meow-shell: cannot write {BACKUP_FILE}: {e}");
            return false;
        }
        true
    }

    /// Write `records` as the bookmarks file through [`Store::rewrite`]: past [`BOOKMARKS_MAX`]
    /// records or [`BOOKMARKS_MAX_BYTES`] the oldest are dropped; the newest record is always kept.
    fn write_bookmarks(&self, records: Vec<Entry>) -> bool {
        let first = records.len().saturating_sub(BOOKMARKS_MAX);
        let lines: Vec<String> = records[first..]
            .iter()
            .map(|e| format!("{}\t{}\t{}\t0\n", e.url, e.title, e.time))
            .collect();
        // Drop the oldest until the rest fits; the newest record is always kept.
        let mut total: usize = lines.iter().map(String::len).sum();
        let mut oldest = 0;
        while total > BOOKMARKS_MAX_BYTES && oldest + 1 < lines.len() {
            total -= lines[oldest].len();
            oldest += 1;
        }
        if let Err(e) = self.rewrite(BOOKMARKS_FILE, &lines[oldest..].concat()) {
            eprintln!("meow-shell: cannot write {BOOKMARKS_FILE}: {e}");
            return false;
        }
        true
    }

    /// Replace `file` with `body`: written beside it and renamed over it, so a crash leaves either the old
    /// file or the new one, never half a line. The file that lands is 0600 — the temp is created with that
    /// mode, and the rename keeps it — so a replace gives the new mode even to a file an older build left
    /// 0644 (nothing migrates existing files on its own).
    fn rewrite(&self, file: &str, body: &str) -> std::io::Result<()> {
        self.rewrite_bytes(file, body.as_bytes())
    }

    /// [`Store::rewrite`] with the body as bytes, for what cannot go through a `&str`: the backup of a
    /// bookmarks file that is not UTF-8 must keep the bytes it has.
    fn rewrite_bytes(&self, file: &str, body: &[u8]) -> std::io::Result<()> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        ensure_dir(dir)?;
        let tmp = dir.join(format!("{file}.tmp"));
        write_private(&tmp, body)?;
        // A temp file left behind by an older build was created under the process umask: force ours.
        #[cfg(unix)]
        set_mode_best_effort(&tmp, FILE_MODE);
        fs::rename(&tmp, dir.join(file))
    }

    /// A navigation the page made (a link the page drew, a script, a redirect, a meta refresh) or this
    /// shell made for it (a restored tab): shown as a completion, never loaded by Enter alone (T4).
    pub fn record_visit(&self, url: &str, title: &str) {
        self.append(HISTORY_FILE, url, title, false);
        self.trim_history();
    }

    /// An address the user typed into the entry and submitted: the one kind of history record Enter
    /// may complete to (T4).
    pub fn record_typed(&self, url: &str, title: &str) {
        self.append(HISTORY_FILE, url, title, true);
        self.trim_history();
    }

    /// Keep the history file under [`HISTORY_MAX_BYTES`] (T7): past it only the newest
    /// [`HISTORY_LIMIT`] records are kept, through [`Store::rewrite`].
    fn trim_history(&self) {
        let Some(dir) = &self.dir else {
            return;
        };
        let path = dir.join(HISTORY_FILE);
        let Ok(len) = fs::metadata(&path).map(|meta| meta.len()) else {
            return;
        };
        if len <= HISTORY_MAX_BYTES {
            return;
        }
        // The same lossy read as `read_flagged`: one byte that is not UTF-8 used to stop the trim
        // altogether, so a history file over the cap stayed over it and grew without bound.
        let Ok(bytes) = fs::read(&path) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        let keep = lines.len().saturating_sub(HISTORY_LIMIT);
        let mut body = String::with_capacity(text.len().min(HISTORY_MAX_BYTES as usize));
        for line in &lines[keep..] {
            let _ = writeln!(body, "{line}");
        }
        let _ = self.rewrite(HISTORY_FILE, &body);
    }

    /// All records of `file`, oldest first, each with its typed flag; malformed lines are skipped. One
    /// pass yields both, so a skipped line cannot shift a flag onto another record (full review, low 8).
    fn read_flagged(&self, file: &str) -> Vec<(Entry, bool)> {
        let Some(dir) = &self.dir else {
            return vec![];
        };
        // Read the bytes and decode them lossily: one byte that is not UTF-8 — a hand edit, a sync tool, a
        // disk error — used to make the whole file read as empty, and `bookmark` then rewrote it with only
        // the new record, so one Ctrl+D destroyed every saved bookmark. A line whose cells are missing is
        // still skipped below; a replacement character costs the cell it sits in, not the file.
        let Ok(bytes) = fs::read(dir.join(file)) else {
            return vec![];
        };
        let text = String::from_utf8_lossy(&bytes);
        text.lines()
            .filter_map(|line| {
                let mut cells = line.splitn(4, '\t');
                let entry = Entry {
                    url: cells.next()?.to_owned(),
                    title: cells.next()?.to_owned(),
                    time: cells.next()?.to_owned(),
                };
                Some((entry, cells.next() == Some("1")))
            })
            .collect()
    }

    /// All records of `file`, oldest first; malformed lines are skipped.
    fn read(&self, file: &str) -> Vec<Entry> {
        self.read_flagged(file)
            .into_iter()
            .map(|(entry, _)| entry)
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

    /// The first ranked suggestion for what has been typed.
    pub fn complete(&self, typed: &str) -> Option<Suggestion> {
        self.suggestions(typed, 1).into_iter().next()
    }

    /// Up to `limit` distinct URLs, ranked by URL prefix, title prefix, then substring.
    /// Within a rank, bookmarks precede visits and newer records precede older ones.
    ///
    /// Reads only the two files in this data home. Typing never touches the network.
    pub fn suggestions(&self, typed: &str, limit: usize) -> Vec<Suggestion> {
        let typed = typed.trim().to_lowercase();
        if typed.is_empty() || limit == 0 {
            return Vec::new();
        }
        // Bookmarks first only as the tie-break rank; the history is read newest-first.
        let all = self.read_flagged(HISTORY_FILE);
        let start = all.len().saturating_sub(HISTORY_LIMIT);
        let history: Vec<(Entry, Known)> = all[start..]
            .iter()
            .rev()
            .map(|(entry, typed)| {
                (
                    entry.clone(),
                    if *typed { Known::Typed } else { Known::Page },
                )
            })
            .collect();
        let ranked = self
            .bookmarks()
            .into_iter()
            .map(|entry| (entry, Known::Bookmarked, 0u8))
            .chain(
                history
                    .into_iter()
                    .map(|(entry, known)| (entry, known, 1u8)),
            );
        let mut matches: Vec<_> = ranked
            .filter_map(|(entry, known, kind)| {
                let rank = match_rank(&typed, &entry)?;
                let time = entry.time.parse::<u64>().unwrap_or(0);
                Some((
                    (rank, kind, std::cmp::Reverse(time)),
                    Suggestion { entry, known },
                ))
            })
            .collect();
        matches.sort_by_key(|(key, _)| *key);
        let mut seen = std::collections::HashSet::new();
        matches
            .into_iter()
            .map(|(_, suggestion)| suggestion)
            .filter(|suggestion| seen.insert(suggestion.entry.url.clone()))
            .take(limit)
            .collect()
    }

    /// A self-contained HTML list of absolute links: no sub-resources, scripts or network fetches.
    fn listing(title: &str, entries: &[Entry]) -> String {
        let mut html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>{BUILT_IN_STYLE}</head>\
             <body><h1>{title}</h1>"
        );
        if title == "Bookmarks" {
            html.push_str("<p>Open a page and press Ctrl+Shift+B to remove its bookmark.</p>");
        }
        html.push_str("<ul>");
        for entry in entries {
            let _ = write!(
                html,
                "<li><a href=\"{}\">{}</a> <small>{}</small></li>",
                escape(&entry.url),
                escape(&entry.title),
                escape(&entry.time)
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

    /// The start page: a search box that GETs the engine the address bar already searches through
    /// ([`meow_nav::search_engine`], D99), and the [`START_BOOKMARKS`] most recent bookmarks as links.
    /// Generated here and never fetched: a new tab and a launch without a target show it from memory.
    pub fn start_page(&self) -> String {
        // A GET form replaces its action's query, so the engine's own pairs go in as hidden inputs.
        let mut engine = meow_nav::search_engine();
        let mut hidden = String::new();
        for (name, value) in engine.query_pairs() {
            let _ = write!(
                hidden,
                "<input type=\"hidden\" name=\"{}\" value=\"{}\">",
                escape(&name),
                escape(&value)
            );
        }
        engine.set_query(None);
        let mut html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Start</title>{BUILT_IN_STYLE}</head>\
             <body><h1>meow</h1><form method=\"get\" action=\"{}\">{hidden}\
             <input type=\"search\" name=\"q\" placeholder=\"Search the web\" autofocus>\
             <button type=\"submit\">Search</button></form>",
            escape(engine.as_str())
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
                    escape(&entry.url),
                    escape(&entry.title)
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

/// Is `typed` a prefix of `url`, or of its host with or without a leading `www.`? (T4, batch 6.) This
/// is the only kind of match Enter takes on its own; a title or a substring may be shown and needs the
/// explicit accept key, because a page chooses its title and its own URL's query.
pub fn prefix_match(typed: &str, url: &str) -> bool {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return false;
    }
    if url.to_lowercase().starts_with(&typed) {
        return true;
    }
    let Ok(parsed) = meow_nav::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.to_lowercase();
    host.starts_with(&typed)
        || host
            .strip_prefix("www.")
            .is_some_and(|h| h.starts_with(&typed))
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
/// Now, in Unix seconds, as a record's time cell.
fn now_secs() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_owned())
}

/// Whether a saved record and `text` name the same address: both parse and normalise the same, or —
/// for an address that does not parse — the same text. A record that does not parse is kept unless
/// that exact text is saved again, so a hand-edited line survives a rewrite.
fn same_address(entry: &str, text: &str, parsed: Option<&meow_nav::Url>) -> bool {
    match (parsed, meow_nav::Url::parse(entry)) {
        (Some(parsed), Ok(entry)) => entry == *parsed,
        (None, Err(_)) => entry == text,
        _ => false,
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_tmp::TmpDir;

    fn os(value: &str) -> Option<OsString> {
        Some(OsString::from(value))
    }

    /// The rule S1 asks for: an absolute directory or nothing, and never the working directory.
    #[test]
    fn the_data_home_needs_an_absolute_directory() {
        // An absolute XDG_DATA_HOME wins over HOME.
        assert_eq!(
            data_home_from(os("/data"), os("/home/u")),
            Some(PathBuf::from("/data"))
        );
        // A relative or empty XDG_DATA_HOME is ignored; an absolute HOME is the fallback.
        assert_eq!(
            data_home_from(os("data"), os("/home/u")),
            Some(PathBuf::from("/home/u/.local/share"))
        );
        assert_eq!(
            data_home_from(os(""), os("/home/u")),
            Some(PathBuf::from("/home/u/.local/share"))
        );
        // No XDG_DATA_HOME: the absolute HOME's ~/.local/share.
        assert_eq!(
            data_home_from(None, os("/home/u")),
            Some(PathBuf::from("/home/u/.local/share"))
        );
        // A relative HOME counts as unset, and with neither there is no data home at all — never ".".
        assert_eq!(data_home_from(None, os("home")), None);
        assert_eq!(data_home_from(os("relative"), os("home")), None);
        assert_eq!(data_home_from(None, None), None);
    }

    /// The same rule serves every other writer of profile data — a screenshot's `Pictures`, a report's
    /// `.local/state`: the variable if it names an absolute directory, else an absolute `HOME` with the
    /// suffix, else nothing.
    #[test]
    fn the_shared_rule_takes_an_absolute_variable_else_an_absolute_home() {
        assert_eq!(
            dir_from(os("/state"), os("/home/u"), ".local/state"),
            Some(PathBuf::from("/state"))
        );
        assert_eq!(
            dir_from(None, os("/home/u"), "Pictures"),
            Some(PathBuf::from("/home/u/Pictures"))
        );
        // A relative variable is ignored in favour of the absolute HOME, and a relative or empty HOME
        // is no HOME.
        assert_eq!(
            dir_from(os("state"), os("/home/u"), ".local/state"),
            Some(PathBuf::from("/home/u/.local/state"))
        );
        assert_eq!(dir_from(None, os("home"), "Pictures"), None);
        assert_eq!(dir_from(None, os(""), "Pictures"), None);
        assert_eq!(dir_from(None, None, "Pictures"), None);
    }

    /// No data home means no files: every write is skipped and every read is empty, so the profile is
    /// not persisted rather than persisted in the wrong place.
    #[test]
    fn a_store_with_no_data_home_writes_nothing_and_reads_nothing() {
        let store = Store::with_dir(None);
        store.record_visit("https://a.example/", "a");
        store.record_typed("https://b.example/", "b");
        store.bookmark("https://a.example/", "a");
        assert!(store.history().is_empty());
        assert!(store.bookmarks().is_empty());
        assert!(store.complete("a").is_none());
    }

    /// A home of this test's own, created.
    #[cfg(unix)]
    fn owned_home(tag: &str) -> TmpDir {
        TmpDir::new(&format!("store-{tag}"))
    }

    /// The permission bits of `path`, with the file-type bits masked off.
    #[cfg(unix)]
    fn mode(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .permissions()
            .mode()
            & 0o777
    }

    /// Every profile file this shell writes is 0600 and every directory it creates is 0700, whatever the
    /// umask is: history and bookmarks hold every URL and title visited, and the default umask of 022
    /// left them readable by every local user.
    #[cfg(unix)]
    #[test]
    fn the_profile_is_written_private() {
        let home = owned_home("private");
        let store = Store::for_data_home(&home);
        store.record_visit("https://a.example/", "a");
        store.bookmark("https://a.example/", "b");
        let dir = home.join("meowrust");
        assert_eq!(mode(&dir), 0o700, "the profile directory is 0700");
        assert_eq!(mode(&dir.join(HISTORY_FILE)), 0o600);
        assert_eq!(mode(&dir.join(BOOKMARKS_FILE)), 0o600);
    }

    /// An existing profile file keeps its mode: this is not a migration — an append never chmods — and a
    /// directory that is already there keeps its mode too.
    #[cfg(unix)]
    #[test]
    fn an_existing_profile_file_keeps_its_mode() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = owned_home("existing-mode");
        let dir = home.join("meowrust");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let history = dir.join(HISTORY_FILE);
        std::fs::write(&history, "").unwrap();
        std::fs::set_permissions(&history, std::fs::Permissions::from_mode(0o644)).unwrap();
        Store::for_data_home(&home).record_visit("https://a.example/", "a");
        assert_eq!(
            mode(&history),
            0o644,
            "an old file is not chmodded by an append"
        );
        assert_eq!(mode(&dir), 0o755, "an old directory is not chmodded");
    }

    /// A mode that cannot be set costs the mode, not the save: the helper is silent, and a profile path
    /// that cannot be written is reported the way any other write failure is, without a panic.
    #[cfg(unix)]
    #[test]
    fn a_failed_mode_change_does_not_fail_the_save() {
        // Nothing is there to chmod: no panic and no error out of the helper.
        set_mode_best_effort(Path::new("/nonexistent-meow-shell/chmod-me"), 0o600);
        // A directory that cannot exist on this platform: the save gives up with a message, not a panic.
        let store = Store::with_dir(Some(PathBuf::from("/nonexistent-meow-shell/profile")));
        store.record_visit("https://a.example/", "a");
        store.bookmark("https://a.example/", "b");
    }

    /// 167ec67's after-promotion 2: the 0600/0700 rule only reaches what is written after it landed, and
    /// history is append-only, so a profile made before it keeps a world-readable history.tsv and 0755
    /// directories. One pass at startup takes the group and other bits off the names this profile owns —
    /// and off nothing else in those directories.
    #[cfg(unix)]
    #[test]
    fn a_tighten_pass_privates_what_an_older_profile_owns_and_nothing_else() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = TmpDir::new("store-tighten");
        let data = home.join(".local/share/meowrust");
        let storage = data.join("storage");
        let state = home.join(".local/state/meowrust");
        let crashes = state.join("crashes");
        for dir in [&data, &storage, &state, &crashes] {
            std::fs::create_dir_all(dir).unwrap();
        }
        for dir in [&data, &storage, &crashes] {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let loose = |path: &Path| {
            std::fs::write(path, "x").unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
        };
        let history = data.join(HISTORY_FILE);
        let session = data.join("session");
        let copy = data.join("session.unclean-1");
        let foreign = data.join("notes.txt");
        let store = storage.join("https%3A%2F%2Fa.example.json");
        let other = storage.join("readme.txt");
        let report = crashes.join("2026-12-12T00-00-00Z.txt");
        for file in [&history, &session, &copy, &foreign, &store, &other, &report] {
            loose(file);
        }
        // A file already private is left exactly as it is, mtime included: the pass rewrites nothing.
        let private = data.join(BOOKMARKS_FILE);
        loose(&private);
        std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o600)).unwrap();
        let stamp = std::fs::metadata(&private).unwrap().modified().unwrap();

        let mut failed = 0;
        tighten_roots(&data, Some(&state), &mut failed);

        assert_eq!(
            mode(&history),
            0o600,
            "the append-only history stayed readable"
        );
        assert_eq!(mode(&session), 0o600, "the session");
        assert_eq!(mode(&copy), 0o600, "a kept session copy");
        assert_eq!(mode(&store), 0o600, "a localStorage store");
        assert_eq!(mode(&report), 0o600, "a crash report");
        assert_eq!(mode(&data), 0o700, "the data directory");
        assert_eq!(mode(&storage), 0o700, "the storage directory");
        assert_eq!(mode(&crashes), 0o700, "the crash directory");
        assert_eq!(mode(&private), 0o600);
        assert_eq!(
            std::fs::metadata(&private).unwrap().modified().unwrap(),
            stamp,
            "a private file was rewritten"
        );
        assert_eq!(mode(&foreign), 0o644, "a file the profile does not own");
        assert_eq!(mode(&other), 0o644, "a storage file that is not a store");
        assert_eq!(failed, 0, "a healthy profile reported failures");
    }

    /// An old build or a crash can leave the temp file 0644; truncating it does not change its mode,
    /// and the rename would hand that mode to the session/history file (2b1e974 review 5 fixed this in
    /// meow-js; the shell copy kept it).
    #[cfg(unix)]
    #[test]
    fn write_private_makes_an_old_temp_file_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = TmpDir::new("store-write");
        let path = dir.join("x.tmp");
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

        write_private(&path, b"new").unwrap();

        assert_eq!(mode(&path), 0o600, "the old temp file stayed 0644");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    }

    /// fd56c7b review: `write_private` opened the temp path with `truncate`, so a symlink planted
    /// there was followed and its target truncated and chmodded. The write must not follow it: a stale
    /// temp is removed and a new file created in its place, and the symlink's target is left alone.
    #[cfg(unix)]
    #[test]
    fn write_private_does_not_follow_a_symlink_at_the_temp_path() {
        use std::os::unix::fs::symlink;

        let dir = TmpDir::new("store-symlink");
        let victim = dir.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        let path = dir.join("x.tmp");
        let _ = std::fs::remove_file(&path);
        symlink(&victim, &path).unwrap();

        write_private(&path, b"new").unwrap();

        assert_eq!(
            std::fs::read_to_string(&victim).unwrap(),
            "keep",
            "the write followed the symlink"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    }

    /// The stores keep derivatives beside themselves that hold the same page data: the kept copies of a
    /// store that failed to parse (`.json.aside`, `.json.aside-N`) and the temp file `write_atomic`
    /// renames from (`.json.tmp`) — and the shell's own `*.tmp` in the data directory. The first pass
    /// looked only at names ending in `.json`, so a profile written before the private rule kept those
    /// world-readable (5c1b04f review 1).
    #[cfg(unix)]
    #[test]
    fn a_tighten_pass_reaches_the_stores_kept_copies_and_temps() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = TmpDir::new("store-tighten-copies");
        let data = home.join(".local/share/meowrust");
        let storage = data.join("storage");
        std::fs::create_dir_all(&storage).unwrap();
        std::fs::set_permissions(&storage, std::fs::Permissions::from_mode(0o755)).unwrap();
        let loose = |path: &Path| {
            std::fs::write(path, "x").unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
        };
        let store = storage.join("https%3A%2F%2Fa.example.json");
        let aside = storage.join("https%3A%2F%2Fa.example.json.aside");
        let older = storage.join("https%3A%2F%2Fa.example.json.aside-2");
        let store_tmp = storage.join("https%3A%2F%2Fa.example.json.tmp");
        let shell_tmp = data.join(format!("{HISTORY_FILE}.tmp"));
        let foreign = storage.join("readme.txt");
        for file in [&store, &aside, &older, &store_tmp, &shell_tmp, &foreign] {
            loose(file);
        }

        let mut failed = 0;
        tighten_roots(&data, None, &mut failed);

        assert_eq!(mode(&store), 0o600, "a localStorage store");
        assert_eq!(mode(&aside), 0o600, "the store's kept copy stayed readable");
        assert_eq!(mode(&older), 0o600, "an older kept copy stayed readable");
        assert_eq!(mode(&store_tmp), 0o600, "the store's temp stayed readable");
        assert_eq!(mode(&shell_tmp), 0o600, "the shell's temp stayed readable");
        assert_eq!(mode(&foreign), 0o644, "a file the profile does not own");
        assert_eq!(failed, 0, "a healthy profile reported failures");
    }

    /// A symlink is never chmodded through: the file it points at keeps its mode, and the link itself is
    /// not a file this pass touches.
    #[cfg(unix)]
    #[test]
    fn a_symlink_in_the_profile_is_not_chmodded_through() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = TmpDir::new("store-link");
        let data = home.join(".local/share/meowrust");
        let storage = data.join("storage");
        std::fs::create_dir_all(&storage).unwrap();
        std::fs::set_permissions(&storage, std::fs::Permissions::from_mode(0o755)).unwrap();
        let outside = home.join("outside.json");
        std::fs::write(&outside, "x").unwrap();
        std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(&outside, storage.join("linked.json")).unwrap();

        let mut failed = 0;
        tighten_roots(&data, None, &mut failed);

        assert_eq!(
            mode(&outside),
            0o644,
            "the pass followed a symlink out of the profile"
        );
        assert_eq!(failed, 0, "a symlink counted as a failure");
    }
}
