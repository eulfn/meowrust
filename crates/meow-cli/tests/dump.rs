//! The parts of the contract only the real binary shows: the `title:` line and the exit codes.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn meow(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_meow"))
        .args(args)
        .output()
        .expect("spawn meow")
}

/// Cargo's own scratch directory for this package's tests, not a predictable name in the shared `/tmp`
/// that a symlink there could redirect (P2-17).
fn fixture_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&dir).expect("create the target tmpdir");
    dir
}

fn page(name: &str, body: &str) -> PathBuf {
    let path = fixture_dir().join(format!("meow-cli-{}-{name}.html", std::process::id()));
    fs::write(&path, body).expect("write the fixture page");
    path
}

#[test]
fn prints_the_title_once_on_the_last_line() {
    let path = page(
        "titled",
        "<html><head><title> hi there </title></head><body><p>x</p></body></html>",
    );
    let out = meow(&["dump", path.to_str().unwrap()]);
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "exit: {:?}", out.status);
    assert_eq!(stdout.lines().last(), Some("title: hi there"));
    assert_eq!(
        stdout.matches("title:").count(),
        1,
        "printed once:\n{stdout}"
    );
    fs::remove_file(path).ok();
}

#[test]
fn control_characters_in_the_title_are_escaped() {
    let path = page("control", "<title>a\x1b]0;pwned\x07b</title>");
    let out = meow(&["dump", path.to_str().unwrap()]);
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "exit: {:?}", out.status);
    assert_eq!(
        stdout.lines().last(),
        Some("title: a\\u{1b}]0;pwned\\u{7}b")
    );
    fs::remove_file(path).ok();
}

#[test]
fn a_document_without_a_title_prints_none() {
    let path = page("untitled", "<html><body><p>x</p></body></html>");
    let out = meow(&["dump", path.to_str().unwrap()]);
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "exit: {:?}", out.status);
    assert_eq!(stdout.lines().last(), Some("title: (none)"));
    fs::remove_file(path).ok();
}

#[test]
fn a_usage_error_is_one_stderr_line_and_exit_2() {
    for args in [
        vec![],
        vec!["nope", "x"],
        vec!["dump"],
        vec!["dump", "a", "b"],
    ] {
        let out = meow(&args);
        assert_eq!(out.status.code(), Some(2), "args: {args:?}");
        assert!(out.stdout.is_empty(), "args: {args:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr).lines().count(),
            1,
            "args: {args:?}"
        );
    }
}

#[test]
fn an_unreadable_target_exits_1_and_prints_no_tree() {
    let out = meow(&["dump", "/no/such/meow-file.html"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(stderr.starts_with("meow: "), "stderr: {stderr}");
    assert!(
        stderr.contains("/no/such/meow-file.html"),
        "stderr: {stderr}"
    );
}

#[test]
fn fixture_pages_live_under_the_target_tmpdir() {
    let path = page("where", "<p>x</p>");
    assert!(path.starts_with(env!("CARGO_TARGET_TMPDIR")), "{path:?}");
    fs::remove_file(path).ok();
}

/// Nested `<div>`s are the shape that makes html5ever's tree builder quadratic (`docs/KNOWN_ISSUES.md`),
/// so `dump` refuses markup past the depth the window parses before the parse runs. The refusal is one
/// stderr line prefixed `meow: ` and exit 1, and no tree is printed — not even the `title:` line.
#[test]
fn a_page_nested_past_the_limit_is_refused_by_name_and_exits_1() {
    let path = page("deep", &"<div>".repeat(8_300));
    let out = meow(&["dump", path.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "exit: {:?}", out.status);
    assert!(
        out.stdout.is_empty(),
        "a refused page prints no tree:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(stderr.starts_with("meow: "), "stderr: {stderr}");
    assert!(
        stderr.contains("nests more than 8192 levels"),
        "the error names the limit: {stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "one line of stderr: {stderr}");
    fs::remove_file(path).ok();
}

#[test]
fn a_page_at_4000_levels_still_dumps_its_tree() {
    let path = page("deep-but-allowed", &"<div>".repeat(4_000));
    let out = meow(&["dump", path.to_str().unwrap()]);
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "exit: {:?}", out.status);
    assert_eq!(stdout.matches("<div>\n").count(), 4_000, "every level");
    assert!(
        stdout.contains("[depth "),
        "the deepest lines name their depth"
    );
    assert_eq!(stdout.lines().last(), Some("title: (none)"));
    fs::remove_file(path).ok();
}

/// A long page of unclosed siblings is one level, not a deep one: the parser closes each `<p>` on the
/// next, and Mailman indexes, `<select>` menus and tables ship exactly this shape. The guard must not
/// refuse a page the window loads.
#[test]
fn a_long_page_of_unclosed_siblings_still_dumps() {
    let path = page("long-siblings", &"<p>x".repeat(9_000));
    let out = meow(&["dump", path.to_str().unwrap()]);
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "exit: {:?}", out.status);
    assert_eq!(stdout.lines().last(), Some("title: (none)"));
    fs::remove_file(path).ok();
}

/// The shape `docs/KNOWN_ISSUES.md` records for `meow dump`: 64 000 nested `<div>` (704 KB) takes the
/// 0.40.1 tree builder 7.5 s in a release build, minutes in a debug build, and this test runs the debug
/// binary. The guard tokenizes, so the bound is orders of magnitude above the refusal's real cost and
/// still far below the parse it avoids.
#[test]
fn the_known_issues_shape_is_refused_without_the_parse() {
    let path = page("known-issues-deep", &"<div>".repeat(60_000));
    let started = std::time::Instant::now();
    let out = meow(&["dump", path.to_str().unwrap()]);
    let elapsed = started.elapsed();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "exit: {:?}", out.status);
    assert!(out.stdout.is_empty(), "no tree printed");
    assert!(
        stderr.contains("nests more than 8192 levels"),
        "stderr: {stderr}"
    );
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "refused after {elapsed:?}; parsing this page takes minutes"
    );
    fs::remove_file(path).ok();
}
