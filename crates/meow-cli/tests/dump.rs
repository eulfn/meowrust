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
