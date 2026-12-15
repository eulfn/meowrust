//! The checks after page JavaScript are structural: every path that can run a page listener goes
//! through [`meow_shell::page::PageDoc::with_js`], which drains the clicks a listener asked for and
//! re-measures the tree, so no path can skip them (a review found `scrolled` once did). Each test
//! runs a listener for one entry point that puts the document past a limit the shell measures, and
//! expects the refusal page — the shell's own proof that the check ran before the next style pass.
//!
//! The limit is the text cap (2 MiB; a script may add 64 MiB), not nesting: the script natives
//! refuse an append at `MAX_TREE_DEPTH`, which is exactly `MAX_DEPTH + IMPLIED`, the depth the shell
//! itself refuses above, so a listener's own appends stop one level short of the swap
//! (`script_depth.rs` pins that limit; it reaches the swap by handing the page a deep document).
//!
//! `unload` is the one path that does not go through `with_js`: the document is being dropped, so it
//! plays no queued click and has no tree left to protect (the reason is at the method). `set_visible`
//! runs no page script in this build — no `visibilitychange` is dispatched — so there is nothing to
//! check after it.

use std::time::{Duration, Instant};

use blitz_dom::Document;
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::page::PageDoc;

/// Three mebibytes of rendered text, each write under the engine's 1 MiB string cap: past the
/// shell's 2 MiB text limit and well under the script's 64 MiB budget.
const TEXT: &str = "let t = 'x'.repeat(1024 * 1024);\
    for (let i = 0; i < 3; i++) { const p = document.createElement('p'); p.textContent = t; \
    document.body.appendChild(p); }";

fn page(html: &str) -> PageDoc {
    let mut page = meow_shell::build_page(html, "https://deep.test/", None);
    page.viewport_mut().window_size = (800, 600);
    page.resolve_frame(Timestamp::ZERO);
    page
}

fn assert_refused(page: &PageDoc, what: &str) {
    assert!(
        page.query_selector("#reason").unwrap().is_some(),
        "{what}: the page is not the refusal page after the listener put it over the text limit"
    );
}

#[test]
fn a_timer_is_checked_after() {
    let mut page = page(&format!(
        "<body><p>t</p><script>setTimeout(function () {{ {TEXT} }}, 0);</script></body>"
    ));
    std::thread::sleep(Duration::from_millis(20));
    assert!(page.tick(Instant::now()), "the timer ran");
    assert_refused(&page, "a timer");
}

#[test]
fn a_pointer_click_listener_is_checked_after() {
    let mut page = page(&format!(
        "<body><button id=b>b</button><script>document.getElementById('b').addEventListener('click', \
         function () {{ {TEXT} }});</script></body>"
    ));
    let id = page.query_selector("#b").unwrap().unwrap();
    let event = page
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
    assert_refused(&page, "a pointer click");
}

#[test]
fn an_enter_activation_is_checked_after() {
    let mut page = page(&format!(
        "<body><button id=b>b</button><script>document.getElementById('b').addEventListener('click', \
         function () {{ {TEXT} }});</script></body>"
    ));
    let id = page.query_selector("#b").unwrap().unwrap();
    assert!(page.set_focus_to(id), "the button takes focus");
    page.activate(false);
    assert_refused(&page, "Enter");
}

#[test]
fn a_scroll_listener_is_checked_after() {
    let mut page = page(&format!(
        "<body style=\"height:5000px\"><p>x</p><script>addEventListener('scroll', function () \
         {{ {TEXT} }});</script></body>"
    ));
    assert!(page.scroll_to(100.0), "the offset moved");
    assert_refused(&page, "a scroll");
}

#[test]
fn a_target_blank_listener_is_checked_after() {
    let mut page = page(&format!(
        "<body><a id=blank target=_blank href=/next style=\"display:block;height:40px\">n</a>\
         <script>document.getElementById('blank').addEventListener('click', function () \
         {{ {TEXT} }});</script></body>"
    ));
    let id = page.query_selector("#blank").unwrap().unwrap();
    let event = page
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(event)));
    assert!(page.blank_link_click(), "the press was on the blank link");
    assert_refused(&page, "a target=_blank click");
}
