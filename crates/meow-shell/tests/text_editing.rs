//! D108: text fields edit like a browser's. Blitz's own text-input handling does the editing (caret moves,
//! selection, Home/End, Ctrl+A/X/C/V), so these tests pin that each key reaches it through the document, and
//! that the shell's own key table (`key_action`) leaves those keys to the page while a field has focus.
//! Window-free. Ctrl is the action modifier here as on every platform but macOS.

use blitz_dom::{BaseDocument, Document};
use blitz_html::HtmlDocument;
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent, UiEventData};
use keyboard_types::Modifiers;
use meow_shell::build_document;
use meow_shell::build_page;
use meow_shell::interact::{LinkNav, focus_step, page_wants_keys};
use meow_shell::nav::{Action, key_action};
use meow_shell::page::PageDoc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

const PAGE: &str = r#"<!doctype html><body style="margin:0;font:16px monospace">
<input id="q" type="text" value="">
<textarea id="ta"></textarea>
<input id="after" type="text" value="">
</body>"#;

fn page() -> HtmlDocument {
    let mut doc = build_document(PAGE, "file:///tmp/text-editing.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    doc
}

fn click(doc: &mut BaseDocument, selector: &str) {
    let id = doc.query_selector(selector).unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

fn press_with(doc: &mut BaseDocument, key: &str, code: &str, modifiers: Modifiers) {
    let text = (key.chars().count() == 1).then(|| key.into());
    let event = |state| BlitzKeyEvent {
        key: key.parse().unwrap(),
        code: code.parse().unwrap(),
        modifiers,
        location: Default::default(),
        is_auto_repeating: false,
        is_composing: false,
        state,
        text: text.clone(),
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(event(
        KeyState::Pressed,
    ))));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyUp(event(
        KeyState::Released,
    ))));
}

fn press(doc: &mut BaseDocument, key: &str, code: &str) {
    press_with(doc, key, code, Modifiers::empty());
}

fn ctrl(doc: &mut BaseDocument, letter: &str) {
    let code = format!("Key{}", letter.to_ascii_uppercase());
    press_with(doc, letter, &code, Modifiers::CONTROL);
}

fn type_str(doc: &mut BaseDocument, text: &str) {
    for c in text.chars() {
        // A space is `Key::Character(" ")` but its physical code is `Space`, not `"Key "` (which no code parses as).
        let code = if c == ' ' {
            "Space".to_owned()
        } else {
            format!("Key{}", c.to_ascii_uppercase())
        };
        press(doc, &c.to_string(), &code);
    }
}

fn value(doc: &BaseDocument, selector: &str) -> String {
    let id = doc.query_selector(selector).unwrap().unwrap();
    doc.get_node(id)
        .unwrap()
        .element_data()
        .unwrap()
        .text_input_data()
        .unwrap()
        .editor
        .text()
        .to_string()
}

fn selected(doc: &BaseDocument, selector: &str) -> Option<String> {
    let id = doc.query_selector(selector).unwrap().unwrap();
    doc.get_node(id)
        .unwrap()
        .element_data()
        .unwrap()
        .text_input_data()
        .unwrap()
        .editor
        .selected_text()
        .map(str::to_owned)
}

#[test]
fn home_and_end_move_the_caret_to_the_line_ends() {
    let mut doc = page();
    click(&mut doc, "#q");
    type_str(&mut doc, "hello");
    press(&mut doc, "Home", "Home");
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#q"), "xhello");
    press(&mut doc, "End", "End");
    type_str(&mut doc, "y");
    assert_eq!(value(&doc, "#q"), "xhelloy");
}

#[test]
fn arrows_move_the_caret_and_shift_arrows_select() {
    let mut doc = page();
    click(&mut doc, "#q");
    type_str(&mut doc, "abc");
    press(&mut doc, "ArrowLeft", "ArrowLeft");
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#q"), "abxc");
    press(&mut doc, "ArrowRight", "ArrowRight");
    type_str(&mut doc, "y");
    assert_eq!(value(&doc, "#q"), "abxcy");
    press_with(&mut doc, "ArrowLeft", "ArrowLeft", Modifiers::SHIFT);
    assert_eq!(selected(&doc, "#q").as_deref(), Some("y"));
    type_str(&mut doc, "z");
    assert_eq!(value(&doc, "#q"), "abxcz", "typing replaces the selection");
}

#[test]
fn shift_home_selects_to_the_line_start() {
    let mut doc = page();
    click(&mut doc, "#q");
    type_str(&mut doc, "hello");
    press_with(&mut doc, "Home", "Home", Modifiers::SHIFT);
    assert_eq!(selected(&doc, "#q").as_deref(), Some("hello"));
}

#[test]
fn ctrl_arrows_move_by_word_and_ctrl_home_end_by_text() {
    let mut doc = page();
    click(&mut doc, "#ta");
    type_str(&mut doc, "ab cd");
    press_with(&mut doc, "ArrowLeft", "ArrowLeft", Modifiers::CONTROL);
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#ta"), "ab xcd");
    press_with(&mut doc, "Home", "Home", Modifiers::CONTROL);
    type_str(&mut doc, "y");
    assert_eq!(value(&doc, "#ta"), "yab xcd");
    press_with(&mut doc, "End", "End", Modifiers::CONTROL);
    type_str(&mut doc, "z");
    assert_eq!(value(&doc, "#ta"), "yab xcdz");
}

#[test]
fn ctrl_a_selects_the_field_text_and_typing_replaces_it() {
    let mut doc = page();
    click(&mut doc, "#q");
    type_str(&mut doc, "hello");
    ctrl(&mut doc, "a");
    assert_eq!(selected(&doc, "#q").as_deref(), Some("hello"));
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#q"), "x");
}

#[test]
fn ctrl_x_removes_the_selection_and_ctrl_c_does_not() {
    let mut doc = page();
    click(&mut doc, "#q");
    type_str(&mut doc, "hello");
    ctrl(&mut doc, "a");
    ctrl(&mut doc, "c");
    assert_eq!(value(&doc, "#q"), "hello", "copy leaves the value alone");
    ctrl(&mut doc, "x");
    assert_eq!(value(&doc, "#q"), "", "cut removes what it took");
    // The clipboard itself is the window's (blitz-shell's `ShellProvider`); the test document has none, so
    // what Ctrl+C/X put there and what Ctrl+V brings back are not observable here (KNOWN_ISSUES).
    ctrl(&mut doc, "v");
    assert_eq!(
        value(&doc, "#q"),
        "",
        "paste arrives asynchronously, never inline"
    );
}

#[test]
fn backspace_and_delete_remove_around_the_caret() {
    let mut doc = page();
    click(&mut doc, "#q");
    type_str(&mut doc, "abc");
    press(&mut doc, "ArrowLeft", "ArrowLeft");
    press(&mut doc, "Backspace", "Backspace");
    assert_eq!(value(&doc, "#q"), "ac");
    press(&mut doc, "Delete", "Delete");
    assert_eq!(value(&doc, "#q"), "a");
}

#[test]
fn the_shell_leaves_every_editing_key_to_the_page() {
    // Not the address bar, no modifier but the one the key needs: none of these is a shell action but
    // Ctrl+A, which the shell hands back to a focused field (`page_wants_keys`, tests/selection.rs).
    for code in [
        KeyCode::Home,
        KeyCode::End,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
        KeyCode::Backspace,
        KeyCode::Delete,
    ] {
        assert_eq!(
            key_action(false, false, false, false, code, None),
            Action::Pass
        );
        assert_eq!(
            key_action(false, false, false, true, code, None),
            Action::Pass
        );
    }
    for code in [KeyCode::KeyC, KeyCode::KeyX, KeyCode::KeyV] {
        assert_eq!(
            key_action(false, true, false, false, code, None),
            Action::Pass
        );
    }
    assert_eq!(
        key_action(false, true, false, false, KeyCode::KeyA, None),
        Action::SelectAllPage
    );
}

#[test]
fn tab_in_a_textarea_moves_focus_and_inserts_no_tab() {
    // Documented (D108): Tab is the shell's focus key everywhere, a textarea included. Typing a tab
    // character needs it pasted.
    assert_eq!(
        key_action(false, false, false, false, KeyCode::Tab, None),
        Action::FocusNext
    );
    let mut doc = page();
    click(&mut doc, "#ta");
    type_str(&mut doc, "hi");
    let after = doc.query_selector("#after").unwrap().unwrap();
    assert_eq!(focus_step(&mut doc, false), Some(after));
    assert!(page_wants_keys(&doc));
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#ta"), "hi");
    assert_eq!(value(&doc, "#after"), "x");
}

/// A page whose own script runs: `build_page` starts the engine, so a `setTimeout` in the page is a
/// program's own answer to a load (an autocomplete, a validation highlight) rather than the harness
/// reaching in.
fn scripted(html: &str) -> PageDoc {
    let mut doc = build_page(html, "http://example.test/page.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    doc
}

/// Play the page's due timer, which is where its `setTimeout` runs — the shell's tick.
fn run_script(doc: &mut PageDoc) {
    assert!(
        doc.tick(Instant::now() + Duration::from_secs(1)),
        "the page's script did not run"
    );
}

/// `setSelectionRange` reaches the field's own selection, so typing replaces the range.
#[test]
fn set_selection_range_then_typing_replaces_the_range() {
    let mut doc = scripted(
        "<!doctype html><body><input id=q type=text value=\"hello world\"><script>\
         setTimeout(function () { document.getElementById('q').setSelectionRange(0, 5); }, 0);\
         </script></body>",
    );
    click(&mut doc, "#q");
    run_script(&mut doc);
    assert_eq!(selected(&doc, "#q").as_deref(), Some("hello"));
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#q"), "x world");
}

/// `select()` selects the whole text, on a textarea too, and typing replaces all of it.
#[test]
fn select_then_typing_replaces_the_whole_value() {
    let mut doc = scripted(
        "<!doctype html><body><textarea id=ta>hello</textarea><script>\
         setTimeout(function () { document.getElementById('ta').select(); }, 0);\
         </script></body>",
    );
    click(&mut doc, "#ta");
    run_script(&mut doc);
    assert_eq!(selected(&doc, "#ta").as_deref(), Some("hello"));
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#ta"), "x");
}

/// A range past the text clamps to its end, and a reversed one lands the same way round as its
/// anchor and focus — the two shapes an autocomplete and a validation highlight actually send.
#[test]
fn an_out_of_range_and_a_reversed_range_land_as_a_browsers_do() {
    let mut doc = scripted(
        "<!doctype html><body><input id=q type=text value=hello><script>\
         setTimeout(function () { document.getElementById('q').setSelectionRange(3, 99); }, 0);\
         </script></body>",
    );
    click(&mut doc, "#q");
    run_script(&mut doc);
    assert_eq!(selected(&doc, "#q").as_deref(), Some("lo"));
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#q"), "helx");

    let mut doc = scripted(
        "<!doctype html><body><input id=q type=text value=hello><script>\
         setTimeout(function () { document.getElementById('q').setSelectionRange(4, 2); }, 0);\
         </script></body>",
    );
    click(&mut doc, "#q");
    run_script(&mut doc);
    assert_eq!(selected(&doc, "#q").as_deref(), Some("ll"));
    type_str(&mut doc, "x");
    assert_eq!(value(&doc, "#q"), "hexo");
}

/// A control that is not a text field refuses quietly: both calls change nothing, and the script
/// statement after them still runs — a browser throws only for a control of the wrong type.
#[test]
fn a_range_call_on_a_checkbox_changes_nothing_and_throws_nothing() {
    let mut doc = scripted(
        "<!doctype html><body><input id=c type=checkbox><p id=ran></p><script>\
         setTimeout(function () {\
           var c = document.getElementById('c');\
           c.setSelectionRange(0, 1);\
           c.select();\
           document.getElementById('ran').textContent =\n             'ran:' + c.hasAttribute('value');\
         }, 0);</script></body>",
    );
    run_script(&mut doc);
    let ran = doc.query_selector("#ran").unwrap().unwrap();
    assert_eq!(
        doc.get_node(ran).unwrap().text_content(),
        "ran:false",
        "the statements after the calls ran, and no value was created"
    );
    let c = doc.query_selector("#c").unwrap().unwrap();
    assert!(
        doc.get_node(c)
            .unwrap()
            .element_data()
            .unwrap()
            .text_input_data()
            .is_none(),
        "a checkbox is not a text field"
    );
}
