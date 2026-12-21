//! Bookmarks and history TSVs under a temporary data home, and the local pages generated from
//! them. No window and no network: the generated pages are plain HTML with absolute links.

use std::fs;
use std::path::{Path, PathBuf};

use meow_shell::build_document;
use meow_shell::nav::{Action, key_action};
use meow_shell::store::{BOOKMARKS_URL, Store};
use winit::keyboard::KeyCode;

mod common;

use common::TmpDir;

/// A throwaway stand-in for $XDG_DATA_HOME.
struct Home(TmpDir);

impl Home {
    fn new() -> Self {
        Self(TmpDir::new("bookmarks"))
    }

    fn store(&self) -> Store {
        Store::for_data_home(self.0.path())
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.path().join("meowrust").join(name)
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

/// Ctrl+Shift+B removes the current page's bookmark; plain Ctrl+B still opens the list, and the
/// key is not a page action while the address bar or find is open.
#[test]
fn ctrl_shift_b_is_the_unbookmark_key() {
    assert_eq!(
        key_action(false, true, false, true, KeyCode::KeyB, None),
        Action::Unbookmark
    );
    assert_eq!(
        key_action(false, true, false, false, KeyCode::KeyB, None),
        Action::ShowBookmarks
    );
    assert_eq!(
        key_action(true, true, false, true, KeyCode::KeyB, None),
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

#[test]
fn bookmarking_one_url_three_times_keeps_one_record_with_the_last_title() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://example.com/a", "First");
    store.bookmark("https://example.com/b", "Other");
    store.bookmark("https://example.com/a", "Second");
    store.bookmark("https://example.com/a", "Third");

    let rows = rows(&home.file("bookmarks.tsv"));
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0][0], "https://example.com/b");
    assert_eq!(rows[1][0], "https://example.com/a", "moved to the end");
    assert_eq!(rows[1][1], "Third");
}

/// Two spellings of one address are one bookmark: a save compares the way Ctrl+Shift+B's removal
/// compares, so the record keeps the first spelling, the newest title replaces the old one, and one
/// removal empties the file.
#[test]
fn two_spellings_of_one_address_save_once_and_one_removal_empties_the_file() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://EXAMPLE.com:443/a", "First");
    store.bookmark("https://example.com/a", "Second");

    let file = home.file("bookmarks.tsv");
    let saved = rows(&file);
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert_eq!(
        saved[0][0], "https://EXAMPLE.com:443/a",
        "the spelling that was stored first is the one that stays"
    );
    assert_eq!(
        saved[0][1], "Second",
        "the newest title replaces the old one"
    );

    assert!(store.unbookmark("https://example.com/a").is_some());
    assert!(rows(&file).is_empty(), "{:?}", rows(&file));
}

/// An address that does not parse is stored as text and deduplicated by that exact text: saving the
/// same text twice keeps one record, and a different text is a second one.
#[test]
fn an_address_that_does_not_parse_still_round_trips() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("not a url", "Odd");
    store.bookmark("not a url", "Odd again");
    store.bookmark("still not a url", "Other");

    let saved = rows(&home.file("bookmarks.tsv"));
    assert_eq!(saved.len(), 2, "{saved:?}");
    assert_eq!(saved[0][0], "not a url");
    assert_eq!(
        saved[0][1], "Odd again",
        "the newest title replaces the old one"
    );
    assert_eq!(saved[1][0], "still not a url");
}

/// An address that does not parse is taken out by its exact text, the same match `bookmark` uses,
/// so a record saved as non-URL text is not stuck in the file forever.
#[test]
fn an_unparseable_record_is_removed_by_its_exact_text() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("not a url", "Odd");
    store.bookmark("still not a url", "Other");
    let file = home.file("bookmarks.tsv");
    assert_eq!(rows(&file).len(), 2);

    let removed = store
        .unbookmark("not a url")
        .expect("no unparseable record removed");
    assert_eq!(removed.url, "not a url");
    assert_eq!(removed.title, "Odd");
    let urls: Vec<String> = rows(&file).into_iter().map(|row| row[0].clone()).collect();
    assert_eq!(urls, ["still not a url"]);

    assert!(store.is_bookmarked("still not a url"));
    assert!(!store.is_bookmarked("not a url"));
    assert!(store.unbookmark("absent text").is_none());
    assert_eq!(rows(&file).len(), 1);
}

/// `bookmark` saves a URL with tabs and newlines folded to spaces; `unbookmark` and `is_bookmarked`
/// fold the same way, so text holding a tab is found again instead of staying in the file.
#[test]
fn an_unparseable_record_with_a_tab_is_found_after_its_cells_are_normalised() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("a\tb", "Odd");
    assert_eq!(rows(&home.file("bookmarks.tsv"))[0][0], "a b");
    assert!(store.is_bookmarked("a\tb"));

    let removed = store
        .unbookmark("a\tb")
        .expect("the record saved from 'a\\tb' was not found");
    assert_eq!(removed.url, "a b");
    assert_eq!(removed.title, "Odd");
    assert!(!store.is_bookmarked("a\tb"));
    assert_eq!(rows(&home.file("bookmarks.tsv")).len(), 0);
}

#[test]
fn the_bookmarks_file_keeps_the_newest_5000_records() {
    // 5 999 records already on disk, then one more: 6 000 distinct bookmarks. Writing them one call at a
    // time would rewrite the file 6 000 times; the cut is the same.
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    const T0: u64 = 1_700_000_000;
    let old: String = (0..5999)
        .map(|i| format!("https://example.com/{i}\tPage {i}\t{}\t0\n", T0 + i))
        .collect();
    fs::write(&file, old).unwrap();
    home.store()
        .bookmark("https://example.com/newest", "Newest");

    let rows = rows(&file);
    assert_eq!(rows.len(), 5000);
    assert_eq!(
        rows[0][0], "https://example.com/1000",
        "the oldest 1 000 dropped"
    );
    assert_eq!(rows[4999][0], "https://example.com/newest");
}

#[test]
fn the_bookmarks_file_stays_under_one_mebibyte() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let title = "t".repeat(500);
    let old: String = (0..3000)
        .map(|i| format!("https://example.com/{i}\t{title}\t1700000000\t0\n"))
        .collect();
    fs::write(&file, old).unwrap();
    home.store()
        .bookmark("https://example.com/newest", "Newest");

    let len = fs::metadata(&file).unwrap().len();
    assert!(len <= 1 << 20, "{len} bytes");
    let rows = rows(&file);
    assert!(rows.len() > 1000, "only the oldest go: {}", rows.len());
    assert_eq!(rows.last().unwrap()[0], "https://example.com/newest");
}

#[test]
fn a_corrupt_bookmarks_line_is_dropped_not_copied() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        &file,
        "https://a.test/\tA\t1\t0\ngarbage without cells\nhalf\ta row\nhttps://b.test/\tB\t2\t0\n",
    )
    .unwrap();
    home.store().bookmark("https://c.test/", "C");

    let urls: Vec<String> = rows(&file).into_iter().map(|row| row[0].clone()).collect();
    assert_eq!(
        urls,
        ["https://a.test/", "https://b.test/", "https://c.test/"]
    );
    let tmp = home.file("bookmarks.tsv.tmp");
    assert!(!tmp.exists(), "the temporary file was renamed");
}

/// A bookmarks file holding one byte that is not UTF-8 (a hand edit, a sync tool, a disk error) read as
/// empty, and the next bookmark then rewrote the file with only that record: one Ctrl+D destroyed every
/// saved bookmark. The bytes are decoded lossily now, so the readable records survive, and a file that
/// cannot be read at all is left alone instead of being replaced.
#[test]
fn one_unreadable_byte_does_not_cost_every_saved_bookmark() {
    let home = Home::new();
    let path = home.file("bookmarks.tsv");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"https://one.test/\tOne\t1700000000\t0\n");
    bytes.extend_from_slice(b"https://two.test/\tTwo\t1700000001\t0\n");
    bytes.extend_from_slice(b"https://bad.test/\tBad\xff\t1700000002\t0\n");
    fs::write(&path, bytes).unwrap();

    home.store().bookmark("https://three.test/", "Three");

    let saved = fs::read_to_string(&path).expect("the rewritten file is valid UTF-8");
    assert!(
        saved.contains("https://one.test/"),
        "a saved bookmark was lost: {saved}"
    );
    assert!(
        saved.contains("https://two.test/"),
        "a saved bookmark was lost: {saved}"
    );
    assert!(
        saved.contains("https://three.test/"),
        "the new bookmark is missing: {saved}"
    );

    // A bookmarks path that exists but cannot be read at all (here: a directory) is not an empty file.
    let blocked = Home::new();
    let blocked_path = blocked.file("bookmarks.tsv");
    fs::create_dir_all(&blocked_path).unwrap();
    blocked.store().bookmark("https://four.test/", "Four");
    assert!(
        fs::metadata(&blocked_path).unwrap().is_dir(),
        "an unreadable bookmarks path was replaced by a rewrite"
    );
}

/// The same byte in the history file used to stop the trim — the lossy read is what makes it possible —
/// so a file over the cap stayed over it and grew without bound.
#[test]
fn an_unreadable_byte_does_not_stop_the_history_trim() {
    let home = Home::new();
    let path = home.file("history.tsv");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut bytes = Vec::new();
    for n in 0..14_000 {
        bytes.extend_from_slice(
            format!("https://h{n}.test/\tA title {n}\t1700000000\t0\n").as_bytes(),
        );
    }
    bytes.extend_from_slice(b"https://bad.test/\tBad\xff\t1700000000\t0\n");
    fs::write(&path, &bytes).unwrap();
    assert!(
        bytes.len() as u64 > 512 * 1024,
        "the fixture must be over HISTORY_MAX_BYTES: {} bytes",
        bytes.len()
    );

    home.store().record_visit("https://new.test/", "New");

    let saved = fs::read_to_string(&path).expect("the trimmed file is valid UTF-8");
    assert!(
        saved.lines().count() <= meow_shell::store::HISTORY_LIMIT,
        "the history file was not trimmed: {} lines",
        saved.lines().count()
    );
    assert!(
        saved.contains("https://new.test/"),
        "the newest record was trimmed away"
    );
}

/// The rewrite drops every line the reader skips, so the file that held one is copied aside first:
/// the damaged bytes are still there for the user to recover from, under a name the rewrite never
/// touches.
#[test]
fn a_damaged_line_is_backed_up_before_the_rewrite() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let original = "https://a.test/\tA\t1700000000\t0\n\
                    half\ta cell\n\
                    https://b.test/\tB\t1700000001\t1\n";
    fs::write(&file, original).unwrap();

    home.store().bookmark("https://c.test/", "C");

    let urls: Vec<String> = rows(&file).into_iter().map(|row| row[0].clone()).collect();
    assert_eq!(
        urls,
        ["https://a.test/", "https://b.test/", "https://c.test/"],
        "the two valid records and the new one survive the write"
    );
    let backup = home.file("bookmarks.tsv.bak");
    assert_eq!(
        fs::read(&backup).expect("the backup"),
        original.as_bytes(),
        "the backup is not the file's own bytes"
    );
    let mode = fs::metadata(&backup).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the backup is not private");
}

/// Nothing was lost, so nothing is kept: a clean file writes no backup at all.
#[test]
fn a_clean_bookmarks_file_writes_no_backup() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://a.test/", "A");
    store.bookmark("https://b.test/", "B");

    assert!(
        !home.file("bookmarks.tsv.bak").exists(),
        "a clean file wrote a backup"
    );
}

/// The first damaged write keeps what it lost; a later one must not replace that copy with its own
/// (by then the damage of the first write is no longer anywhere else on disk).
#[test]
fn a_second_damaged_write_keeps_the_first_backup() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let first = "https://a.test/\tA\t1700000000\t0\nbroken\n";
    fs::write(&file, first).unwrap();
    home.store().bookmark("https://b.test/", "B");
    let backup = home.file("bookmarks.tsv.bak");
    assert_eq!(fs::read(&backup).unwrap(), first.as_bytes());

    let second = "https://c.test/\tC\t1700000002\t0\nalso broken\n";
    fs::write(&file, second).unwrap();
    home.store().bookmark("https://d.test/", "D");
    assert_eq!(
        fs::read(&backup).unwrap(),
        first.as_bytes(),
        "the first backup was replaced"
    );
}

/// A byte that is not UTF-8 decodes lossily, so the rewrite would write the replacement character in
/// place of it; the backup is the raw bytes, not the lossy string.
#[test]
fn a_byte_that_does_not_decode_is_backed_up_verbatim() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut original = Vec::new();
    original.extend_from_slice(b"https://a.test/\tA\t1700000000\t0\n");
    original.extend_from_slice(b"\xff\xfe\n");
    fs::write(&file, &original).unwrap();

    home.store().bookmark("https://b.test/", "B");

    assert_eq!(
        fs::read(home.file("bookmarks.tsv.bak")).unwrap(),
        original,
        "the backup is not the file's own bytes"
    );
    let saved = fs::read_to_string(&file).expect("the rewritten file is valid UTF-8");
    assert!(saved.contains("https://a.test/"), "{saved}");
}

#[test]
fn removing_normalised_duplicates_updates_both_pages() {
    let home = Home::new();
    let store = home.store();
    let file = home.file("bookmarks.tsv");
    let backup = home.file("bookmarks.tsv.bak");
    let keep = "https://example.com/a?q=1\tOther\t2\t0\n";
    let original = format!(
        "https://EXAMPLE.com:443/a\tFirst\t1\t0\n{keep}https://example.com/a\tLast\t3\t0\n"
    );
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, &original).unwrap();
    let url = "https://example.com/a";
    let link = format!("href=\"{url}\"");
    assert!(store.bookmarks_page().contains("Ctrl+Shift+B"));
    assert!(store.start_page().contains(&link));

    assert!(store.unbookmark(url).is_some());
    for page in [store.bookmarks_page(), store.start_page()] {
        assert!(!page.contains(&link));
        assert!(!page.contains("EXAMPLE.com"));
        assert!(page.contains("https://example.com/a?q=1"));
    }
    assert_eq!(fs::read(&file).unwrap(), keep.as_bytes());
    assert!(
        !backup.exists(),
        "a removal from a clean file wrote a backup"
    );
    assert!(store.unbookmark(url).is_none());
    assert_eq!(fs::read(&file).unwrap(), keep.as_bytes());
    assert!(store.unbookmark("https://example.com/a?q=1").is_some());
    assert!(
        !backup.exists(),
        "a removal from a clean file wrote a backup"
    );
}

/// Removing one bookmark keeps the other records and rewrites the file; the generated bookmarks
/// page no longer lists the removed URL.
#[test]
fn unbookmarking_one_url_keeps_the_other_and_the_page_drops_it() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://example.com/a", "A <title>");
    store.bookmark("https://example.com/b", "B");

    assert!(
        store.unbookmark("https://example.com/a").is_some(),
        "a bookmark was not removed"
    );

    let rows = rows(&home.file("bookmarks.tsv"));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0][0], "https://example.com/b");
    let html = store.bookmarks_page();
    assert!(
        !html.contains("https://example.com/a"),
        "the removed bookmark is still listed: {html}"
    );
    assert!(html.contains("https://example.com/b"), "{html}");
}

/// A URL that is not bookmarked leaves the file exactly as it is, damaged or not: no rewrite drops
/// the lines the reader skips, and a `bookmarks.tsv.bak` that did not exist must not appear.
#[test]
fn unbookmarking_a_missing_url_leaves_the_file_byte_identical() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let original = "https://a.test/\tA\t1700000000\t0\n\
                    half\ta cell\n\
                    https://b.test/\tB\t1700000001\t1\n";
    fs::write(&file, original).unwrap();
    assert!(
        !home.file("bookmarks.tsv.bak").exists(),
        "the test's home already holds a backup"
    );

    let removed = home.store().unbookmark("https://missing.test/");

    let saved = fs::read(&file).expect("the bookmarks file");
    assert_eq!(saved, original.as_bytes(), "a missing URL rewrote the file");
    assert!(
        !home.file("bookmarks.tsv.bak").exists(),
        "a missing URL wrote a backup"
    );
    assert!(removed.is_none(), "a missing URL reported a removal");
}

/// The rewrite drops every line the reader skips, so unbookmarking from a damaged file copies it
/// aside first, as a bookmark write does.
#[test]
fn unbookmarking_from_a_damaged_file_backs_it_up_first() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let original = "https://a.test/\tA\t1700000000\t0\n\
                    half\ta cell\n\
                    https://b.test/\tB\t1700000001\t1\n";
    fs::write(&file, original).unwrap();

    assert!(home.store().unbookmark("https://a.test/").is_some());

    let urls: Vec<String> = rows(&file).into_iter().map(|row| row[0].clone()).collect();
    assert_eq!(urls, ["https://b.test/"], "only the removed bookmark went");
    let backup = home.file("bookmarks.tsv.bak");
    assert_eq!(
        fs::read(&backup).expect("the backup"),
        original.as_bytes(),
        "the backup is not the file's own bytes"
    );
    let mode = fs::metadata(&backup).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the backup is not private");
}

/// A removal from a clean file must not spend the one `.bak` slot: the file it would copy aside is
/// fine, so the first damaged rewrite after it — a hand edit, a crash, another tool — still keeps the
/// lines it drops. A removal that wrote one left those lines with no copy anywhere.
#[test]
fn a_removal_from_a_clean_file_leaves_the_backup_for_the_damaged_rewrite_after_it() {
    let home = Home::new();
    let store = home.store();
    let file = home.file("bookmarks.tsv");
    let backup = home.file("bookmarks.tsv.bak");
    store.bookmark("https://a.test/", "A");
    store.bookmark("https://b.test/", "B");
    assert!(
        store.unbookmark("https://a.test/").is_some(),
        "no bookmark removed"
    );

    let mut edited = fs::read(&file).expect("the bookmarks file");
    edited.extend_from_slice(b"half\ta cell\n");
    fs::write(&file, &edited).unwrap();
    store.bookmark("https://c.test/", "C");

    let saved = fs::read(&backup).expect("the damaged rewrite wrote no backup");
    assert!(
        String::from_utf8_lossy(&saved).contains("half\ta cell"),
        "the backup does not hold the line the rewrite dropped: {:?}",
        String::from_utf8_lossy(&saved)
    );
    let urls: Vec<String> = rows(&file).into_iter().map(|row| row[0].clone()).collect();
    assert_eq!(urls.len(), 2, "{urls:?}");
    assert!(urls.iter().any(|url| url == "https://c.test/"), "{urls:?}");
}

/// Ctrl+Shift+B's undo, in the store: a removal hands back the record it took — the URL as saved, the
/// title and the time the line had — and `restore` writes that same line back at the place its time
/// names, so the file the undo leaves is the file the removal found. The record it puts back can be
/// removed again, with the same answer.
#[test]
fn a_removal_hands_back_its_record_and_restore_puts_the_line_back_in_its_place() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let original = "https://a.test/\tA\t1700000000\t0\n\
                    https://b.test/\tB\t1700000001\t0\n\
                    https://c.test/\tC\t1700000003\t0\n";
    fs::write(&file, original).unwrap();

    let removed = home
        .store()
        .unbookmark("https://b.test/")
        .expect("no record removed");
    assert_eq!(removed.url, "https://b.test/");
    assert_eq!(removed.title, "B");
    assert_eq!(removed.time, "1700000001");
    let urls = || {
        rows(&file)
            .into_iter()
            .map(|row| row[0].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(urls(), ["https://a.test/", "https://c.test/"]);

    assert!(home.store().restore(removed.clone()), "the restore failed");
    assert_eq!(
        fs::read(&file).unwrap(),
        original.as_bytes(),
        "the undo did not leave the file the removal found"
    );

    let again = home
        .store()
        .unbookmark("https://b.test/")
        .expect("the restored record cannot be removed");
    assert_eq!(again, removed);
}

/// Restoring an old record into a full file can land in the oldest rows the capped writer drops; the
/// restore then reports failure instead of "restored" for a record that is not there.
#[test]
fn restore_reports_failure_when_the_full_file_drops_the_restored_record() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut text = String::new();
    for i in 0..meow_shell::store::BOOKMARKS_MAX {
        text.push_str(&format!(
            "https://b{i}.test/\tB{i}\t{}\t0\n",
            1_700_000_000 + i
        ));
    }
    fs::write(&file, text).unwrap();
    let old = meow_shell::store::Entry {
        url: "https://old.test/".to_owned(),
        title: "Old".to_owned(),
        time: "1600000000".to_owned(),
    };
    let store = home.store();
    assert!(
        !store.restore(old),
        "restore claimed success for a record the full file dropped"
    );
    assert!(!store.is_bookmarked("https://old.test/"));
}

/// A full file has no room for a restored record: the capped writer would drop the oldest *saved*
/// bookmark (or the restored one), so the restore is refused and the file is left as it was.
#[test]
fn restore_into_a_full_file_keeps_every_saved_bookmark() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut text = String::new();
    for i in 0..meow_shell::store::BOOKMARKS_MAX {
        text.push_str(&format!(
            "https://b{i}.test/\tB{i}\t{}\t0\n",
            1_700_000_000 + i
        ));
    }
    fs::write(&file, &text).unwrap();
    let middle = meow_shell::store::Entry {
        url: "https://old.test/".to_owned(),
        title: "Old".to_owned(),
        time: "1700000001".to_owned(),
    };
    let store = home.store();
    assert!(
        !store.restore(middle),
        "restore claimed success when the full file had no room"
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        text,
        "a refused restore rewrote the file"
    );
    assert!(
        store.is_bookmarked("https://b0.test/"),
        "the oldest saved bookmark was dropped"
    );
    assert_eq!(rows(&file).len(), meow_shell::store::BOOKMARKS_MAX);
}

/// Ctrl+Shift+B's undo keeps the removed record when the restore is refused (a full file), so the
/// key can try again once a bookmark has been freed.
#[test]
fn a_refused_restore_keeps_the_undo_record() {
    let home = Home::new();
    let file = home.file("bookmarks.tsv");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut text = String::new();
    for i in 0..meow_shell::store::BOOKMARKS_MAX {
        text.push_str(&format!(
            "https://b{i}.test/\tB{i}\t{}\t0\n",
            1_700_000_000 + i
        ));
    }
    fs::write(&file, &text).unwrap();
    let store = home.store();
    let old = meow_shell::store::Entry {
        url: "https://old.test/".to_owned(),
        title: "Old".to_owned(),
        time: "1700000001".to_owned(),
    };
    let mut slot = Some(("https://old.test/".to_owned(), old));
    assert!(
        !store.restore_removed(&mut slot, "https://old.test/"),
        "restore claimed success when the full file had no room"
    );
    assert!(slot.is_some(), "a refused restore dropped the undo record");
}

/// A data home the rewrite cannot write hands back nothing and leaves the record where it was, so the
/// window fills no undo slot with a record the file still holds; `is_bookmarked` tells that failed
/// removal apart from one that found nothing.
#[test]
fn a_read_only_data_home_removes_nothing_and_leaves_nothing_to_restore() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = Home::new();
    let store = home.store();
    store.bookmark("https://a.test/", "A");
    let file = home.file("bookmarks.tsv");
    let before = fs::read(&file).unwrap();
    let dir = file.parent().unwrap().to_path_buf();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();

    let removed = store.unbookmark("https://a.test/");

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(removed.is_none(), "a read-only home reported a removal");
    assert_eq!(
        fs::read(&file).unwrap(),
        before,
        "a read-only home rewrote the file"
    );
    assert!(
        store.is_bookmarked("https://a.test/"),
        "the record is gone from a read-only home"
    );
}
