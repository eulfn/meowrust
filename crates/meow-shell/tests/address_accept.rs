//! Batch 6, T4: a page's title, or a substring of its own URL, must not decide where a typed address
//! goes. Enter takes a completion only when it is a prefix of the typed text *and* the store learned
//! the address from the user — typed into the entry, or bookmarked; everything else is shown and needs
//! the explicit accept key (↓).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use meow_shell::nav::{Action, UrlEntry, key_action};
use meow_shell::store::Store;
use winit::keyboard::KeyCode;

/// A throwaway stand-in for $XDG_DATA_HOME.
struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("meow-accept-{}-{seq}", std::process::id()));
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

/// Type `text` one character at a time, recomputing the completion after each edit, as the window does.
fn type_into(bar: &mut UrlEntry, store: &Store, text: &str) {
    for c in text.chars() {
        bar.type_str(&c.to_string());
        bar.refresh(store);
    }
}

/// The review's P11, on the same store calls the window makes (`UrlEntry::typed` stands in for the
/// probe's three-field struct literal, which has carried an extra field since the fix).
#[test]
fn a_page_title_cannot_choose_where_a_typed_address_goes() {
    let home = Home::new();
    let store = home.store();
    // What a hostile page leaves in history by navigating through its own pages.
    store.record_visit("https://evil.example/login", "bank.example - sign in");
    store.record_visit("https://evil.example/?bank.example", "x");
    let mut bar = UrlEntry::typed("bank.example".into());
    bar.refresh(&store);
    let go = bar.accept();
    assert_eq!(go, "bank.example", "Enter would load {go}");
}

/// The finding's other half: typing the whole address is not safe either, because a page's own URL can
/// start with what was typed when it is a look-alike host.
#[test]
fn a_pages_url_prefix_is_shown_but_not_taken_by_enter() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("https://bank.example.evil/login", "Sign in");
    let mut bar = UrlEntry::typed(String::new());
    type_into(&mut bar, &store, "https://bank.example");
    assert!(
        bar.title().contains("bank.example.evil"),
        "the look-alike is shown: {}",
        bar.title()
    );
    assert_eq!(
        bar.accept(),
        "https://bank.example",
        "Enter loads the typed address, not the page's record"
    );
}

/// A page's title match is still shown — the user can see there is something — and it takes ↓ first.
#[test]
fn the_accept_key_then_enter_loads_a_title_match() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("https://news.ycombinator.com/", "Hacker News");
    let mut bar = UrlEntry::typed(String::new());
    type_into(&mut bar, &store, "hacker");
    assert_eq!(bar.accept(), "hacker");
    assert_eq!(
        key_action(true, false, false, false, KeyCode::ArrowDown, None),
        Action::AcceptHint,
        "↓ is the explicit accept while editing"
    );
    assert!(bar.accept_hint());
    assert_eq!(bar.accept(), "https://news.ycombinator.com/");
    assert!(
        bar.title().contains("(Enter loads, Esc cancels)"),
        "{}",
        bar.title()
    );
}

/// The accept belongs to one completion: the next edit asks a new question and Enter is safe again.
#[test]
fn an_edit_after_accepting_clears_the_accept() {
    let home = Home::new();
    let store = home.store();
    store.record_visit("https://news.ycombinator.com/", "Hacker News");
    let mut bar = UrlEntry::typed(String::new());
    type_into(&mut bar, &store, "hacker");
    bar.accept_hint();
    assert_eq!(bar.accept(), "https://news.ycombinator.com/");

    type_into(&mut bar, &store, "x");
    assert_eq!(bar.text, "hackerx");
    assert_eq!(bar.accept(), "hackerx", "Enter loads what is typed again");
}

/// What the user typed keeps completing across a restart: the record says it was typed.
#[test]
fn a_typed_address_still_completes_after_a_restart() {
    let home = Home::new();
    home.store()
        .record_typed("https://example.test/one", "Example One");

    // A fresh Store over the same data home, as a new run has.
    let store = home.store();
    let mut bar = UrlEntry::typed(String::new());
    type_into(&mut bar, &store, "exam");
    assert_eq!(bar.accept(), "https://example.test/one");
}

/// A bookmark completes for Enter too — the user made it, no page did.
#[test]
fn a_bookmark_completes_for_enter() {
    let home = Home::new();
    let store = home.store();
    store.bookmark("https://example.test/two", "Example Two");
    let mut bar = UrlEntry::typed(String::new());
    type_into(&mut bar, &store, "exam");
    assert_eq!(bar.accept(), "https://example.test/two");
}

/// A history file written before the typed flag existed has three cells; every record in it reads as a
/// page's visit, which is the safe reading (T4).
#[test]
fn an_old_history_file_is_read_as_page_visits() {
    let home = Home::new();
    fs::create_dir_all(home.file("x").parent().expect("the meowrust dir")).expect("data dir");
    fs::write(
        home.file("history.tsv"),
        "https://example.test/one\tExample One\t1796898380\n",
    )
    .expect("old-format history");
    let store = home.store();
    let mut bar = UrlEntry::typed(String::new());
    type_into(&mut bar, &store, "exam");
    assert!(
        bar.title().contains("example.test/one"),
        "the record is still shown: {}",
        bar.title()
    );
    assert_eq!(bar.accept(), "exam", "and Enter does not take it");
}
