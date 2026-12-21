//! The address bar is a text field with a caret: the arrow keys, Home and End move it, typing and
//! paste go in at it, Backspace deletes before it and Delete after it. The title shows where it is.

use meow_shell::nav::{Action, Caret, UrlEntry, key_action};
use winit::keyboard::KeyCode;

fn editing(ctrl: bool, key: KeyCode) -> Action {
    key_action(true, ctrl, false, false, key, None)
}

#[test]
fn caret_keys_are_the_address_bars_while_editing_and_the_pages_otherwise() {
    assert_eq!(
        editing(false, KeyCode::ArrowLeft),
        Action::Move(Caret::Left)
    );
    assert_eq!(
        editing(false, KeyCode::ArrowRight),
        Action::Move(Caret::Right)
    );
    assert_eq!(
        editing(true, KeyCode::ArrowLeft),
        Action::Move(Caret::WordLeft)
    );
    assert_eq!(
        editing(true, KeyCode::ArrowRight),
        Action::Move(Caret::WordRight)
    );
    assert_eq!(editing(false, KeyCode::Home), Action::Move(Caret::Start));
    assert_eq!(editing(false, KeyCode::End), Action::Move(Caret::End));
    assert_eq!(editing(false, KeyCode::Delete), Action::DeleteForward);
    assert_eq!(editing(true, KeyCode::Backspace), Action::DeleteWord);
    assert_eq!(editing(false, KeyCode::Backspace), Action::Backspace);
    for key in [
        KeyCode::ArrowLeft,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Delete,
    ] {
        assert_eq!(
            key_action(false, false, false, false, key, None),
            Action::Pass
        );
    }
}

#[test]
fn typing_goes_in_at_the_caret_and_the_title_shows_it() {
    let mut e = UrlEntry::typed("http://exmple.test/".into());
    assert_eq!(
        e.title(),
        "Go to: http://exmple.test/_  (Enter loads, Esc cancels)"
    );
    e.move_caret(Caret::Start);
    for _ in 0.."http://ex".len() {
        e.move_caret(Caret::Right);
    }
    e.type_str("a");
    assert_eq!(e.text, "http://example.test/");
    assert_eq!(
        e.title(),
        "Go to: http://exa│mple.test/  (Enter loads, Esc cancels)"
    );
    e.move_caret(Caret::End);
    e.type_str("x");
    assert_eq!(e.text, "http://example.test/x");
}

#[test]
fn backspace_and_delete_work_on_either_side_of_the_caret() {
    let mut e = UrlEntry::typed("abcd".into());
    e.move_caret(Caret::Left);
    e.move_caret(Caret::Left);
    e.backspace();
    assert_eq!(e.text, "acd");
    e.delete_forward();
    assert_eq!(e.text, "ad");
    e.move_caret(Caret::End);
    e.delete_forward();
    assert_eq!(e.text, "ad", "nothing after the caret at the end");
    e.move_caret(Caret::Start);
    e.backspace();
    assert_eq!(e.text, "ad", "nothing before the caret at the start");
}

#[test]
fn words_are_the_parts_between_the_urls_punctuation() {
    let mut e = UrlEntry::typed("https://news.example.test/a-b".into());
    e.move_caret(Caret::WordLeft);
    assert_eq!(e.caret, "https://news.example.test/a-".len());
    e.move_caret(Caret::WordLeft);
    e.move_caret(Caret::WordLeft);
    assert_eq!(e.caret, "https://news.example.".len());
    e.move_caret(Caret::WordRight);
    assert_eq!(e.caret, "https://news.example.test".len());
    e.move_caret(Caret::End);
    e.delete_word();
    assert_eq!(e.text, "https://news.example.test/a-");
}

#[test]
fn a_selected_address_collapses_to_an_end_and_a_wide_character_is_one_step() {
    let mut e = UrlEntry::seed("http://café.test".into());
    e.move_caret(Caret::Left);
    assert!(!e.selected);
    assert_eq!(e.caret, 0, "Left on a selection goes to its start");
    let mut e = UrlEntry::seed("http://café.test".into());
    e.move_caret(Caret::Right);
    assert_eq!(
        e.caret,
        e.text.len(),
        "Right on a selection goes to its end"
    );
    for _ in 0..".test".len() {
        e.move_caret(Caret::Left);
    }
    e.backspace();
    assert_eq!(e.text, "http://caf.test");
    let mut e = UrlEntry::seed("gone".into());
    e.delete_forward();
    assert_eq!(e.text, "", "Delete on a selection clears it");
}

/// A 4000-character address: long enough that a title printing all of it puts the caret out of reach.
fn long_address() -> String {
    let head = "http://example.test/";
    let tail = "/the-end-of-the-address";
    format!("{head}{}{tail}", "a".repeat(4000 - head.len() - tail.len()))
}

/// The typed part of the title, between the prompt and the key hint.
fn typed_part(title: &str) -> String {
    title
        .strip_prefix("Go to: ")
        .and_then(|rest| rest.strip_suffix("  (Enter loads, Esc cancels)"))
        .unwrap_or_else(|| panic!("unexpected title: {title}"))
        .to_owned()
}

#[test]
fn a_long_address_at_the_caret_end_is_windowed_to_its_tail() {
    let url = long_address();
    assert_eq!(url.len(), 4000);
    let e = UrlEntry::typed(url.clone());
    let shown = typed_part(&e.title());
    assert!(
        shown.chars().count() <= 120,
        "title is bounded: {} chars",
        shown.chars().count()
    );
    assert!(
        shown.ends_with(&format!("{}_", &url[url.len() - 20..])),
        "shows the tail and the caret: {shown}"
    );
    assert_eq!(e.text, url, "the entry text is unchanged");
}

#[test]
fn a_long_address_with_the_caret_at_the_start_shows_its_beginning() {
    let url = long_address();
    let mut e = UrlEntry::typed(url.clone());
    e.move_caret(Caret::Start);
    let shown = typed_part(&e.title());
    assert!(shown.chars().count() <= 120, "bounded: {shown}");
    assert!(
        shown.starts_with(&format!("│{}", &url[..30])),
        "starts at the beginning: {shown}"
    );
    assert!(shown.ends_with('…'), "clipped at the end: {shown}");
    assert_eq!(e.text, url);
}

#[test]
fn a_long_address_with_the_caret_in_the_middle_shows_text_either_side() {
    let url = long_address();
    let mut e = UrlEntry::typed(url.clone());
    e.place_caret(2000);
    let shown = typed_part(&e.title());
    assert!(shown.chars().count() <= 120, "bounded: {shown}");
    let (before, after) = shown.split_once('│').expect("caret marker");
    assert!(
        before.ends_with(&url[1990..2000]),
        "text before the caret: {before}"
    );
    assert!(
        after.starts_with(&url[2000..2010]),
        "text after the caret: {after}"
    );
    assert!(before.starts_with('…') && after.ends_with('…'));
    assert_eq!(e.text, url);
}

#[test]
fn a_selection_near_the_end_is_bracketed_inside_the_window() {
    let url = long_address();
    let mut e = UrlEntry::typed(url.clone());
    let from = url.len() - 12;
    e.select_range(from, url.len());
    let shown = typed_part(&e.title());
    assert!(shown.chars().count() <= 120, "bounded: {shown}");
    assert!(
        shown.contains(&format!("[{}]", &url[from..])),
        "the selection in brackets: {shown}"
    );
    assert!(shown.starts_with('…'), "clipped at the start: {shown}");
    assert_eq!(e.text, url);
}

#[test]
fn a_short_address_title_is_unchanged() {
    let e = UrlEntry::typed("example.org".into());
    assert_eq!(e.title(), "Go to: example.org_  (Enter loads, Esc cancels)");
    let mut e = UrlEntry::typed("example.org".into());
    e.select_range(8, 11);
    assert_eq!(
        e.title(),
        "Go to: example.[org]  (Enter loads, Esc cancels)"
    );
}
