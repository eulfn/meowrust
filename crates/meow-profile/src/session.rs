//! The URLs of the last run's open tabs, one per line, so a restart or a crash reopens them (T3).
//! The caller decides what goes in (the shell's `Navigator::restore_url`):
//! only an `http`/`https` URL reached by GET, never a form POST's result and never a local file. The
//! file holds URLs, never page content.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use meow_nav::Url;

/// Most tabs a launch fetches. A bound on the startup fetches a crash could leave behind; [`Session::load`]
/// returns every saved URL, and the caller keeps the ones past this in what it saves back (F6).
pub const MAX_TABS: usize = 16;

/// Most tabs one window may hold open at once. Unlike [`MAX_TABS`], which only bounds the startup
/// fetches, this bounds the live tab list: a document stays in memory until its tab is closed, so a
/// Ctrl+T key repeat or a page that opens link targets must not grow it without limit.
pub const MAX_OPEN_TABS: usize = 64;

/// The most a saved session may hold, and the most a load will read: a page can navigate a tab to a
/// URL of `MAX_URL_BYTES` (2 MiB) and a window holds [`MAX_OPEN_TABS`] (64) of them, so the tab list
/// alone can describe 128 MiB and a launch used to read it all back. Past this a URL that does not
/// fit is skipped and the others keep their order, so one tab cannot spend the bytes another needs.
pub const SESSION_MAX_BYTES: usize = 512 << 10;

/// The longest URL a save keeps: a URL longer than this is not saved, so one tab cannot use up the
/// budget the other tabs need. [`SESSION_MAX_BYTES`] divided by [`MAX_OPEN_TABS`] (8 KiB).
pub const SESSION_URL_MAX_BYTES: usize = SESSION_MAX_BYTES / MAX_OPEN_TABS;

pub(crate) const SESSION_FILE: &str = "session";

/// Starts the line that says which tab was in front. It is no URL, so a reader that does not know it skips it.
const FRONT: &str = "front ";

/// Held (flock) for as long as a run lives, so a second instance knows it is not the session's owner (F6).
const LOCK_FILE: &str = "lock";

/// Exists while a run is in progress (F1): a launch that finds it knows the last run was killed by a
/// signal or the OOM killer, which write no crash report.
const RUNNING_FILE: &str = "running";

/// `$XDG_DATA_HOME/meowrust/session` (or the data home a test gives it). With no absolute home there
/// is no path and the session is inert: it owns nothing, saves nothing, and reports no error (S1).
#[derive(Clone)]
pub struct Session {
    path: Option<PathBuf>,
    /// Set by [`try_own`](Self::try_own) when another instance owns the session: this one then neither
    /// saves nor marks, so it cannot overwrite the owner's tabs (F6).
    readonly: bool,
    /// Why [`try_own`](Self::try_own) could not take the lock, when it was not simply held by another
    /// instance: a lock file that cannot be created or opened, or a filesystem without flock.
    lock_error: Option<String>,
}

impl Session {
    pub fn new() -> Self {
        Self::with_path(
            crate::store::data_home().map(|home| home.join("meowrust").join(SESSION_FILE)),
        )
    }

    pub fn for_data_home(home: impl AsRef<Path>) -> Self {
        Self::with_path(Some(home.as_ref().join("meowrust").join(SESSION_FILE)))
    }

    fn with_path(path: Option<PathBuf>) -> Self {
        Self {
            path,
            readonly: false,
            lock_error: None,
        }
    }

    /// Take the session lock. The returned file must be kept alive for the whole run; the OS drops the
    /// lock when the process dies, so a crash leaves nothing stale. `None` means another instance holds
    /// it (or the lock file cannot be opened): this session turns read-only and the caller should not
    /// restore from it either (F6). The lock is held on a file apart from the session, which `save`
    /// replaces by rename.
    pub fn try_own(&mut self) -> Option<std::fs::File> {
        let Some(path) = &self.path else {
            // No data home: nothing to own, and this is not a failure to report.
            return None;
        };
        let lock_path = path.with_file_name(LOCK_FILE);
        let file = match lock(&lock_path) {
            Ok(file) => file,
            Err(reason) => {
                eprintln!("meow-shell: read-only session: {reason}");
                self.lock_error = Some(reason);
                None
            }
        };
        self.readonly = file.is_none();
        file
    }

    /// The reason the lock could not be taken, if it failed for any cause but another instance.
    pub fn lock_error(&self) -> Option<&str> {
        self.lock_error.as_deref()
    }

    /// The saved path, for a test that checks what was written; `None` when the session is inert.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Write `urls` atomically: a temp file beside the target, renamed over it, so a crash while
    /// writing leaves the previous session whole instead of a truncated one. An empty list — or one
    /// no tab of which fits [`SESSION_MAX_BYTES`] — removes the file, so a launch with no session
    /// opens the start page. A write failure is reported and ignored: losing the session must never
    /// take the window down.
    pub fn save(&self, urls: &[String]) {
        self.save_front(urls, 0);
    }

    /// [`save`](Self::save), and which of `urls` was in front; past their end when none of them was.
    pub fn save_front(&self, urls: &[String], front: usize) {
        if self.readonly {
            return;
        }
        let Some(path) = &self.path else {
            return;
        };
        let text = bounded_file(urls, front);
        if text.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        let Some(dir) = path.parent() else {
            return;
        };
        let tmp = path.with_extension("tmp");
        // The session is private like the rest of the profile: the directory is 0700 and the temp file —
        // which the rename keeps — is created 0600.
        let result = crate::store::ensure_dir(dir)
            .and_then(|()| crate::store::write_private(&tmp, text.as_bytes()))
            .and_then(|()| {
                #[cfg(unix)]
                crate::store::set_mode_best_effort(&tmp, crate::store::FILE_MODE);
                std::fs::rename(&tmp, path)
            });
        if let Err(error) = result {
            eprintln!("meow-shell: cannot save the session: {error}");
        }
    }

    /// Every saved URL, in order (F6: not just the first [`MAX_TABS`], or the first save would drop the rest). A missing, empty, unreadable or corrupt file is no session (`[]`):
    /// a bad file must never stop the window opening. Every line is re-checked as an `http`/`https`
    /// URL, so a hand-edited file cannot make the shell open a local path or an internal page. Never
    /// more than [`SESSION_MAX_BYTES`] is read, and a cut lands on a line boundary, so half a URL is
    /// never restored as another address.
    ///
    /// A file that holds something but no usable URL is not "no session": the next [`save`](Self::save)
    /// would write over it and the saved tabs would be lost for good. The run marker and the crash
    /// report only catch a crash of this build, and the temp-and-rename only protects our own write, so
    /// a hand-edited, truncated or foreign-cut file lands here. Such a file is renamed to
    /// `session.unclean` — [`set_aside`](Self::set_aside)'s name — once, before any save, so the tab
    /// list stays recoverable by hand, and the path it went to is printed on stderr.
    pub fn load(&self) -> Vec<String> {
        let Some(path) = &self.path else {
            return vec![];
        };
        let Ok(bytes) = read_bounded(path) else {
            // A file that is there but cannot be read (a permission change, a disk error) still holds
            // whatever the tabs were: keep it rather than let the next save write over it.
            if std::fs::metadata(path).is_ok_and(|meta| meta.len() > 0) {
                self.keep_unreadable();
            }
            return vec![];
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            // A file that is there but not text (a truncation, a foreign writer) still holds whatever
            // the tabs were.
            self.keep_unreadable();
            return vec![];
        };
        let urls: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|line| is_web_url(line))
            .map(str::to_owned)
            .collect();
        if urls.is_empty() && !text.trim().is_empty() {
            self.keep_unreadable();
        }
        urls
    }

    /// Which of [`load`](Self::load)'s URLs was in front; past their end when none of them was. The first when the
    /// file does not say.
    pub fn front(&self) -> usize {
        let bytes = self.path.as_ref().and_then(|path| read_bounded(path).ok());
        let text = String::from_utf8(bytes.unwrap_or_default()).unwrap_or_default();
        text.lines()
            .find_map(|line| line.strip_prefix(FRONT)?.parse().ok())
            .unwrap_or(0)
    }

    /// Rename a session this build cannot use to `session.unclean` — or `session.unclean-1`, `-2` … when
    /// that name is taken, so a second keep never destroys the first (65be427 after-promotion 3) — and
    /// say where it went: the tab list stays recoverable by hand. A read-only session (another instance
    /// owns it) moves nothing.
    fn keep_unreadable(&self) {
        if let Some(kept) = self.set_aside() {
            eprintln!("meow-shell: session set aside at {}", kept.display());
        }
    }

    /// Skip this session without destroying it (A1): rename it to `session.unclean`, or the first free
    /// `session.unclean-N`, so the next launch opens the start page and the crash loop is broken, but
    /// the tab list survives for the user to recover. An older copy under another name is left alone;
    /// the path this session went to is returned. A missing session, a read-only one or a failed rename
    /// is ignored.
    pub fn set_aside(&self) -> Option<PathBuf> {
        let path = self.path.as_ref()?;
        if self.readonly {
            return None;
        }
        let kept = next_unclean(path);
        if std::fs::rename(path, &kept).is_err() {
            return None;
        }
        prune_unclean(path);
        Some(kept)
    }

    fn running_path(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .map(|path| path.with_file_name(RUNNING_FILE))
    }

    /// Whether the last run never reached [`mark_clean`](Self::mark_clean). Call it before
    /// [`mark_running`](Self::mark_running). shortcut: two windows at once share the one marker, so the first
    /// to exit clears it and a kill of the other is missed; a pid per marker would fix that.
    pub fn was_unclean(&self) -> bool {
        self.running_path().is_some_and(|path| path.exists())
    }

    /// Leave the marker: this run is in progress. A write failure is reported and ignored.
    pub fn mark_running(&self) {
        if self.readonly {
            return;
        }
        let Some(path) = self.running_path() else {
            return;
        };
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, std::process::id().to_string()));
        if let Err(error) = result {
            eprintln!("meow-shell: cannot write the run marker: {error}");
        }
    }

    /// Remove the marker: this run ended in an orderly way.
    pub fn mark_clean(&self) {
        if self.readonly {
            return;
        }
        if let Some(path) = self.running_path() {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Whether the last run crashed, judged from what it left on disk (batch-6 T3): a crash report
    /// written after the session was saved means the run that saved it died — most likely on one of its
    /// own tabs, which is exactly what reopening them would do again. A session saved after a crash is
    /// newer than every report, so the next clean launch restores normally.
    pub fn after_crash(&self) -> bool {
        match crate::crashes_dir() {
            Some(dir) => self.after_crash_in(&dir),
            None => false,
        }
    }

    /// [`after_crash`](Self::after_crash) against a given report directory, so a test (and a caller
    /// that already resolved it) does not depend on the process environment.
    pub fn after_crash_in(&self, crashes: &Path) -> bool {
        let Some(path) = &self.path else {
            // No session to reopen: whatever the reports say, nothing is held back.
            return false;
        };
        let Some(saved) = modified(path) else {
            // No session on disk: a crash report has nothing to hold back.
            return false;
        };
        newest_report(crashes).is_some_and(|report| report > saved)
    }

    /// Which of the last run's tabs this launch reopens, and whether its title warns. Every branch
    /// the window loop used to decide inline lives here, so a test can hold it:
    /// a launch that does not own the session reopens nothing; a crash report newer than the save,
    /// or a run marker the last run never removed, reopens nothing and warns in the title; a clean
    /// session returns every saved URL in order, including URLs queued beyond the live tab cap.
    pub fn launch_restore(&self, owner: bool, crash_newer: bool, unclean: bool) -> Launch {
        if !owner {
            return Launch {
                tabs: Vec::new(),
                warn: false,
            };
        }
        if crash_newer || unclean {
            return Launch {
                tabs: Vec::new(),
                warn: true,
            };
        }
        Launch {
            tabs: self.load(),
            warn: false,
        }
    }
}

/// What a launch does with the last run's tabs (batch-6 T3, F6): the tabs to reopen and whether the
/// title warns that it reopened none.
pub struct Launch {
    /// The tabs to reopen, in the order they were saved; empty when this launch reopens none.
    pub tabs: Vec<String>,
    /// The last run died or was killed, so the title says its tabs stayed closed.
    pub warn: bool,
}

/// A file's modification time, `None` when it is absent or the platform will not say.
/// `Ok(Some)` the lock is ours, `Ok(None)` another instance holds it, `Err` it could not be tried.
pub fn lock(path: &Path) -> Result<Option<std::fs::File>, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("cannot lock {}: {e}", path.display())),
    }
}

/// A saved tab leaves the queue only once its page has opened: a fetch that fails (offline, a dead
/// server) keeps its URL, so the next save still writes it and a later launch restores it. The same
/// rule covers a restore refused at the tab cap (5262006 after-promotion 3), which is why the caller
/// passes the result of the open rather than `true`.
pub fn landed(pending: &mut Vec<String>, url: &str, opened: bool) {
    if !opened {
        return;
    }
    // One open tab claims one saved URL: a session with the same address twice (two tabs on one page) keeps
    // its second copy for the second tab, so a restore never costs a tab (891f99e review 3).
    if let Some(at) = pending.iter().position(|wanted| wanted == url) {
        pending.remove(at);
    }
}

/// How many kept copies of one unreadable session survive: the newest two. They were never pruned, so
/// every unreadable session ever seen stayed on disk for ever (39c12b1 review); two keep the one before
/// the newest for a hand recovery.
const KEPT_UNREADABLE: usize = 2;

/// The `session.unclean*` copies of `path`, oldest generation first: `session.unclean` is generation 0
/// and `session.unclean-N` is `N`.
fn unclean_copies(path: &Path) -> Vec<(usize, PathBuf)> {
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
            let rest = file.strip_prefix(&format!("{name}.unclean"))?;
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

/// Where an unreadable session is kept: `session.unclean`, or one generation past the highest copy
/// already there, so a keep never destroys an earlier one (65be427 after-promotion 3) and the generation
/// order is creation order.
fn next_unclean(path: &Path) -> PathBuf {
    let generation = unclean_copies(path)
        .last()
        .map_or(0, |(generation, _)| generation + 1);
    if generation == 0 {
        return path.with_extension("unclean");
    }
    path.with_extension(format!("unclean-{generation}"))
}

/// Keep only the newest [`KEPT_UNREADABLE`] copies of `path`. Best effort: a copy that cannot be removed
/// costs disk, never the save.
fn prune_unclean(path: &Path) {
    let copies = unclean_copies(path);
    let excess = copies.len().saturating_sub(KEPT_UNREADABLE);
    for (_, old) in copies.into_iter().take(excess) {
        let _ = std::fs::remove_file(old);
    }
}

/// The session file's text, never longer than [`SESSION_MAX_BYTES`]: every URL at or under
/// [`SESSION_URL_MAX_BYTES`] that fits is kept, in order, so the tab order a launch restores is the
/// one that was saved. A URL that does not fit is skipped and the others keep their order, so a long
/// URL loses only its own tab. Empty when no URL fits at all. The tab in `front` is counted among the kept ones.
fn bounded_file(urls: &[String], front: usize) -> String {
    let room = SESSION_MAX_BYTES - if front > 0 { FRONT.len() + 21 } else { 0 };
    let mut text = String::new();
    let mut kept_before = 0;
    for (at, url) in urls.iter().enumerate() {
        if url.len() + 1 > SESSION_URL_MAX_BYTES || text.len() + url.len() + 1 > room {
            continue;
        }
        text.push_str(url);
        text.push('\n');
        kept_before += usize::from(at < front);
    }
    if kept_before > 0 {
        text.insert_str(0, &format!("{FRONT}{kept_before}\n"));
    }
    text
}

/// The session file's bytes, at most [`SESSION_MAX_BYTES`] of them: a file a hand edit or another
/// program left far larger is not read whole at startup. Over the cap the read stops at the last
/// complete line inside it, so a cut cannot leave half a URL that `load` would restore as a different
/// address; a file with no line break in its first [`SESSION_MAX_BYTES`] is refused, and the caller
/// keeps it as a file it cannot use rather than keep half a URL.
fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(SESSION_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > SESSION_MAX_BYTES {
        bytes.truncate(SESSION_MAX_BYTES);
        let Some(end) = bytes.iter().rposition(|byte| *byte == b'\n') else {
            return Err(std::io::ErrorKind::InvalidData.into());
        };
        bytes.truncate(end + 1);
    }
    Ok(bytes)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// The modification time of the newest `*.txt` report in `dir`, `None` when there is none (or it cannot
/// be read). Only reports count: anything else in that directory is not evidence of a crash.
fn newest_report(dir: &Path) -> Option<SystemTime> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "txt"))
        .filter_map(|entry| entry.metadata().ok()?.modified().ok())
        .max()
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

fn is_web_url(line: &str) -> bool {
    Url::parse(line).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|h| !h.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_tmp::TmpDir;

    fn home(tag: &str) -> TmpDir {
        TmpDir::new(&format!("session-{tag}"))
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

    /// The saved session is 0600 in a 0700 directory: it lists every open tab, by URL.
    #[cfg(unix)]
    #[test]
    fn the_session_file_is_private() {
        let home = home("private-session");
        let session = Session::for_data_home(&home);
        session.save(&["https://a.example/".to_owned()]);
        let path = session.path().expect("a data home");
        assert_eq!(mode(path), 0o600, "the session file is 0600");
        assert_eq!(
            mode(path.parent().expect("a parent")),
            0o700,
            "its directory is 0700"
        );
    }

    #[test]
    fn only_web_urls_are_kept_from_a_hand_edited_file() {
        let home = home("filter");
        let session = Session::for_data_home(&home);
        std::fs::create_dir_all(home.join("meowrust")).unwrap();
        std::fs::write(
            session.path().expect("a data home"),
            "file:///etc/passwd\nmeow://start\njavascript:alert(1)\nhttps://ok.example/\n",
        )
        .unwrap();
        assert_eq!(session.load(), vec!["https://ok.example/".to_owned()]);
    }

    /// A file that holds something but no usable URL is not "no session": the next save would write
    /// over it and the tab list would be gone for good. It is moved aside when it is loaded, once, and
    /// the next save leaves the copy alone.
    #[test]
    fn a_session_with_no_usable_url_is_set_aside_before_it_can_be_overwritten() {
        let home = home("garbage");
        let session = Session::for_data_home(&home);
        std::fs::create_dir_all(home.join("meowrust")).unwrap();
        std::fs::write(
            session.path().expect("a data home"),
            "<html>not a session</html>\n",
        )
        .unwrap();

        assert!(session.load().is_empty(), "nothing usable is restored");
        let aside = session
            .path()
            .expect("a data home")
            .with_extension("unclean");
        assert_eq!(
            std::fs::read_to_string(&aside).unwrap(),
            "<html>not a session</html>\n",
            "the file is kept, not deleted"
        );
        assert!(
            !session.path().expect("a data home").exists(),
            "and it is out of the way of the next save"
        );

        assert!(session.load().is_empty(), "a second load is a no-op");
        session.save(&["https://next.example/".to_owned()]);
        assert_eq!(
            std::fs::read_to_string(&aside).unwrap(),
            "<html>not a session</html>\n",
            "the next save did not overwrite the copy"
        );
        assert_eq!(
            std::fs::read_to_string(session.path().expect("a data home")).unwrap(),
            "https://next.example/\n",
            "and the new session was written normally"
        );

        // A file that is there but unreadable (not UTF-8) is kept the same way — and it must not
        // destroy the first copy: every keep gets a name of its own (65be427 after-promotion 3).
        std::fs::write(session.path().expect("a data home"), b"\xff\xfe\x00garbage").unwrap();
        assert!(session.load().is_empty());
        assert_eq!(
            std::fs::read(&aside).unwrap(),
            b"<html>not a session</html>\n".to_vec(),
            "the first kept copy is not replaced"
        );
        assert_eq!(
            std::fs::read(
                session
                    .path()
                    .expect("a data home")
                    .with_extension("unclean-1")
            )
            .unwrap(),
            b"\xff\xfe\x00garbage",
            "an unreadable session is kept under its own name"
        );
    }

    /// The 39c12b1 review: the `session.unclean-N` copies were never pruned, so every unreadable session
    /// ever seen stayed on disk for ever. The two newest are kept; the older ones go.
    #[test]
    fn the_kept_session_copies_are_bounded() {
        let home = home("prune-unclean");
        let session = Session::for_data_home(&home);
        let dir = home.join("meowrust");
        std::fs::create_dir_all(&dir).unwrap();
        let path = session.path().expect("a data home");
        for round in 1..=3 {
            std::fs::write(path, format!("not a session {round}\n")).unwrap();
            assert!(session.load().is_empty(), "nothing is restored");
        }
        let mut kept: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains("unclean"))
            .collect();
        kept.sort();
        assert_eq!(kept.len(), 2, "the older copies are pruned: {kept:?}");
        assert!(
            kept.iter().any(
                |name| std::fs::read_to_string(dir.join(name)).unwrap().trim() == "not a session 3"
            ),
            "the newest copy survives: {kept:?}"
        );
    }

    /// A usable session is left where it is, and an empty file is still "no session" rather than a
    /// corrupt one, so neither is ever moved aside.
    #[test]
    fn a_loadable_or_empty_session_is_not_set_aside() {
        let home = home("keep");
        let session = Session::for_data_home(&home);
        std::fs::create_dir_all(home.join("meowrust")).unwrap();
        std::fs::write(
            session.path().expect("a data home"),
            "https://ok.example/\n",
        )
        .unwrap();
        assert_eq!(session.load(), vec!["https://ok.example/".to_owned()]);
        assert!(
            session.path().expect("a data home").exists(),
            "a usable session stays put"
        );
        assert!(
            !session
                .path()
                .expect("a data home")
                .with_extension("unclean")
                .exists()
        );

        std::fs::write(session.path().expect("a data home"), "\n\n").unwrap();
        assert!(session.load().is_empty());
        assert!(
            session.path().expect("a data home").exists(),
            "an empty file is no session, not a corrupt one"
        );
        assert!(
            !session
                .path()
                .expect("a data home")
                .with_extension("unclean")
                .exists()
        );
    }

    /// An oversized session whose first [`SESSION_MAX_BYTES`] hold no line break would be restored as
    /// the cut itself — half a URL — and that over-long URL is what the next save skips, so saving would
    /// delete the file with the tabs it still held. It is set aside as `session.unclean` instead.
    #[test]
    fn an_oversized_session_with_no_line_break_is_set_aside() {
        let home = home("oversized-no-line-break");
        let session = Session::for_data_home(&home);
        let path = session.path().expect("a data home");
        std::fs::create_dir_all(home.join("meowrust")).unwrap();
        let mut text = String::from("https://a.example/");
        text.push_str(&"x".repeat(SESSION_MAX_BYTES));
        text.push_str("\nhttps://b.example/\n");
        std::fs::write(path, &text).unwrap();

        assert!(session.load().is_empty(), "half a URL is not a tab");
        assert!(
            path.with_extension("unclean").exists(),
            "the file is kept as session.unclean"
        );
    }

    /// Give `path` an explicit modification time, so the comparison under test does not depend on how
    /// fast two writes landed.
    fn set_time(path: &Path, at: SystemTime) {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_times(std::fs::FileTimes::new().set_modified(at))
            .unwrap();
    }

    #[test]
    fn load_keeps_every_saved_tab_past_the_restore_bound() {
        let home = home("many");
        let session = Session::for_data_home(&home);
        let urls: Vec<String> = (0..MAX_TABS + 4)
            .map(|n| format!("https://t{n}.example/"))
            .collect();
        session.save(&urls);
        assert_eq!(session.load(), urls);
    }

    #[test]
    fn the_tab_in_front_is_counted_among_the_kept_ones() {
        let home = home("front");
        let session = Session::for_data_home(&home);
        assert_eq!(session.front(), 0, "no file");
        let long = format!("https://a.example/{}", "x".repeat(SESSION_URL_MAX_BYTES));
        let urls = [&long, "https://b.example/", "https://c.example/"].map(str::to_owned);
        for (front, kept) in [(0, 0), (1, 0), (2, 1), (3, 2), (usize::MAX, 2)] {
            session.save_front(&urls, front);
            assert_eq!(session.load(), urls[1..], "front {front}");
            assert_eq!(session.front(), kept, "front {front}");
        }
    }

    #[test]
    fn a_second_instance_cannot_overwrite_the_owners_session() {
        let home = home("lock");
        let mut owner = Session::for_data_home(&home);
        let guard = owner.try_own();
        assert!(guard.is_some());
        owner.save(&["https://one.example/".to_owned()]);

        let mut second = Session::for_data_home(&home);
        assert!(second.try_own().is_none(), "the lock is already held");
        second.save(&[]);
        second.save(&["https://two.example/".to_owned()]);
        second.mark_running();
        assert!(!second.was_unclean(), "a read-only run leaves no marker");
        assert_eq!(owner.load(), vec!["https://one.example/".to_owned()]);

        drop(guard);
        let mut later = Session::for_data_home(&home);
        assert!(later.try_own().is_some(), "released when the owner ends");
    }

    #[test]
    fn setting_a_session_aside_keeps_its_tabs_but_skips_the_restore() {
        let home = home("aside");
        let session = Session::for_data_home(&home);
        let urls = vec!["https://one.example/".to_owned()];
        session.save(&urls);
        session.set_aside();
        assert!(session.load().is_empty(), "nothing is restored");
        let kept = std::fs::read_to_string(
            session
                .path()
                .expect("a data home")
                .with_extension("unclean"),
        )
        .unwrap();
        assert_eq!(kept, "https://one.example/\n");
        session.set_aside(); // nothing to move: no panic, the backup stays
        assert!(
            session
                .path()
                .expect("a data home")
                .with_extension("unclean")
                .exists()
        );
    }

    #[test]
    fn a_run_marker_left_behind_means_the_last_run_did_not_exit_cleanly() {
        let home = home("marker");
        let session = Session::for_data_home(&home);
        assert!(!session.was_unclean());
        session.mark_running();
        assert!(session.was_unclean(), "a run in progress leaves the marker");
        session.mark_clean();
        assert!(!session.was_unclean(), "an orderly exit removes it");
    }

    #[test]
    fn a_crash_report_newer_than_the_session_holds_it_back() {
        let home = home("crash");
        let session = Session::for_data_home(&home);
        let crashes = home.join("crashes");
        std::fs::create_dir_all(home.join("meowrust")).unwrap();
        std::fs::create_dir_all(&crashes).unwrap();
        let report = crashes.join("2026-12-10T19-34-12Z.txt");
        let base = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);

        // No session to reopen: whatever the reports say, nothing is held back.
        std::fs::write(&report, "a report").unwrap();
        set_time(&report, base);
        assert!(!session.after_crash_in(&crashes));

        std::fs::write(
            session.path().expect("a data home"),
            "https://ok.example/\n",
        )
        .unwrap();
        // A report older than the save is some earlier run's crash, not this one's.
        set_time(
            session.path().expect("a data home"),
            base + std::time::Duration::from_secs(10),
        );
        assert!(!session.after_crash_in(&crashes));

        // Newer than the save: the run that saved the session died after saving it.
        set_time(&report, base + std::time::Duration::from_secs(20));
        assert!(session.after_crash_in(&crashes));

        // Only `*.txt` reports count, and an empty or missing directory is no crash.
        set_time(&report, base);
        std::fs::write(crashes.join("notes.md"), "not a report").unwrap();
        set_time(
            &crashes.join("notes.md"),
            base + std::time::Duration::from_secs(20),
        );
        assert!(!session.after_crash_in(&crashes));
        assert!(!session.after_crash_in(&home.join("nowhere")));
    }
}
