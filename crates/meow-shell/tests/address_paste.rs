//! Pasting into the Ctrl+L address bar: Ctrl+V and Shift+Insert put the clipboard's first line, without
//! control characters, at the end of the entry, and the entry never grows past `MAX_ENTRY_BYTES`. The
//! clipboard itself is the window's; these tests hand `UrlEntry::paste` the text it would deliver.

use meow_shell::nav::{Action, MAX_ENTRY_BYTES, UrlEntry, key_action};
use winit::keyboard::KeyCode;

fn pastes(ctrl: bool, alt: bool, shift: bool, key: KeyCode) -> bool {
    key_action(true, ctrl, alt, shift, key, None) == Action::Paste
}

#[test]
fn ctrl_v_and_shift_insert_paste_while_editing() {
    assert!(pastes(true, false, false, KeyCode::KeyV));
    assert!(pastes(false, false, true, KeyCode::Insert));
    assert!(!pastes(true, true, false, KeyCode::KeyV), "Ctrl+Alt+V");
    assert!(
        !pastes(false, false, false, KeyCode::Insert),
        "a plain Insert"
    );
    // On a page Ctrl+V stays the page's: a focused text field pastes on its own.
    assert_eq!(
        key_action(false, true, false, false, KeyCode::KeyV, None),
        Action::Pass
    );
}

#[test]
fn a_paste_goes_at_the_end_and_replaces_a_selected_entry() {
    let mut e = UrlEntry::seed("https://old.test/".into());
    e.paste("example.com/a");
    assert_eq!(e.text, "example.com/a", "a seeded entry is all selected");
    assert!(!e.selected);
    e.paste("?q=1");
    assert_eq!(e.text, "example.com/a?q=1");
}

#[test]
fn a_multi_line_paste_is_its_first_line_without_control_characters() {
    let mut e = UrlEntry::typed(String::new());
    e.paste("https://a.test/\x07x\u{202e}y\u{7f}\nhttps://b.test/\n");
    assert_eq!(e.text, "https://a.test/xy");

    // Blank leading lines (a copy that began with a line break) are skipped.
    let mut e = UrlEntry::typed(String::new());
    e.paste("\r\n  \nhttps://c.test/\r\nmore");
    assert_eq!(e.text, "https://c.test/");

    let mut e = UrlEntry::typed("x".into());
    e.paste("\t\u{0}");
    assert_eq!(e.text, "x", "nothing left to paste");
}

#[test]
fn a_100000_byte_paste_is_cut_to_the_cap_on_a_char_boundary() {
    let mut e = UrlEntry::typed("a".into());
    let huge = "é".repeat(50_000);
    assert_eq!(huge.len(), 100_000);
    e.paste(&huge);
    assert!(e.text.len() <= MAX_ENTRY_BYTES, "{}", e.text.len());
    assert!(e.text.len() > MAX_ENTRY_BYTES - 2, "{}", e.text.len());
    assert!(e.text.starts_with("aé"));
    e.type_str("z");
    assert!(e.text.len() <= MAX_ENTRY_BYTES, "typing past the cap");
}
