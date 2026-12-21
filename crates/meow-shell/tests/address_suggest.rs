//! The address bar's completion from history and bookmarks (T4): the best match is shown while
//! typing, Enter loads exactly what is shown, and nothing but the store's own files is read on the
//! typing path, so a keystroke cannot put a request on the network. Hostile titles are flattened
//! before they reach the window title and escaped in the generated pages.

use std::fs;
use std::path::PathBuf;

use meow_shell::nav::{Action, UrlEntry, key_action};
use meow_shell::store::Store;
use winit::keyboard::KeyCode;

mod common;

use common::TmpDir;

/// A throwaway stand-in for $XDG_DATA_HOME.
struct Home(TmpDir);

impl Home {
    fn new() -> Self {
        Self(TmpDir::new("suggest"))
    }

    fn store(&self) -> Store {
        Store::for_data_home(self.0.path())
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.path().join("meowrust").join(name)
    }
}

/// Type `text` one character at a time, recomputing the completion after each edit, as the window does.
fn type_into(bar: &mut UrlEntry, store: &Store, text: &str) {
    for c in text.chars() {
        bar.type_str(&c.to_string());
        bar.refresh(store);
    }
}

/// The match is shown in the title, and Enter loads it: what the user read is what is loaded.
#[test]
fn the_best_match_is_shown_and_enter_loads_it() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("http://example.test/one", "Example One");
    store.bookmark("http://example.test/two", "Example Two");

    let mut bar = UrlEntry::seed(String::new());
    type_into(&mut bar, &store, "exam");

    // Both are URL-prefix matches; the bookmark is the tie-break winner.
    assert_eq!(bar.accept(), "http://example.test/two");
    let title = bar.title();
    assert!(title.contains("http://example.test/two"), "{title}");
    assert!(
        title.contains("Example Two"),
        "the match's title is shown: {title}"
    );
    assert!(
        title.contains("exam_"),
        "the typed text stays visible: {title}"
    );
}

/// With nothing in the store that matches, Enter loads exactly what was typed and the title shows no
/// completion at all.
#[test]
fn nothing_is_shown_and_nothing_else_is_loaded_when_nothing_matches() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("http://example.test/one", "Example One");

    let mut bar = UrlEntry::seed(String::new());
    type_into(&mut bar, &store, "zzz");

    assert!(bar.hint.is_none());
    assert_eq!(bar.accept(), "zzz");
    let title = bar.title();
    assert!(!title.contains('→'), "no match is shown: {title}");
    assert!(title.contains("zzz_"), "{title}");
}

/// A fresh Ctrl+L is seeded all-selected: nothing has been typed, so nothing is suggested and Enter
/// reloads the address that was there — no completion can be accepted unseen.
#[test]
fn a_seeded_address_shows_no_completion() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("http://example.test/one", "Example One");

    let mut bar = UrlEntry::seed("http://example.test/one".to_string());
    bar.refresh(&store);

    assert!(bar.hint.is_none());
    assert_eq!(bar.accept(), "http://example.test/one");
    assert_eq!(
        bar.title(),
        "Go to: [http://example.test/one]  (Enter loads, Esc cancels)"
    );
}

/// Ranking: a URL that starts with the text beats one that merely contains it, and between equals the
/// newer visit wins; a URL already typed out in full is not completed with itself.
#[test]
fn a_url_prefix_beats_a_substring_and_the_newer_visit_wins() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("http://old.test/abc", "Old");
    store.record_visit("http://mid.test/abc", "Mid");
    store.record_visit("http://abc.test/", "Prefix but older");
    assert_eq!(
        store.complete("abc").map(|s| s.entry.url),
        Some("http://abc.test/".to_string()),
        "the prefix match wins even though it is the oldest"
    );

    let home = Home::new();
    let store = home.store();
    store.record_visit("http://tie.test/first", "First");
    store.record_visit("http://tie.test/second", "Second");
    assert_eq!(
        store.complete("http://tie.test/").map(|s| s.entry.url),
        Some("http://tie.test/second".to_string()),
        "the newer of two equal matches wins"
    );

    // Typing a whole address is not a completion of itself: there is nothing left to add.
    let mut bar = UrlEntry::seed(String::new());
    type_into(&mut bar, &store, "http://tie.test/second");
    assert!(bar.hint.is_none());
    assert_eq!(bar.accept(), "http://tie.test/second");
}

/// A title match is shown (the URL is in the title, not spliced under the cursor) and matching ignores
/// case — but Enter does not take it: a page chooses its title (T4, batch 6).
#[test]
fn a_title_match_is_shown_and_case_is_ignored() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("https://news.ycombinator.com/", "Hacker News");

    let mut bar = UrlEntry::seed(String::new());
    type_into(&mut bar, &store, "hacker");
    assert_eq!(bar.accept(), "hacker", "Enter must load what was typed");
    assert!(bar.title().contains("Hacker News"));
    assert!(bar.title().contains("↓ accepts"), "{}", bar.title());

    let mut bar = UrlEntry::seed(String::new());
    type_into(&mut bar, &store, "NEWS.YCOMBINATOR");
    assert_eq!(bar.accept(), "NEWS.YCOMBINATOR");
    assert!(
        bar.title().contains("https://news.ycombinator.com/"),
        "the case-insensitive match is still shown: {}",
        bar.title()
    );
}

/// Typing reads the store and nothing else: no visit is recorded, no file is written, and of the keys
/// the address bar accepts, only Enter is a navigation at all — so a keystroke cannot fetch anything.
#[test]
fn typing_records_nothing_and_only_enter_can_load() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("http://example.test/one", "Example One");
    let history_before = fs::read_to_string(home.file("history.tsv")).expect("history");

    let mut bar = UrlEntry::seed(String::new());
    type_into(&mut bar, &store, "http://example.test/two");
    assert_eq!(
        fs::read_to_string(home.file("history.tsv")).expect("history"),
        history_before,
        "typing is not a visit"
    );

    for key in [
        KeyCode::KeyH,
        KeyCode::KeyR,
        KeyCode::KeyT,
        KeyCode::KeyB,
        KeyCode::F5,
        KeyCode::Tab,
        KeyCode::Backspace,
        KeyCode::Home,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
    ] {
        let action = key_action(true, false, false, false, key, Some("x"));
        assert!(
            !matches!(
                action,
                Action::Submit | Action::Back | Action::Forward | Action::Reload | Action::Home
            ),
            "{key:?} while editing is {action:?}"
        );
    }
    assert_eq!(
        key_action(true, false, false, false, KeyCode::Enter, None),
        Action::Submit,
        "Enter is the one key that loads"
    );
    assert_eq!(
        key_action(true, true, false, false, KeyCode::KeyH, None),
        Action::Swallow,
        "Ctrl+H cannot open the history page mid-edit"
    );
}

/// A page chooses its title. In the window title it is flattened — no control character, no newline,
/// no escape sequence — and in the generated bookmarks page it is escaped.
#[test]
fn a_hostile_title_is_flat_in_the_title_bar_and_escaped_in_the_page() {
    let home = Home::new();
    let store = home.store();
    let hostile = "<script>alert(\"x\")</script>\n\u{1b}[2J done";
    store.record_visit("http://evil.test/page", hostile);
    store.bookmark("http://evil.test/a'b", hostile);

    let mut bar = UrlEntry::seed(String::new());
    type_into(&mut bar, &store, "http://evil.test");
    let title = bar.title();
    assert!(
        !title.chars().any(char::is_control),
        "control characters: {title:?}"
    );
    assert!(!title.contains('\n'), "{title:?}");

    let page = store.bookmarks_page();
    assert!(
        !page.contains("<script>alert"),
        "an injected script tag: {page}"
    );
    assert!(page.contains("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"));
    assert!(
        page.contains("http://evil.test/a&#39;b"),
        "the href is escaped: {page}"
    );
}

/// A line `read` skips (fewer than three cells) must not shift the typed flags onto other records:
/// only the record whose own fourth cell says `1` is a typed address (full review, meow-shell low 8).
#[test]
fn a_corrupt_history_line_cannot_make_a_page_visit_typed() {
    let home = Home::new();
    let store = home.store();
    fs::create_dir_all(home.0.join("meowrust")).unwrap();
    fs::write(
        home.file("history.tsv"),
        "http://a.example/page\tA\t1\t0\nhttp://b.example/other\tB\t2\t1\ngarbage\n",
    )
    .unwrap();
    let a = store.complete("a.example").expect("a match");
    assert_eq!(a.known, meow_shell::store::Known::Page);
    let b = store.complete("b.example").expect("a match");
    assert_eq!(b.known, meow_shell::store::Known::Typed);
}

#[test]
fn suggestions_keep_the_best_record_per_url_before_applying_the_limit() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("https://example.test/path", "Visited");
    store.bookmark("https://example.test/path", "Bookmark");
    store.record_visit("https://example.test/other", "Other");
    store.bookmark("https://different.test/", "https://example title");
    store.bookmark("https://contains.test/?url=https://example", "Contains");

    let matches = store.suggestions(" HTTPS://EXAMPLE ", 3);
    assert_eq!(
        matches
            .iter()
            .map(|s| s.entry.title.as_str())
            .collect::<Vec<_>>(),
        ["Bookmark", "Other", "https://example title"]
    );
    assert_eq!(store.complete("https://example").as_ref(), matches.first());
    assert!(store.suggestions("example", 0).is_empty());
    assert!(store.suggestions(" ", 6).is_empty());
}
