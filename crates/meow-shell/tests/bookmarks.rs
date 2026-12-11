//! Bookmarks and history TSVs under a temporary data home, and the local pages generated from
//! them. No window and no network: the generated pages are plain HTML with absolute links.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use meow_shell::build_document;
use meow_shell::nav::{Action, key_action};
use meow_shell::store::{BOOKMARKS_URL, Store};
use winit::keyboard::KeyCode;

/// A throwaway stand-in for $XDG_DATA_HOME.
struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("meow-bookmarks-{}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).expect("create the temp data home");
        Self(dir)
    }

    fn store(&self) -> Store {
        Store::for_data_home(&self.0)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join("meowrust").join(name)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rows(path: &Path) -> Vec<Vec<String>> {
    fs::read_to_string(path)
        .expect("read the TSV")
        .lines()
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

#[test]
fn bookmarks_append_url_title_and_a_unix_time() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://example.com/a", "A <title>");
    store.bookmark("file:///tmp/b.html", "B");

    let rows = rows(&home.file("bookmarks.tsv"));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0][0], "https://example.com/a");
    assert_eq!(rows[0][1], "A <title>");
    assert!(rows[0][2].parse::<u64>().is_ok(), "{:?}", rows[0]);
    assert_eq!(rows[1][0], "file:///tmp/b.html");
}

#[test]
fn the_bookmarks_page_has_absolute_links_and_no_subresources() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://example.com/a", "A <title>");
    store.bookmark("file:///tmp/b.html", "B");

    let html = store.bookmarks_page();
    assert!(html.contains("<a href=\"https://example.com/a\">A &lt;title&gt;</a>"));
    assert!(html.contains("<a href=\"file:///tmp/b.html\">B</a>"));
    for tag in ["<script", "<img", "<link", "@import"] {
        assert!(
            !html.contains(tag),
            "a generated page fetched {tag}: {html}"
        );
    }
    // It is a local, self-contained page: blitz can parse it with no network fetch.
    let doc = build_document(&html, BOOKMARKS_URL, None);
    assert_eq!(doc.query_selector_all("a").unwrap().len(), 2);
}

#[test]
fn history_appends_every_visit_and_shows_the_last_500_newest_first() {
    let home = Home::new();
    let store = home.store();
    for i in 0..502 {
        store.record_visit(&format!("https://example.com/{i}"), &format!("Page {i}"));
    }

    assert_eq!(rows(&home.file("history.tsv")).len(), 502);
    let history = store.history();
    assert_eq!(history.len(), 500);
    assert_eq!(history[0].url, "https://example.com/501");
    assert_eq!(history[499].url, "https://example.com/2");

    let html = store.history_page();
    assert!(
        !html.contains("Page 0<"),
        "page 0 dropped out of the last 500"
    );
    assert!(html.find("Page 501").unwrap() < html.find("Page 500").unwrap());
    for tag in ["<script", "<img", "<link", "@import"] {
        assert!(
            !html.contains(tag),
            "a generated page fetched {tag}: {html}"
        );
    }
}

#[test]
fn a_hostile_title_cannot_break_a_tsv_row_or_inject_markup() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://example.com/x", "tab\there\nnewline <b>&");

    let rows = rows(&home.file("bookmarks.tsv"));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0][1], "tab here newline <b>&");
    let html = store.bookmarks_page();
    assert!(html.contains("&lt;b&gt;") && html.contains("&amp;"));
    assert!(!html.contains("<b>"));
}

#[test]
fn ctrl_d_b_and_h_are_bookmark_keys() {
    let key = |ctrl, code| key_action(false, ctrl, false, false, code, None);
    assert_eq!(key(true, KeyCode::KeyD), Action::Bookmark);
    assert_eq!(key(true, KeyCode::KeyB), Action::ShowBookmarks);
    assert_eq!(key(true, KeyCode::KeyH), Action::ShowHistory);
    assert_eq!(key(false, KeyCode::KeyD), Action::Pass);
    assert_eq!(
        key_action(true, true, false, false, KeyCode::KeyD, None),
        Action::Swallow
    );
}

/// T7 (batch 6): the address bar reads the history file on every keystroke, and a page can add a record
/// per navigation, so the file is capped. Past the cap the oldest records go and the newest stay, and
/// the last write is still a whole record.
#[test]
fn the_history_file_is_capped_and_keeps_the_newest_records() {
    let home = Home::new();
    let store = home.store();
    // About 700 KiB of records: enough to pass the 512 KiB cap twice.
    for i in 0..18_000 {
        store.record_visit(&format!("http://example.test/{i}"), &format!("Page {i}"));
    }
    let path = home.file("history.tsv");
    let len = fs::metadata(&path).expect("history").len();
    assert!(len <= 512 << 10, "history file is {len} bytes");
    let text = fs::read_to_string(&path).expect("history");
    let newest = text.lines().last().expect("the newest record");
    assert!(
        newest.starts_with("http://example.test/17999\t"),
        "the newest visit is kept: {newest}"
    );
    assert!(
        !text.contains("http://example.test/0\t"),
        "the oldest visits are gone"
    );
    // The bound is the file's size, not its line count: after a trim the file grows again until it
    // reaches the cap, so what must hold is that it never passes it and never loses the newest record.
    println!("{} bytes, {} lines", len, text.lines().count());
}

#[test]
fn a_huge_url_is_not_recorded_so_the_history_stays_cheap_to_read() {
    // T7: records are bounded by count, so each one must be bounded by size too.
    let home = Home::new();
    let store = home.store();
    store.record_visit(
        &format!("http://example.test/{}", "a".repeat(60_000)),
        "huge",
    );
    store.record_visit("http://example.test/ok", "ok");
    let history = store.history();
    assert_eq!(history.len(), 1, "{history:?}");
    assert_eq!(history[0].url, "http://example.test/ok");
}
