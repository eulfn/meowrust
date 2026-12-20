//! D54: a panicking child leaves exactly one crash report, and the report names the tab's URL.
//!
//! Both cases spawn the real binary, so what they check is the whole path — the panic hook, the
//! report on disk and the `meow-shell: …` lines a user would paste into a bug report. `XDG_STATE_HOME`
//! points at a temporary directory, so nothing is written to the machine's own state directory, and
//! the child panics before the adapter probe, so neither case needs a GPU or a compositor.
//!
//! The child is made to panic by `MEOW_SHELL_PANIC`, which is compiled into debug builds only (N3),
//! so a release test run has no trigger to drive: the cases below are compiled out there.

#![cfg(debug_assertions)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

mod common;

use common::TmpDir;

const BIN: &str = env!("CARGO_BIN_EXE_meow-shell");

/// An absolute fixture path, so the child is not sensitive to the test's working directory.
fn fixture(relative: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
        .to_str()
        .expect("UTF-8 fixture path")
        .to_owned()
}

/// A fresh `XDG_STATE_HOME` per case, under the scratch temp dir.
fn state_dir(name: &str) -> TmpDir {
    TmpDir::new(&format!("crash-{name}"))
}

fn reports_in(state: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(state.join("meowrust").join("crashes"))?
        .map(|entry| entry.expect("dir entry").path())
        .collect::<Vec<_>>();
    paths.sort();
    Ok(paths)
}

/// Runs the binary with no display and the test's panic trigger, returning its output and how long
/// it took: `cargo test` has no timeout, so a removed hook would otherwise wedge the suite.
fn panicking_child(state: Option<&Path>) -> (Output, Duration) {
    let page = fixture("bench/pages/small.html");
    let mut command = Command::new(BIN);
    command
        .args(["--frames", "1", &page])
        .env("MEOW_SHELL_PANIC", "the test asked for this panic")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("XDG_SESSION_TYPE")
        // The adapter probe reads these, and the panic fires before it; clearing them keeps the
        // machine's own environment out of the result either way.
        .env_remove("WGPU_BACKEND")
        .env_remove("WGPU_ADAPTER_NAME");
    match state {
        Some(dir) => {
            command.env("XDG_STATE_HOME", dir);
        }
        None => {
            command.env_remove("XDG_STATE_HOME").env_remove("HOME");
        }
    }
    let started = Instant::now();
    let output = command.output().expect("spawn meow-shell");
    (output, started.elapsed())
}

#[test]
fn a_panicking_child_leaves_one_report_naming_the_url() {
    let state = state_dir("report");
    let (output, elapsed) = panicking_child(Some(state.path()));
    let stderr = String::from_utf8_lossy(&output.stderr);

    // The hook exits 1 (R28), which is also the "window cannot start" code — never 101, never a
    // signal. `code()` is `None` when a signal killed the process, so its absence is its own check.
    assert!(
        elapsed < Duration::from_secs(5),
        "the child must not hang, took {elapsed:?}"
    );
    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(
        stderr.contains("meow-shell: the test asked for this panic"),
        "the payload still reaches stderr: {stderr}"
    );

    let reports = reports_in(&state).expect("the crashes directory exists");
    assert_eq!(reports.len(), 1, "exactly one report: {reports:?}");
    let report_path = &reports[0];

    // The name is the UTC time of the crash, and the hook prints exactly that path.
    let name = report_path
        .file_name()
        .and_then(|name| name.to_str())
        .expect("UTF-8 report name");
    assert_eq!(name.len(), 24, "YYYY-MM-DDTHH-MM-SSZ.txt: {name}");
    assert!(name.ends_with("Z.txt") && !name.contains(':'), "{name}");
    assert!(
        stderr.contains(&format!(
            "meow-shell: crash report {}",
            report_path.display()
        )),
        "the hook prints the report's path: {stderr}"
    );

    let report = fs::read_to_string(report_path).expect("read the report");
    let stamp = name.trim_end_matches(".txt");
    let when = format!("{}T{}Z", &stamp[..10], stamp[11..19].replace('-', ":"));
    assert!(
        report.contains(&format!("when: {when}")),
        "the report and the file name are the same instant: {report}"
    );
    assert!(
        report.contains(&format!("version: {}", env!("CARGO_PKG_VERSION"))),
        "{report}"
    );
    assert!(
        report.contains("where: crates/meow-shell/src/main.rs:"),
        "the panic's location: {report}"
    );
    assert!(
        report.contains("message: the test asked for this panic"),
        "{report}"
    );
    // The tab that was open, as a URL: the fixture's path, which the navigator made absolute.
    assert!(report.contains("tabs: 1"), "{report}");
    assert!(
        report.contains("[1*] file://") && report.contains("small.html"),
        "the tab's URL: {report}"
    );
    let backtrace = report
        .split_once("backtrace:\n")
        .expect("a backtrace section")
        .1;
    assert!(
        !backtrace.trim().is_empty(),
        "force_capture must leave a backtrace: {report}"
    );
}

#[test]
fn with_nowhere_to_write_the_hook_still_exits_1() {
    // No `XDG_STATE_HOME` and no `HOME`: there is no state directory to use, so the report cannot be
    // written. That must cost the report only — the payload, the exit code and the tab URLs are
    // untouched, which is the panic-safety half of D54.
    let (output, elapsed) = panicking_child(None);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        elapsed < Duration::from_secs(5),
        "the child must not hang, took {elapsed:?}"
    );
    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(
        stderr.contains("meow-shell: the test asked for this panic"),
        "{stderr}"
    );
    assert!(
        stderr.contains("meow-shell: could not write a crash report"),
        "{stderr}"
    );
}

#[test]
fn only_the_newest_twenty_reports_are_kept_and_other_files_are_left_alone() {
    use meow_shell::crash::{KEEP_REPORTS, utc_stamp, write_into};

    let dir = TmpDir::new("crash-cap");
    fs::write(dir.join("notes.md"), "not a report").expect("notes");
    #[cfg(unix)]
    {
        // A `.txt` symlink is not a regular file: it is neither counted nor deleted, nor followed.
        let outside = dir.join("outside-target");
        fs::write(&outside, "keep me").expect("target");
        std::os::unix::fs::symlink(&outside, dir.join("link.txt")).expect("symlink");
    }

    let base = 1_767_225_600;
    let mut written = Vec::new();
    for i in 0..25 {
        let stamp = utc_stamp(base + i);
        written.push(write_into(&dir, &format!("report {i}\n"), &stamp).expect("report"));
    }

    let kept: Vec<&PathBuf> = written.iter().filter(|path| path.exists()).collect();
    assert_eq!(kept.len(), KEEP_REPORTS, "{kept:?}");
    assert!(written[24].exists(), "the newest report is kept");
    assert!(!written[0].exists(), "the oldest report is gone");
    assert!(
        written[5].exists() && !written[4].exists(),
        "the cut is at the twentieth newest"
    );
    assert_eq!(
        fs::read_to_string(dir.join("notes.md")).unwrap(),
        "not a report"
    );
    #[cfg(unix)]
    {
        assert!(
            dir.join("link.txt").symlink_metadata().is_ok(),
            "the symlink stays"
        );
        assert_eq!(
            fs::read_to_string(dir.join("outside-target")).unwrap(),
            "keep me"
        );
    }
}

#[test]
fn one_report_is_bounded_whatever_a_page_put_in_it() {
    use meow_shell::crash::report_text;

    let huge = "A".repeat(1_000_000);
    let urls: Vec<String> = (0..1000)
        .map(|i| format!("[{i}] https://x.example/{huge}"))
        .collect();
    let text = report_text(
        &huge,
        Some(&huge),
        Some(&urls),
        &huge,
        "2026-12-10T19:34:12Z",
    );
    assert!(text.len() < 300_000, "{} bytes", text.len());
    assert!(text.contains("more tabs"), "the tab list is cut");
    assert!(
        text.contains("[cut, 1000000 bytes]"),
        "a long field says it was cut"
    );
    // A cut never splits a character.
    let wide = "é".repeat(3000);
    let text = report_text(&wide, None, None, "", "2026-12-10T19:34:12Z");
    assert!(text.contains("message: é"), "{}", &text[..80]);
}

/// A report is a file a user may paste into a bug report, so a tab's line leaves out the query and
/// the fragment: a search or a token in them comes from what the user typed or the site put in it.
#[test]
fn a_tab_line_leaves_out_the_query_and_the_fragment() {
    use meow_shell::crash::tab_line;

    assert_eq!(
        tab_line(2, true, "https://example.com/search?q=secret#results"),
        "[2*] https://example.com/search"
    );
    assert_eq!(
        tab_line(0, false, "https://example.com/a#frag"),
        "[0] https://example.com/a"
    );
    assert_eq!(
        tab_line(1, false, "https://example.com/a?x=1"),
        "[1] https://example.com/a"
    );
    assert_eq!(
        tab_line(3, false, "https://example.com/a"),
        "[3] https://example.com/a"
    );
    // A password in the authority is data the user typed, and a report may be pasted in public.
    assert_eq!(
        tab_line(4, false, "https://user:pass@example.com/a?q=1#f"),
        "[4] https://example.com/a"
    );
}
