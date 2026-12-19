//! Ctrl+C and Ctrl+X (and Ctrl+Insert, Shift+Delete) copy and cut the address bar's (or find's)
//! selection. The clipboard write needs a window; what is copied and what a cut leaves are pinned here.

use meow_shell::nav::{Action, Caret, UrlEntry, key_action};
use winit::keyboard::KeyCode;

fn editing(ctrl: bool, shift: bool, key: KeyCode) -> Action {
    key_action(true, ctrl, false, shift, key, None)
}

#[test]
fn the_copy_and_cut_keys_are_the_entrys_while_editing() {
    assert_eq!(editing(true, false, KeyCode::KeyC), Action::Copy);
    assert_eq!(editing(true, false, KeyCode::KeyX), Action::Cut);
    assert_eq!(editing(true, false, KeyCode::Insert), Action::Copy);
    assert_eq!(editing(false, true, KeyCode::Delete), Action::Cut);
    assert_eq!(
        editing(false, false, KeyCode::Delete),
        Action::DeleteForward
    );
}

#[test]
fn an_all_selected_address_copies_whole_and_a_cut_empties_it() {
    let mut e = UrlEntry::seed("https://example.org/a".to_owned());
    assert_eq!(e.selection(), "https://example.org/a");
    assert_eq!(e.cut(), "https://example.org/a");
    assert_eq!(e.text, "");
}

#[test]
fn a_cut_takes_only_the_shift_selection() {
    let mut e = UrlEntry::typed("example.org/page".to_owned());
    e.select_to(Caret::WordLeft);
    assert_eq!(e.cut(), "page");
    assert_eq!(e.text, "example.org/");
    assert_eq!(e.shown(), "example.org/_");
}

#[test]
fn with_nothing_selected_a_cut_takes_nothing_and_changes_nothing() {
    let mut e = UrlEntry::typed("example.org".to_owned());
    e.move_caret(Caret::Left);
    assert_eq!(e.cut(), "");
    assert_eq!(e.text, "example.org");
    assert_eq!(e.at(), 10);
}
