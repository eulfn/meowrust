//! The URLs of the last run's open tabs, one per line, so a restart or a crash reopens them (T3).
//! The caller decides what goes in ([`Navigator::restore_url`](crate::nav::Navigator::restore_url)):
//! only an `http`/`https` URL reached by GET, never a form POST's result and never a local file. The
//! file holds URLs, never page content.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use meow_nav::Url;

/// Most tabs a launch restores. A bound on the startup fetches a crash could leave behind; every tab
/// is still saved, so nothing is lost from the file.
pub const MAX_TABS: usize = 16;

const SESSION_FILE: &str = "session";

/// Exists while a run is in progress (F1): a launch that finds it knows the last run was killed by a
/// signal or the OOM killer, which write no crash report.
const RUNNING_FILE: &str = "running";

/// `$XDG_DATA_HOME/meowrust/session` (or the data home a test gives it).
pub struct Session {
    path: PathBuf,
}

impl Session {
    pub fn new() -> Self {
        Self::for_data_home(crate::store::data_home())
    }

    pub fn for_data_home(home: impl AsRef<Path>) -> Self {
        Self {
            path: home.as_ref().join("meowrust").join(SESSION_FILE),
        }
    }

    /// The saved path, for a test that checks what was written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Write `urls` atomically: a temp file beside the target, renamed over it, so a crash while
    /// writing leaves the previous session whole instead of a truncated one. An empty list removes
    /// the file, so a launch with no session opens the start page. A write failure is reported and
    /// ignored: losing the session must never take the window down.
    pub fn save(&self, urls: &[String]) {
        if urls.is_empty() {
            let _ = std::fs::remove_file(&self.path);
            return;
        }
        let Some(dir) = self.path.parent() else {
            return;
        };
        let mut text = String::new();
        for url in urls {
            text.push_str(url);
            text.push('\n');
        }
        let tmp = self.path.with_extension("tmp");
        let result = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, &self.path));
        if let Err(error) = result {
            eprintln!("meow-shell: cannot save the session: {error}");
        }
    }

    /// The saved URLs, in order. A missing, empty, unreadable or corrupt file is no session (`[]`):
    /// a bad file must never stop the window opening. Every line is re-checked as an `http`/`https`
    /// URL, so a hand-edited file cannot make the shell open a local path or an internal page.
    pub fn load(&self) -> Vec<String> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return vec![];
        };
        text.lines()
            .map(str::trim)
            .filter(|line| is_web_url(line))
            .take(MAX_TABS)
            .map(str::to_owned)
            .collect()
    }

    fn running_path(&self) -> PathBuf {
        self.path.with_file_name(RUNNING_FILE)
    }

    /// Whether the last run never reached [`mark_clean`](Self::mark_clean). Call it before
    /// [`mark_running`](Self::mark_running). shortcut: two windows at once share the one marker, so the first
    /// to exit clears it and a kill of the other is missed; a pid per marker would fix that.
    pub fn was_unclean(&self) -> bool {
        self.running_path().exists()
    }

    /// Leave the marker: this run is in progress. A write failure is reported and ignored.
    pub fn mark_running(&self) {
        let path = self.running_path();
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
        let _ = std::fs::remove_file(self.running_path());
    }

    /// Whether the last run crashed, judged from what it left on disk (batch-6 T3): a crash report
    /// written after the session was saved means the run that saved it died — most likely on one of its
    /// own tabs, which is exactly what reopening them would do again. A session saved after a crash is
    /// newer than every report, so the next clean launch restores normally.
    pub fn after_crash(&self) -> bool {
        match crate::crash::crashes_dir() {
            Some(dir) => self.after_crash_in(&dir),
            None => false,
        }
    }

    /// [`after_crash`](Self::after_crash) against a given report directory, so a test (and a caller
    /// that already resolved it) does not depend on the process environment.
    pub fn after_crash_in(&self, crashes: &Path) -> bool {
        let Some(saved) = modified(&self.path) else {
            // No session on disk: a crash report has nothing to hold back.
            return false;
        };
        newest_report(crashes).is_some_and(|report| report > saved)
    }
}

/// A file's modification time, `None` when it is absent or the platform will not say.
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

    fn home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("meow-session-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn only_web_urls_are_kept_from_a_hand_edited_file() {
        let home = home("filter");
        let session = Session::for_data_home(&home);
        std::fs::create_dir_all(home.join("meowrust")).unwrap();
        std::fs::write(
            session.path(),
            "file:///etc/passwd\nmeow://start\njavascript:alert(1)\nhttps://ok.example/\n",
        )
        .unwrap();
        assert_eq!(session.load(), vec!["https://ok.example/".to_owned()]);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Give `path` an explicit modification time, so the comparison under test does not depend on how
    /// fast two writes landed.
    fn set_time(path: &Path, at: SystemTime) {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_times(std::fs::FileTimes::new().set_modified(at))
            .unwrap();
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
        let _ = std::fs::remove_dir_all(&home);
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

        std::fs::write(session.path(), "https://ok.example/\n").unwrap();
        // A report older than the save is some earlier run's crash, not this one's.
        set_time(session.path(), base + std::time::Duration::from_secs(10));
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
        let _ = std::fs::remove_dir_all(&home);
    }
}
