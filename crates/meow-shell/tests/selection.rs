//! Text selection, window-free (D49): a mouse drag over the page's text selects it, Ctrl+A selects all
//! of it, and both are read back with `get_selected_text` — which is the text Ctrl+C then copies. The
//! drag and the copy themselves are blitz-dom's; what these tests pin is that the window's event path
//! reaches them and that select-all is ours.

use blitz_dom::Document;
use blitz_dom::NodeId;
use blitz_traits::events::{
    BlitzPointerEvent, MouseEventButtons, PointerCoords, UiEvent, UiEventData,
};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::{page_wants_keys, select_all_text};
use meow_shell::page::PageDoc;

/// Two one-line paragraphs with a script, so the page is built the way a real page is (the engine
/// routes its events through the same driver as a script-free one).
const PAGE: &str = "<!doctype html><meta charset=utf-8>\
    <body style=\"margin:0;font:16px monospace\">\
    <p id=\"one\">alpha beta</p><p id=\"two\">gamma delta</p>\
    <script>var ready = 1;</script></body>";

const TEXT: &str = "alpha beta gamma delta";

fn page() -> PageDoc {
    let mut doc = build_page(PAGE, "file:///tmp/selection.html", None);
    doc.viewport_mut().window_size = (320, 200);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// A point whose hit test lands on `node` at byte `offset`. The document's own `find_text_position`
/// decides, so the test never guesses glyph positions: it walks x at the row's mid height and panics
/// naming the offset it could not reach.
fn point_for(page: &PageDoc, node: NodeId, offset: usize) -> (f32, f32) {
    let centre = page
        .get_node(node)
        .expect("node")
        .synthetic_click_event_data(Default::default())
        .coords;
    let y = centre.page_y;
    let mut x = (centre.page_x - 200.0).max(1.0);
    while x < centre.page_x + 200.0 {
        if page.find_text_position(x, y) == Some((node, offset)) {
            return (x, y);
        }
        x += 0.5;
    }
    panic!("no point in the row at y={y} maps to offset {offset}");
}

/// A mouse event at `(x, y)` with `buttons` held: a synthetic event moved to that point, which is the
/// shape of the events the window forwards.
fn pointer(page: &PageDoc, (x, y): (f32, f32), buttons: MouseEventButtons) -> BlitzPointerEvent {
    let body = page.query_selector("body").unwrap().expect("body");
    let mut event = page
        .get_node(body)
        .expect("body")
        .synthetic_click_event_data(Default::default());
    event.coords = PointerCoords {
        page_x: x,
        page_y: y,
        client_x: x,
        client_y: y,
        screen_x: x,
        screen_y: y,
    };
    event.buttons = buttons;
    event
}

/// Press at `from`, move to `to`, release there: the three events one mouse drag makes.
fn drag(page: &mut PageDoc, from: (f32, f32), to: (f32, f32)) {
    let down = pointer(page, from, MouseEventButtons::Primary);
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(down)));
    let moved = pointer(page, to, MouseEventButtons::Primary);
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(moved)));
    let up = pointer(page, to, MouseEventButtons::None);
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(up)));
}

#[test]
fn a_drag_selects_from_the_first_word_to_the_last() {
    let mut page = page();
    let one = page.get_element_by_id("one").expect("one");
    let two = page.get_element_by_id("two").expect("two");
    let from = point_for(&page, one, 0);
    let to = point_for(&page, two, "gamma delta".len());

    drag(&mut page, from, to);

    // Each inline root's whole text, joined by a space (the quote of `get_selected_text`).
    assert_eq!(page.get_selected_text().as_deref(), Some(TEXT));
}

#[test]
fn a_drag_inside_one_paragraph_selects_only_what_it_covers() {
    let mut page = page();
    let one = page.get_element_by_id("one").expect("one");
    let from = point_for(&page, one, 0);
    let to = point_for(&page, one, "alpha".len());

    drag(&mut page, from, to);

    assert_eq!(page.get_selected_text().as_deref(), Some("alpha"));
}

#[test]
fn ctrl_a_selects_the_whole_page() {
    let mut page = page();

    assert!(select_all_text(&mut page), "the page has text to select");

    assert_eq!(page.get_selected_text().as_deref(), Some(TEXT));
}

#[test]
fn ctrl_a_on_a_page_without_text_selects_nothing() {
    let mut page = build_page(
        "<!doctype html><body><p></p></body>",
        "file:///tmp/empty.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);

    assert!(!select_all_text(&mut page));
    assert_eq!(page.get_selected_text(), None);
}

/// A selection made only of an inline box — a control, an image — is a selection: `rangeCount` is 1
/// and `isCollapsed` false, as a browser reads them. The two properties must not build the selected
/// text to find that out: a page's timer could make that O(page text) per read.
#[test]
fn a_selection_of_an_inline_box_alone_is_a_range() {
    let mut page = build_page(
        "<!doctype html><meta charset=utf-8>\
         <body style=\"margin:0;font:16px monospace\"><p id=pic><input id=box></p><p id=out></p>\
         <script>\
           function report(tag) {\
             var s = window.getSelection();\
             document.getElementById('out').textContent = tag + ':' + s.rangeCount + '|' + s.isCollapsed;\
           }\
           setTimeout(function () { report('empty'); }, 0);\
           setTimeout(function () { report('selected'); }, 1000);\
         </script></body>",
        "file:///tmp/selection-box.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);
    let out = |page: &PageDoc| {
        let id = page.get_element_by_id("out").expect("out");
        page.get_node(id).expect("out").text_content()
    };
    let start = std::time::Instant::now();
    page.tick(start);
    assert_eq!(
        out(&page),
        "empty:0|true",
        "a fresh document selects nothing"
    );

    assert!(select_all_text(&mut page), "the page has one box to select");
    assert_eq!(
        page.get_selected_text(),
        None,
        "a selection of inline boxes carries no text"
    );
    page.tick(start + std::time::Duration::from_secs(1));
    assert_eq!(
        out(&page),
        "selected:1|false",
        "an inline box alone is still a range"
    );
}

#[test]
fn a_focused_text_field_keeps_ctrl_a_for_itself() {
    let mut page = build_page(
        "<!doctype html><body style=\"margin:0;font:16px monospace\">\
         <p id=\"one\">alpha beta</p><input id=\"field\" value=\"hello world\"></body>",
        "file:///tmp/field.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);
    let text_only = page.get_element_by_id("one").expect("one");
    assert!(
        !page_wants_keys(&page),
        "no field has focus, so the page's own keys are the shell's"
    );
    let from = point_for(&page, text_only, 0);
    drag(&mut page, from, from);

    // Click the field: from then on it is the one that selects its own text, so the shell hands Ctrl+A
    // (and Ctrl+C) to the page.
    let field = page.get_element_by_id("field").expect("field");
    let click = page
        .get_node(field)
        .expect("field")
        .synthetic_click_event_data(Default::default());
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(click.clone())));
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(click)));

    assert!(page_wants_keys(&page), "the field has focus");
    assert_eq!(
        page.get_selected_text(),
        None,
        "the page's own selection is not what a focused field is selecting"
    );
}

/// A page of `n` atomic inline boxes between two characters: the text layout holds one U+FFFC per
/// box, and the selected text is the two characters around them.
fn page_with_inputs(n: usize) -> PageDoc {
    let mut body = String::with_capacity(n * 7 + 32);
    body.push('a');
    for _ in 0..n {
        body.push_str("<input>");
    }
    body.push('b');
    let html = format!(
        "<!doctype html><meta charset=utf-8><body style=\"margin:0;font:16px monospace\"><p>{body}</p></body>"
    );
    let mut doc = build_page(&html, "file:///tmp/selection-many.html", None);
    doc.viewport_mut().window_size = (320, 200);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// Reading the selected text over many inline boxes must not rescan every box for each U+FFFC
/// character the selection covers: that is quadratic in one native call no script deadline can
/// interrupt, and 40 000 boxes put it far past this bound while a per-layout lookup stays far under.
#[test]
fn selected_text_over_many_inline_boxes_is_not_quadratic() {
    let mut small = page_with_inputs(8);
    assert!(select_all_text(&mut small), "the page has text to select");
    assert_eq!(small.get_selected_text().as_deref(), Some("ab"));

    let mut page = page_with_inputs(40_000);
    assert!(select_all_text(&mut page), "the page has text to select");
    let started = std::time::Instant::now();
    let text = page.get_selected_text();
    let elapsed = started.elapsed();
    assert_eq!(text.as_deref(), Some("ab"), "an inline box is not text");
    assert!(
        elapsed < std::time::Duration::from_secs(1),
        "get_selected_text over 40 000 inline boxes took {elapsed:?}"
    );
}

/// `window.getSelection()` reads the selection blitz-dom keeps for the shell: the text Ctrl+C copies,
/// one range while it is not empty, and collapsed when nothing is selected; `removeAllRanges()` clears
/// it through the document. Nodes and offsets are out of scope, so the object has none.
#[test]
fn a_script_reads_and_clears_the_pages_selection() {
    let mut page = build_page(
        "<!doctype html><meta charset=utf-8>\
         <body style=\"margin:0;font:16px monospace\">\
         <p id=\"one\">alpha beta</p><p id=\"two\">gamma delta</p><p id=\"out\"></p>\
         <script>\
           function report(tag) {\
             var s = window.getSelection();\
             document.getElementById('out').textContent =\
               tag + ':' + s.toString() + '|' + s.rangeCount + '|' + s.isCollapsed;\
           }\
           setTimeout(function () { report('first'); }, 0);\
           setTimeout(function () { report('second'); }, 1000);\
           setTimeout(function () { window.getSelection().removeAllRanges(); report('third'); }, 2000);\
         </script></body>",
        "file:///tmp/selection.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);
    let out = |page: &PageDoc| {
        let id = page.get_element_by_id("out").expect("out");
        page.get_node(id).expect("out").text_content()
    };
    let start = std::time::Instant::now();
    page.tick(start);
    assert_eq!(
        out(&page),
        "first:|0|true",
        "a fresh document selects nothing"
    );

    let one = page.get_element_by_id("one").expect("one");
    let two = page.get_element_by_id("two").expect("two");
    let from = point_for(&page, one, 0);
    let to = point_for(&page, two, "gamma delta".len());
    drag(&mut page, from, to);

    // The script reads the same text the shell's copy would, as one range that is not collapsed.
    page.tick(start + std::time::Duration::from_secs(1));
    assert_eq!(out(&page), format!("second:{TEXT}|1|false"));

    // `removeAllRanges` empties the document's selection, not just the object the script holds.
    page.tick(start + std::time::Duration::from_secs(2));
    assert_eq!(out(&page), "third:|0|true");
    assert_eq!(page.get_selected_text(), None);
}
