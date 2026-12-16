//! R22 end to end: the page's own encoding decides how the tree prints.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn meow(target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_meow"))
        .args(["dump", target])
        .output()
        .expect("spawn meow")
}

fn page(name: &str, bytes: &[u8]) -> PathBuf {
    // Cargo's scratch directory, not the shared `/tmp` (P2-17).
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&dir).expect("create the target tmpdir");
    let path = dir.join(format!(
        "meow-cli-encoding-{}-{name}.html",
        std::process::id()
    ));
    fs::write(&path, bytes).expect("write the fixture page");
    path
}

#[test]
fn a_windows_1252_page_prints_cafe_and_keeps_the_title_line() {
    let path = page(
        "cp1252",
        b"<html><head><title>menu</title><meta charset=\"windows-1252\"></head>\
<body><p>caf\xE9</p></body></html>",
    );

    let out = meow(path.to_str().unwrap());
    let stdout = String::from_utf8(out.stdout).expect("the tree is UTF-8");

    assert!(out.status.success(), "exit: {:?}", out.status);
    assert!(stdout.contains("\"café\""), "decoded text:\n{stdout}");
    assert_eq!(stdout.lines().last(), Some("title: menu"));
    fs::remove_file(path).ok();
}

#[test]
fn undeclared_windows_1252_bytes_print_the_replacement_character() {
    let (tree, _) =
        meow_cli::tree(b"<html><body><p>caf\xE9</p></body></html>").expect("a shallow page parses");
    assert!(tree.contains("caf\u{FFFD}"), "tree:\n{tree}");
}

#[test]
fn an_unknown_charset_label_still_exits_zero() {
    let path = page(
        "unknown",
        b"<html><body><meta charset=\"frobnicate\"><p>x</p></body></html>",
    );

    let out = meow(path.to_str().unwrap());

    assert!(out.status.success(), "exit: {:?}", out.status);
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::remove_file(path).ok();
}
