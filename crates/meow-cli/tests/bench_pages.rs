//! End to end through the real binary on the committed bench pages (R1, R6).
//!
//! The 1 MiB page prints ~53k lines, so everything here captures stdout and asserts on it;
//! nothing echoes the tree.

use std::path::PathBuf;
use std::process::{Command, Output};

fn meow(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_meow"))
        .args(args)
        .output()
        .expect("spawn meow")
}

fn page(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../bench/pages")
        .join(format!("{name}.html"))
}

/// Runs `meow dump <bench page>` and returns its stdout (R1: exit 0, nothing on stderr).
fn dump(name: &str) -> String {
    let out = meow(&["dump", page(name).to_str().unwrap()]);
    assert!(out.status.success(), "dump {name} exit: {:?}", out.status);
    assert!(
        out.stderr.is_empty(),
        "dump {name} wrote to stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("the tree is UTF-8")
}

/// The `N` of an `id="entry-N"` attribute on `line`, if that line carries one.
fn article_index(line: &str) -> Option<usize> {
    let start = line.find("id=\"entry-")? + "id=\"entry-".len();
    let rest = &line[start..];
    rest[..rest.find('"')?].parse().ok()
}

#[test]
fn every_bench_page_dumps_in_document_order_with_its_title() {
    for name in ["small", "medium", "large"] {
        let stdout = dump(name);

        // R6: the title is the last line, on its own, printed exactly once.
        let expected_title = format!("title: meowrust bench: {name}");
        assert_eq!(
            stdout.lines().last(),
            Some(expected_title.as_str()),
            "{name}: last line"
        );
        assert_eq!(
            stdout.matches("title:").count(),
            1,
            "{name}: one title line"
        );
        assert!(stdout.ends_with('\n'), "{name}: tree ends with a newline");

        // R6: two spaces of indent per level, starting at the doctype and the root element.
        assert!(
            stdout.starts_with("  !doctype html\n  <html lang=\"en\">\n"),
            "{name}: doctype and html carry one level of indent"
        );
        assert!(
            stdout.contains("\n    <head>\n"),
            "{name}: head at two levels"
        );
        assert!(
            stdout.contains("\n    <body>\n"),
            "{name}: body at two levels"
        );

        // R6: attributes sit on the tag line, never on a line of their own.
        for line in stdout.lines() {
            if line.contains("=\"") {
                assert!(
                    line.trim_start().starts_with('<'),
                    "{name}: attribute off the tag line: {line}"
                );
            }
        }

        // R6: no whitespace-only text line is produced.
        assert!(
            !stdout.lines().any(|line| line.trim_matches(' ') == "\"\""),
            "{name}: a whitespace-only text node was printed"
        );

        // R6: document order — head before body, and the source's articles appear in order.
        let at = |needle: &str| {
            stdout
                .find(needle)
                .unwrap_or_else(|| panic!("{name}: missing {needle} in output"))
        };
        assert!(
            at("    <head>") < at("    <body>"),
            "{name}: head before body"
        );
        assert!(at("    <body>") < at("<main>"), "{name}: body wraps main");

        let source = std::fs::read_to_string(page(name)).expect("read the fixture page");
        let source_ids: Vec<usize> = source.lines().filter_map(article_index).collect();
        let out_ids: Vec<usize> = stdout.lines().filter_map(article_index).collect();
        assert_eq!(
            out_ids, source_ids,
            "{name}: every source element in source order, none dropped or reordered"
        );
    }
}

#[test]
fn the_large_page_prints_all_its_articles_not_a_prefix() {
    let stdout = dump("large");
    let ids: Vec<usize> = stdout.lines().filter_map(article_index).collect();

    assert!(!ids.is_empty(), "large page has no articles");
    // No gap and no repeat: id N is the (N+1)-th article.
    assert!(
        ids.iter().copied().eq(0..ids.len()),
        "large page article ids are not 0..{}: last {}",
        ids.len(),
        ids.last().unwrap()
    );
    // A truncated dump would be far shorter than the source's article count.
    assert!(
        ids.len() > 100,
        "large page dumped only {} articles",
        ids.len()
    );
}

#[test]
fn the_small_page_carries_its_distinct_content() {
    let stdout = dump("small");

    assert!(stdout.contains("        <h1>\n          \"meowrust bench: small\"\n"));
    assert!(stdout.contains("\n        <table id=\"sample\" class=\"data\">\n"));
    assert!(stdout.contains("\n              <td class=\"cell\">\n"));
    assert!(!stdout.contains("entry-"), "small page has no articles");
}
