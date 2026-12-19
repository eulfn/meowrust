//! Shift with the arrow keys, Ctrl+arrows, Home and End selects part of the address bar's (or find's)
//! text, as in any text field; typing, a paste, Backspace or Delete then replaces just that part, and
//! the title shows it in brackets.

use meow_shell::nav::{Action, Caret, UrlEntry, key_action};
use winit::keyboard::KeyCode;

fn editing(ctrl: bool, shift: bool, key: KeyCode) -> Action {
    key_action(true, ctrl, false, shift, key, None)
}

#[test]
fn shift_with_a_caret_key_selects_while_editing() {
    assert_eq!(
        editing(false, true, KeyCode::ArrowLeft),
        Action::Select(Caret::Left)
    );
    assert_eq!(
        editing(false, true, KeyCode::ArrowRight),
        Action::Select(Caret::Right)
    );
    assert_eq!(
        editing(true, true, KeyCode::ArrowLeft),
        Action::Select(Caret::WordLeft)
    );
    assert_eq!(
        editing(true, true, KeyCode::ArrowRight),
        Action::Select(Caret::WordRight)
    );
    assert_eq!(
        editing(false, true, KeyCode::Home),
        Action::Select(Caret::Start)
    );
    assert_eq!(
        editing(false, true, KeyCode::End),
        Action::Select(Caret::End)
    );
    assert_eq!(
        editing(false, false, KeyCode::ArrowLeft),
        Action::Move(Caret::Left)
    );
}

#[test]
fn shift_left_selects_characters_and_typing_replaces_them() {
    let mut e = UrlEntry::typed("example.org".to_owned());
    for _ in 0..3 {
        e.select_to(Caret::Left);
    }
    assert_eq!(e.shown(), "example.[org]");
    assert_eq!(e.selection(), "org");
    e.type_str("com");
    assert_eq!(e.text, "example.com");
    assert_eq!(e.shown(), "example.com_");
}

#[test]
fn shift_home_then_backspace_clears_up_to_the_caret() {
    let mut e = UrlEntry::typed("news.example.org/today".to_owned());
    e.move_caret(Caret::WordLeft);
    e.select_to(Caret::Start);
    assert_eq!(e.selection(), "news.example.org/");
    e.backspace();
    assert_eq!(e.text, "today");
    assert_eq!(e.at(), 0);
}

#[test]
fn delete_removes_only_the_selection_and_a_selection_can_shrink_back_to_nothing() {
    let mut e = UrlEntry::typed("abcdef".to_owned());
    e.move_caret(Caret::Start);
    e.select_to(Caret::Right);
    e.select_to(Caret::Right);
    e.select_to(Caret::Left);
    assert_eq!(e.selection(), "a");
    e.select_to(Caret::Left);
    assert_eq!(e.selection(), "");
    assert_eq!(e.shown(), "│abcdef");
    e.select_to(Caret::WordRight);
    e.delete_forward();
    assert_eq!(e.text, "");
}

#[test]
fn a_plain_move_collapses_a_selection_to_the_side_it_goes() {
    let mut e = UrlEntry::typed("abcdef".to_owned());
    e.select_to(Caret::Left);
    e.select_to(Caret::Left);
    e.move_caret(Caret::Left);
    assert_eq!(e.selection(), "");
    assert_eq!(e.at(), 4);
    e.select_to(Caret::Start);
    e.move_caret(Caret::Right);
    assert_eq!(e.at(), 4);
}

#[test]
fn shift_from_an_all_selected_entry_shrinks_it_from_the_end() {
    let mut e = UrlEntry::seed("https://a.test/".to_owned());
    e.select_to(Caret::Left);
    assert_eq!(e.selection(), "https://a.test");
    e.type_str("x");
    assert_eq!(e.text, "x/");
}

#[test]
fn a_selection_survives_a_paste_as_a_replacement() {
    let mut e = UrlEntry::typed("a.test/old".to_owned());
    e.select_to(Caret::WordLeft);
    e.paste("new\n");
    assert_eq!(e.text, "a.test/new");
}
