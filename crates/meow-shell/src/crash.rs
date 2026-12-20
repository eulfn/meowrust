//! Crash reports (D54): when the shell panics, the panic hook writes one text file under
//! `$XDG_STATE_HOME/meowrust/crashes/` — the message, the location, a backtrace, every tab's URL and
//! the crate version — and prints its path, so a field report can carry it.
//!
//! Panic safety, since this runs while the process is already unwinding (and the shell's hook then
//! exits without unwinding at all):
//!
//! * Nothing here may panic, and [`catch_unwind`] does not make that optional: `record` is called *from*
//!   the panic hook, and a panic raised while a hook runs is `panicked while processing panic`, which std
//!   turns into an abort before any `catch_unwind` can see it (N3). The wrapper covers the other caller —
//!   a test, or code that calls `record` outside a panic — where a panic becomes `None` instead of
//!   unwinding into that caller. So: no `unwrap`, no `expect`, and no panic of our own; a report that
//!   cannot be written costs the report, not the message.
//! * The tab list is behind a `Mutex` read with `try_lock`, so a panic that happens *inside* a tab
//!   update (the only writer) reports "unavailable" instead of deadlocking the hook on a lock this
//!   thread already holds.
//! * A panic whose cause is memory exhaustion may well fail to allocate the report — accepted: the
//!   backtrace is captured with [`Backtrace::force_capture`] anyway, which is what a normal crash
//!   needs, and nothing here tries to reserve memory or to be an allocator failure path.

use std::fmt::Write as _;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The crate's version, as cargo wrote it into the binary.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where reports go: `$XDG_STATE_HOME/meowrust/crashes`, or the spec's `~/.local/state` fallback.
/// `None` when neither names an absolute directory (S1): a relative `XDG_STATE_HOME` is ignored like
/// any other, and a crash report must not land in the working directory.
pub fn crashes_dir() -> Option<PathBuf> {
    let state = crate::store::dir_from_env("XDG_STATE_HOME", ".local/state")?;
    Some(state.join("meowrust").join("crashes"))
}

/// Every tab's URL as of the last title refresh, one line each, in the shape [`tab_line`] writes.
/// The shell replaces the whole list whenever a tab or a navigation changes, so what a panic reads
/// is the most recent state rather than a live view (there is no way to ask the window from a hook).
static TAB_URLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// One line of the report's tab list: `[2*] https://example.com/`. The userinfo, the query and the
/// fragment are left out: a report is a file a user may hand to someone else, and a password, a search
/// or a token there comes from what they typed or the site put in it. `Tabs::urls` and the shell's
/// first page both use it, so the report's two sources agree on the shape.
pub fn tab_line(index: usize, active: bool, url: &str) -> String {
    // Stripped before the query and fragment, because the authority comes first in the URL: a
    // `https://user:pass@host/` line would otherwise carry the password. A URL that does not parse —
    // the placeholder for a tab with no page, a `data:` URL's payload — is written as it came.
    let bare = meow_nav::Url::parse(url)
        .map(meow_nav::without_userinfo)
        .map_or_else(|_| url.to_owned(), |url| url.to_string());
    let bare = bare.split(['?', '#']).next().unwrap_or(bare.as_str());
    format!("[{index}{}] {bare}", if active { "*" } else { "" })
}

/// Record the current tab URLs. Called on every title refresh; a failure to lock (a poisoned mutex,
/// after a panic inside a tab update) keeps the previous list rather than losing it.
pub fn remember(urls: &[String]) {
    if let Ok(mut slot) = TAB_URLS.lock() {
        slot.clear();
        slot.extend_from_slice(urls);
    }
}

/// The recorded tab URLs, or `None` while another thread holds the lock — including the panic thread
/// itself, if the panic happened inside [`remember`].
fn remembered() -> Option<Vec<String>> {
    TAB_URLS.try_lock().ok().map(|slot| slot.clone())
}

/// Most reports kept in the crashes directory: a crash loop must not fill the disk, and
/// `Session::after_crash` reads this directory on every start.
pub const KEEP_REPORTS: usize = 20;

/// Longest a message, location or tab line may be in a report. Tab URLs come from pages, and so can a
/// panic message that quotes one.
const MAX_FIELD: usize = 2048;

/// Most tab lines in a report, and the longest backtrace kept.
const MAX_TABS: usize = 100;
const MAX_BACKTRACE: usize = 64 * 1024;

/// `s` cut to at most `max` bytes on a character boundary, with a marker when it was cut.
fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}... [cut, {} bytes]", &s[..end], s.len())
}

/// `2026-12-10T19:34:12Z` for `secs` since the Unix epoch: UTC, no dependency (`CONTRIBUTING.md`: a new
/// one needs a finding) and nothing locale- or timezone-dependent to get wrong.
pub fn utc_stamp(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let (hour, minute, second) = (rest / 3_600, rest % 3_600 / 60, rest % 60);
    // Howard Hinnant's civil_from_days, the inverse of days_from_civil.
    let shifted = days as i64 + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// The file name for a stamp: colons would make it awkward to type into a shell.
fn file_name(stamp: &str) -> String {
    format!("{}.txt", stamp.replace(':', "-"))
}

/// One report's whole text. Pure, so the hook and the tests see exactly the same bytes.
///
/// `urls` is `None` when the tab list could not be read (see the module doc) and `Some(&[])` when it
/// was readable but empty, which are different things to whoever reads the report.
pub fn report_text(
    message: &str,
    location: Option<&str>,
    urls: Option<&[String]>,
    backtrace: &str,
    stamp: &str,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "meow-shell crash report");
    let _ = writeln!(out, "version: {VERSION}");
    let _ = writeln!(out, "when: {stamp}");
    let _ = writeln!(
        out,
        "where: {}",
        clip(location.unwrap_or("unknown"), MAX_FIELD)
    );
    let _ = writeln!(out, "message: {}", clip(message, MAX_FIELD));
    match urls {
        None => {
            let _ = writeln!(
                out,
                "tabs: unavailable (the panic happened during a tab update)"
            );
        }
        Some([]) => {
            let _ = writeln!(out, "tabs: none recorded yet");
        }
        Some(urls) => {
            let _ = writeln!(out, "tabs: {}", urls.len());
            for url in urls.iter().take(MAX_TABS) {
                let _ = writeln!(out, "{}", clip(url, MAX_FIELD));
            }
            if urls.len() > MAX_TABS {
                let _ = writeln!(out, "... {} more tabs", urls.len() - MAX_TABS);
            }
        }
    }
    // A backtrace is optional data from the runtime: `force_capture` is asked for one, but a build
    // with no debug info prints what it has, which may be little.
    let _ = writeln!(out, "backtrace:");
    let _ = writeln!(out, "{}", clip(backtrace, MAX_BACKTRACE));
    out
}

/// Write `text` as a new report in `dir`, creating it if needed, and return the file's path.
///
/// `stamp` is the report's own time, passed in so the file name and the `when:` line inside it are the
/// same instant: reading the clock twice can straddle a second boundary and label one crash twice.
/// The name is that timestamp, so two crashes in the same second must not overwrite each other: the
/// second one gets `-<pid>` appended. Never destructive: an existing file is left alone.
pub fn write_into(dir: &Path, text: &str, stamp: &str) -> std::io::Result<PathBuf> {
    crate::store::ensure_dir(dir)?;
    let name = file_name(stamp);
    let path = dir.join(&name);
    // A second crash in the same second gets `-<pid>`, and a third `-<pid>-1`, so none overwrites another.
    let mut path = path;
    let mut taken = 0;
    while path.exists() {
        let suffix = if taken == 0 {
            String::new()
        } else {
            format!("-{taken}")
        };
        path = dir.join(format!(
            "{}-{}{suffix}.txt",
            name.trim_end_matches(".txt"),
            std::process::id()
        ));
        taken += 1;
    }
    // The report is private like the rest of the profile: 0600, in a 0700 directory. It holds the panic
    // message, its location and every tab's URL.
    crate::store::write_private(&path, text.as_bytes())?;
    prune(dir, &path, KEEP_REPORTS);
    Ok(path)
}

/// Keep the newest `keep` reports in `dir`, `just_written` always among them. Only regular `*.txt` files
/// count: a symlink is never followed (`symlink_metadata`) and anything else in the directory is left
/// alone. Newest is by modified time, then by name, because a report's name starts with its UTC stamp and
/// a filesystem's clock may not tell two crashes of one second apart. A failure to delete is silent.
fn prune(dir: &Path, just_written: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut reports: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path != just_written && path.extension().is_some_and(|ext| ext == "txt"))
        .filter_map(|path| {
            let meta = std::fs::symlink_metadata(&path).ok()?;
            meta.file_type()
                .is_file()
                .then_some((meta.modified().ok()?, path))
        })
        .collect();
    reports.sort_by(|a, b| b.cmp(a));
    for (_, old) in reports.into_iter().skip(keep.saturating_sub(1)) {
        let _ = std::fs::remove_file(old);
    }
}

/// [`write_into`] in the standard place; `None` when there is no state directory to use.
pub fn write(text: &str, stamp: &str) -> Option<PathBuf> {
    let dir = crashes_dir()?;
    write_into(&dir, text, stamp).ok()
}

fn seconds_since_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// What the panic hook calls: capture a backtrace, take the recorded tab URLs and write the report.
/// `None` when no report could be written — no state directory, no permission, or a failure inside
/// this function itself. It must never panic: called from the hook, a second panic aborts the process,
/// which the `catch_unwind` inside cannot prevent (see the module doc).
pub fn record(message: &str, location: Option<&str>) -> Option<PathBuf> {
    catch_unwind(|| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let urls = remembered();
        let stamp = utc_stamp(seconds_since_epoch());
        let text = report_text(
            message,
            location,
            urls.as_deref(),
            &backtrace.to_string(),
            &stamp,
        );
        write(&text, &stamp)
    })
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_tmp::TmpDir;

    #[test]
    fn the_stamp_is_utc_and_needs_no_dependency() {
        assert_eq!(utc_stamp(0), "1970-01-01T00:00:00Z");
        // 2026-01-01T00:00:00Z, a leap day, and a second inside a day.
        assert_eq!(utc_stamp(1_767_225_600), "2026-01-01T00:00:00Z");
        assert_eq!(utc_stamp(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(utc_stamp(1_767_225_601), "2026-01-01T00:00:01Z");
        assert_eq!(utc_stamp(86_399), "1970-01-01T23:59:59Z");
    }

    #[test]
    fn a_report_carries_the_version_the_place_the_urls_and_the_backtrace() {
        let urls = vec![
            tab_line(1, false, "https://example.com/"),
            tab_line(2, true, "file:///tmp/page.html"),
        ];
        let text = report_text(
            "boom",
            Some("src/main.rs:88:9"),
            Some(&urls),
            "   0: meow_shell::run",
            "2026-12-10T19:34:12Z",
        );
        assert!(text.contains(&format!("version: {VERSION}")), "{text}");
        assert!(text.contains("when: 2026-12-10T19:34:12Z"), "{text}");
        assert!(text.contains("where: src/main.rs:88:9"), "{text}");
        assert!(text.contains("message: boom"), "{text}");
        assert!(text.contains("tabs: 2"), "{text}");
        assert!(text.contains("[1] https://example.com/"), "{text}");
        assert!(text.contains("[2*] file:///tmp/page.html"), "{text}");
        assert!(text.contains("backtrace:\n   0: meow_shell::run"), "{text}");

        // The two empty cases are told apart, and a missing location says so.
        let none = report_text("boom", None, None, "", "2026-12-10T19:34:12Z");
        assert!(none.contains("tabs: unavailable"), "{none}");
        assert!(none.contains("where: unknown"), "{none}");
        let empty = report_text("boom", None, Some(&[]), "", "2026-12-10T19:34:12Z");
        assert!(empty.contains("tabs: none recorded yet"), "{empty}");
    }

    #[test]
    fn the_tab_list_round_trips_and_the_file_name_has_no_colons() {
        remember(&[tab_line(1, true, "https://a.example/")]);
        assert_eq!(
            remembered(),
            Some(vec!["[1*] https://a.example/".to_owned()])
        );
        // The next refresh replaces the list; a stale second tab must not survive.
        remember(&[tab_line(1, true, "https://b.example/")]);
        assert_eq!(
            remembered(),
            Some(vec!["[1*] https://b.example/".to_owned()])
        );
        assert_eq!(
            file_name("2026-12-10T19:34:12Z"),
            "2026-12-10T19-34-12Z.txt"
        );
    }

    #[test]
    fn writing_goes_into_the_given_directory_once_per_call() {
        let dir = TmpDir::new("crash-write");

        let stamp = "2026-12-10T19:34:12Z";
        let first = write_into(&dir, "first\n", stamp).expect("first report");
        assert_eq!(std::fs::read_to_string(&first).expect("read"), "first\n");
        assert!(first.starts_with(&dir), "{first:?} is inside {dir:?}");
        assert_eq!(
            first.file_name().and_then(|n| n.to_str()),
            Some("2026-12-10T19-34-12Z.txt"),
            "the file name is the report's own stamp"
        );

        // A second report in the same second must not overwrite the first.
        let second = write_into(&dir, "second\n", stamp).expect("second report");
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).expect("read"), "first\n");
        assert_eq!(std::fs::read_to_string(&second).expect("read"), "second\n");
        let reports = std::fs::read_dir(&dir).expect("list").count();
        assert_eq!(reports, 2, "two crashes, two files");
    }

    #[test]
    fn the_state_directory_follows_xdg_or_the_home_fallback() {
        // `crashes_dir` reads the process environment, which the tests share: this case only checks
        // the shape of the answer on this machine, and the child-process test in
        // `tests/crash_report.rs` checks the `XDG_STATE_HOME` resolution for real.
        if let Some(dir) = crashes_dir() {
            assert!(dir.is_absolute(), "{dir:?}");
            assert!(dir.ends_with("meowrust/crashes"), "{dir:?}");
        }
    }
}
