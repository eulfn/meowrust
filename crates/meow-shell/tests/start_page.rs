//! The start page: generated locally from `bookmarks.tsv` under a temporary data home, with a
//! search form for the DuckDuckGo HTML endpoint. No window and no network: the page is plain HTML
//! with absolute links and no sub-resources, so showing it cannot make a request.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use meow_nav::SEARCH_URL;
use meow_shell::store::{START_BOOKMARKS, START_URL, Store};

/// A throwaway stand-in for $XDG_DATA_HOME.
struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("meow-start-{}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).expect("create the temp data home");
        Self(dir)
    }

    fn store(&self) -> Store {
        Store::for_data_home(&self.0)
    }

    /// `rows` are written oldest first, the way the store appends them.
    fn write_bookmarks(&self, rows: &[(String, String)]) {
        let dir = self.0.join("meowrust");
        fs::create_dir_all(&dir).expect("create the store directory");
        let mut text = String::new();
        for (i, (url, title)) in rows.iter().enumerate() {
            text.push_str(&format!("{url}\t{title}\t{}\n", 1_700_000_000 + i as u64));
        }
        fs::write(dir.join("bookmarks.tsv"), text).expect("write bookmarks.tsv");
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bookmark(i: usize) -> (String, String) {
    (format!("https://example.com/page-{i}"), format!("Page {i}"))
}

#[test]
fn the_form_searches_the_duckduckgo_html_endpoint_with_q() {
    let home = Home::new();
    let html = home.store().start_page();
    assert!(
        html.contains(&format!("<form method=\"get\" action=\"{SEARCH_URL}\">")),
        "no GET form to {SEARCH_URL}: {html}"
    );
    assert!(
        html.contains("name=\"q\""),
        "the search box has no q field: {html}"
    );
}

#[test]
fn the_eight_most_recent_bookmarks_are_linked_newest_first() {
    let home = Home::new();
    let rows: Vec<(String, String)> = (0..10).map(bookmark).collect();
    home.write_bookmarks(&rows);
    let html = home.store().start_page();
    for i in 2..10 {
        let (url, title) = bookmark(i);
        assert!(
            html.contains(&format!("<a href=\"{url}\">{title}</a>")),
            "bookmark {i} is not linked: {html}"
        );
    }
    for i in 0..2 {
        assert!(
            !html.contains(&bookmark(i).0),
            "bookmark {i} is not among the eight: {html}"
        );
    }
    let newest = html.find("page-9").expect("the newest bookmark");
    let oldest_shown = html.find("page-2").expect("the eighth bookmark");
    assert!(
        newest < oldest_shown,
        "the list is not newest first: {html}"
    );
    assert_eq!(START_BOOKMARKS, 8, "the start page shows eight bookmarks");
}

#[test]
fn no_bookmarks_means_the_form_alone() {
    let home = Home::new();
    let html = home.store().start_page();
    assert!(html.contains("name=\"q\""), "the form is missing: {html}");
    assert!(
        !html.contains("<ul>"),
        "an empty list was generated: {html}"
    );
}

#[test]
fn the_page_has_no_sub_resources_to_fetch() {
    let home = Home::new();
    let rows: Vec<(String, String)> = (0..3).map(bookmark).collect();
    home.write_bookmarks(&rows);
    let html = home.store().start_page();
    for forbidden in ["<script", "<img", "<link", "src=", "<iframe"] {
        assert!(
            !html.contains(forbidden),
            "the page references {forbidden}: {html}"
        );
    }
    assert_eq!(START_URL, "meow://start");
    // Every https:// on the page is the form's action or a bookmark link: nothing it loads by itself.
    assert_eq!(
        html.matches("https://").count(),
        1 + rows.len(),
        "expected only the form action and 3 links? {html}"
    );
}

#[test]
fn bookmark_text_is_escaped() {
    let home = Home::new();
    home.write_bookmarks(&[(
        "https://example.com/?a=1&b=2".to_owned(),
        "Tricky <script> & \"quotes\"".to_owned(),
    )]);
    let html = home.store().start_page();
    assert!(
        html.contains("href=\"https://example.com/?a=1&amp;b=2\""),
        "the URL is not escaped: {html}"
    );
    assert!(
        html.contains("Tricky &lt;script&gt; &amp; &quot;quotes&quot;"),
        "the title is not escaped: {html}"
    );
}

#[test]
fn the_store_reads_the_file_the_test_wrote() {
    // Guards the seam itself: a wrong path would make every test above pass on an empty page.
    let home = Home::new();
    home.write_bookmarks(&[bookmark(0)]);
    assert_eq!(
        home.store().bookmarks().len(),
        1,
        "bookmarks.tsv is not where the store looks"
    );
    assert!(Path::new(&home.0).join("meowrust/bookmarks.tsv").exists());
}
