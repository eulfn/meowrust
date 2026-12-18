//! A page hears `resize` at the window when its viewport's CSS size changes: the window was resized,
//! or the tab's zoom changed. Pages lay themselves out again from a `resize` listener.

use std::time::Instant;

use blitz_traits::time::Timestamp;
use meow_shell::page::PageDoc;

fn page(html: &str) -> PageDoc {
    let mut page = meow_shell::build_page(html, "https://resize.test/", None);
    page.viewport_mut().window_size = (800, 600);
    page.resolve_frame(Timestamp::ZERO);
    page
}

fn text(doc: &PageDoc, id: &str) -> String {
    let n = doc.get_element_by_id(id).unwrap();
    doc.get_node(n).unwrap().text_content()
}

const COUNTER: &str = "<body><p id=o>0</p><script>
    let count = 0;
    window.addEventListener('resize', function (e) {
      count++;
      document.getElementById('o').textContent = [count, innerWidth, innerHeight, e.type,
        e.target === window, e.bubbles, e.cancelable].join('|');
    });
    </script></body>";

#[test]
fn a_new_window_size_fires_one_resize_with_the_new_size() {
    let mut doc = page(COUNTER);
    doc.tick(Instant::now());
    assert_eq!(
        text(&doc, "o"),
        "0",
        "the size the page was built with is no resize"
    );

    doc.viewport_mut().window_size = (1000, 700);
    assert!(doc.tick(Instant::now()), "the tick ran a listener");
    assert_eq!(text(&doc, "o"), "1|1000|700|resize|true|false|false");

    doc.tick(Instant::now());
    assert_eq!(
        text(&doc, "o"),
        "1|1000|700|resize|true|false|false",
        "no change, no event"
    );
}

#[test]
fn several_size_changes_between_ticks_are_one_event() {
    let mut doc = page(COUNTER);
    doc.tick(Instant::now());
    doc.viewport_mut().window_size = (900, 600);
    doc.viewport_mut().window_size = (950, 650);
    doc.tick(Instant::now());
    assert_eq!(text(&doc, "o"), "1|950|650|resize|true|false|false");
    // Back to where it started is still a change from what the page last saw.
    doc.viewport_mut().window_size = (800, 600);
    doc.tick(Instant::now());
    assert!(
        text(&doc, "o").starts_with("2|800|600|"),
        "{}",
        text(&doc, "o")
    );
}

#[test]
fn a_zoom_changes_the_css_size_and_fires_resize() {
    let mut doc = page(COUNTER);
    doc.tick(Instant::now());
    doc.viewport_mut().zoom = 2.0;
    doc.tick(Instant::now());
    assert!(
        text(&doc, "o").starts_with("1|400|300|"),
        "{}",
        text(&doc, "o")
    );
}

#[test]
fn the_onresize_property_is_called_too() {
    let mut doc = page(
        "<body><p id=o>none</p><script>
         window.onresize = function () { document.getElementById('o').textContent = 'heard'; };
         </script></body>",
    );
    doc.tick(Instant::now());
    doc.viewport_mut().window_size = (640, 480);
    doc.tick(Instant::now());
    assert_eq!(text(&doc, "o"), "heard");
}
