//! `--input-probe` (Real input reaches the page through winit): a `--frames` run that, once the probe
//! page has painted and run its scripts, feeds the window the winit events a person's hand would make
//! through the shell's own `window_event`, so they take the path real input takes: the shell's key
//! handling, then blitz-shell's translation into the document's events. The run walks five steps and
//! prints one line after each:
//!
//! 1. a pointer move, a wheel turn and the keys of [`PROBE_TEXT`], typed into the page's field;
//! 2. a click on the page (the field loses the focus), then PageDown, which moves the viewport;
//! 3. Ctrl+F, `meow`, Enter: the find prompt, its query and the search;
//! 4. F1: the generated help page;
//! 5. Ctrl+L, `?probe=1` onto the page's own address, Enter: the address bar and the load it submits.
//!
//! `scripts/headless_input.sh` runs it under a headless compositor and fails unless every line says
//! what the step must have done.

use blitz_dom::{BaseDocument, LocalName};
use winit::dpi::PhysicalPosition;
use winit::event::{
    ButtonSource, ElementState, KeyEvent, Modifiers, MouseButton, MouseScrollDelta, PointerSource,
    ScrollSource, TouchPhase, WindowEvent,
};
use winit::keyboard::{
    Key, KeyCode, KeyLocation, ModifiersKeys, ModifiersState, NamedKey, PhysicalKey, SmolStr,
};

/// What the probe types into the page's focused `<input id=probe>`.
pub const PROBE_TEXT: &str = "meow";

/// The id of the input the probe page focuses and the report reads.
pub const PROBE_INPUT: &str = "probe";

/// Lines one wheel turn moves; negative is down the page, as a wheel turned toward the user is.
const WHEEL_LINES: f32 = -5.0;

/// What the address bar's Ctrl+L seeds (the page's own URL) is selected; one ArrowRight collapses
/// the selection to its end, so what is typed then is appended to the page's own address. The query
/// is no file of that name, so the load is the page's own file fetched again, under a URL that could
/// only come from this entry.
pub const ADDRESS_TAIL: &str = "?probe=1";

/// The frame the last line prints on: the run needs this many frames for all five steps.
pub const PROBE_LAST_FRAME: usize = 9;

/// The events of the probe's first step, in order: the pointer moves to `at` (the page under it gets
/// the hover a wheel scrolls), the wheel turns down, then each key of [`PROBE_TEXT`] is pressed and
/// released.
pub fn probe_events(at: PhysicalPosition<f64>) -> Vec<WindowEvent> {
    let mut events = vec![
        WindowEvent::PointerMoved {
            device_id: None,
            position: at,
            primary: true,
            source: PointerSource::Mouse,
        },
        WindowEvent::MouseWheel {
            device_id: None,
            delta: MouseScrollDelta::LineDelta(0.0, WHEEL_LINES),
            phase: TouchPhase::Moved,
            source: ScrollSource::Wheel,
        },
    ];
    events.extend(text_keys(PROBE_TEXT));
    events
}

/// A left press and its release on the page at `at`: the focus leaves the probe's field, so a key
/// that scrolls is the viewport's again.
pub fn page_click(at: PhysicalPosition<f64>) -> [WindowEvent; 2] {
    [ElementState::Pressed, ElementState::Released].map(|state| WindowEvent::PointerButton {
        device_id: None,
        state,
        position: at,
        primary: true,
        button: ButtonSource::Mouse(MouseButton::Left),
        is_macos_activation_click: false,
    })
}

/// One PageDown: down a viewport, for whichever of the page or the viewport has the keys.
pub fn page_down() -> [WindowEvent; 2] {
    press_release(KeyCode::PageDown, Key::Named(NamedKey::PageDown), None)
}

/// F1: the shell's own key for the generated help page.
pub fn f1() -> [WindowEvent; 2] {
    press_release(KeyCode::F1, Key::Named(NamedKey::F1), None)
}

/// Esc: closes the find prompt Enter left open, the way a person leaves it.
pub fn escape() -> [WindowEvent; 2] {
    press_release(KeyCode::Escape, Key::Named(NamedKey::Escape), None)
}

/// Ctrl+F, [`PROBE_TEXT`] and Enter: the find prompt, its query, and the search.
pub fn find_keys() -> Vec<WindowEvent> {
    chord_and_text(KeyCode::KeyF, 'f', PROBE_TEXT)
}

/// Ctrl+L, an ArrowRight (which collapses the selected seed to its end), [`ADDRESS_TAIL`], Enter: the
/// address bar, what is typed into it, and the load Enter submits.
pub fn address_keys() -> Vec<WindowEvent> {
    let mut events = vec![modifiers(true)];
    events.extend(press_release(
        KeyCode::KeyL,
        Key::Character(SmolStr::new("l")),
        None,
    ));
    events.push(modifiers(false));
    events.extend(press_release(
        KeyCode::ArrowRight,
        Key::Named(NamedKey::ArrowRight),
        None,
    ));
    events.extend(text_keys(ADDRESS_TAIL));
    events.extend(press_release(
        KeyCode::Enter,
        Key::Named(NamedKey::Enter),
        Some(SmolStr::new("\r")),
    ));
    events
}

/// A Ctrl chord, then `text` typed, then Enter: the modifiers change once at each end of the chord
/// because the shell reads them from `ModifiersChanged`, as it does for a real keyboard.
fn chord_and_text(code: KeyCode, ch: char, text: &str) -> Vec<WindowEvent> {
    let mut events = vec![modifiers(true)];
    events.extend(press_release(
        code,
        Key::Character(SmolStr::new(ch.to_string())),
        None,
    ));
    events.push(modifiers(false));
    events.extend(text_keys(text));
    events.extend(press_release(
        KeyCode::Enter,
        Key::Named(NamedKey::Enter),
        Some(SmolStr::new("\r")),
    ));
    events
}

fn modifiers(control: bool) -> WindowEvent {
    let (state, keys) = if control {
        (ModifiersState::CONTROL, ModifiersKeys::LCONTROL)
    } else {
        (ModifiersState::empty(), ModifiersKeys::empty())
    };
    WindowEvent::ModifiersChanged(Modifiers::new(state, keys))
}

/// Each character of `text`, pressed and released with the character as its text.
fn text_keys(text: &str) -> Vec<WindowEvent> {
    let mut events = Vec::new();
    for ch in text.chars() {
        let text = SmolStr::new(ch.to_string());
        events.extend(press_release(
            key_code(ch),
            Key::Character(text.clone()),
            Some(text),
        ));
    }
    events
}

/// The physical key a character sits on, on a US layout: the probe types its own word and one
/// address, so these are the only keys it names.
fn key_code(ch: char) -> KeyCode {
    match ch {
        'a' => KeyCode::KeyA,
        'b' => KeyCode::KeyB,
        'e' => KeyCode::KeyE,
        'h' => KeyCode::KeyH,
        'k' => KeyCode::KeyK,
        'l' => KeyCode::KeyL,
        'm' => KeyCode::KeyM,
        'o' => KeyCode::KeyO,
        'p' => KeyCode::KeyP,
        'r' => KeyCode::KeyR,
        's' => KeyCode::KeyS,
        'w' => KeyCode::KeyW,
        '1' => KeyCode::Digit1,
        ':' => KeyCode::Semicolon,
        '/' | '?' => KeyCode::Slash,
        '=' => KeyCode::Equal,
        other => unreachable!("the probe types no {other:?}"),
    }
}

fn press_release(code: KeyCode, logical: Key, text: Option<SmolStr>) -> [WindowEvent; 2] {
    [
        key(code, logical.clone(), text.clone(), ElementState::Pressed),
        key(code, logical, None, ElementState::Released),
    ]
}

fn key(code: KeyCode, logical: Key, text: Option<SmolStr>, state: ElementState) -> WindowEvent {
    WindowEvent::KeyboardInput {
        device_id: None,
        event: KeyEvent {
            physical_key: PhysicalKey::Code(code),
            logical_key: logical.clone(),
            text: text.clone(),
            location: KeyLocation::Standard,
            state,
            repeat: false,
            text_with_all_modifiers: text,
            key_without_modifiers: logical,
        },
        is_synthetic: false,
    }
}

/// The first step's line: how far the viewport scrolled and what the probe input holds, as
/// `input-probe: scrolled=<y> typed=<text>`.
pub fn probe_report(doc: &BaseDocument) -> String {
    let scrolled = doc.viewport_scroll().y;
    let typed = doc
        .get_element_by_id(PROBE_INPUT)
        .and_then(|id| doc.get_node(id))
        .and_then(|node| node.element_data())
        .map(|element| match element.text_input_data() {
            Some(data) => data.editor.raw_text().to_string(),
            None => element
                .attr(LocalName::from("value"))
                .unwrap_or_default()
                .to_owned(),
        })
        .unwrap_or_default();
    format!("input-probe: scrolled={scrolled} typed={typed}")
}

/// The second step's line: `input-probe: page-down scrolled=<y>`.
pub fn page_down_report(doc: &BaseDocument) -> String {
    format!(
        "input-probe: page-down scrolled={}",
        doc.viewport_scroll().y
    )
}

/// The third step's line: `input-probe: find-status <title>` — the find status the shell puts in
/// the title once Enter has searched.
pub fn find_report(title: &str) -> String {
    format!("input-probe: find-status {title}")
}

/// The fourth step's line: `input-probe: f1-title <title>`.
pub fn title_report(title: &str) -> String {
    format!("input-probe: f1-title {title}")
}

/// The fifth step's line: `input-probe: address url=<url> title=<title>` — the tab's own URL, which
/// is what its address bar shows.
pub fn address_report(url: Option<&str>, title: &str) -> String {
    format!(
        "input-probe: address url={} title={title}",
        url.unwrap_or("none")
    )
}
