//! D67: the desktop colour scheme reaches a page. With the document's viewport `color_scheme` set to
//! dark, a `@media (prefers-color-scheme: dark)` rule resolves against the dark device — no window,
//! no compositor. The scheme itself comes from [`meow_shell::scheme`] (portal / `GTK_THEME`), and
//! Ctrl+Shift+D flips it; this file proves the wiring between the setting and the resolved style.

use blitz_traits::shell::ColorScheme;
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::nav::{Action, key_action};
use winit::keyboard::KeyCode;

/// `color` of `#probe` with the viewport scheme set to `scheme`, after a full resolve.
fn probe(html: &str, scheme: ColorScheme) -> String {
    let mut page = build_page(html, "file:///tmp/dark-mode.html", None);
    page.viewport_mut().window_size = (400, 300);
    page.viewport_mut().color_scheme = scheme;
    page.resolve_frame(Timestamp::ZERO);
    let id = page.get_element_by_id("probe").expect("#probe");
    page.resolved_style_value(id, "color")
}

#[test]
fn a_page_follows_the_scheme_through_prefers_color_scheme() {
    let html = "<!doctype html><meta charset=utf-8><style>\
        body { color: rgb(10, 20, 30); }\
        @media (prefers-color-scheme: dark) { body { color: rgb(200, 210, 220); } }\
        </style><body id=probe>text</body>";
    assert_eq!(probe(html, ColorScheme::Light), "rgb(10, 20, 30)");
    assert_eq!(probe(html, ColorScheme::Dark), "rgb(200, 210, 220)");
}

#[test]
fn a_built_in_page_is_dark_when_the_scheme_is_dark() {
    let mut page = build_page(
        meow_shell::store::Store::for_data_home(std::env::temp_dir())
            .start_page()
            .as_str(),
        meow_shell::store::START_URL,
        None,
    );
    page.viewport_mut().window_size = (400, 300);
    page.viewport_mut().color_scheme = ColorScheme::Dark;
    page.resolve_frame(Timestamp::ZERO);
    let body = page.query_selector_all("body").expect("body")[0];
    assert_eq!(
        page.resolved_style_value(body, "background-color"),
        "rgb(27, 27, 27)"
    );
    assert_eq!(
        page.resolved_style_value(body, "color"),
        "rgb(232, 232, 232)"
    );
}

#[test]
fn ctrl_shift_d_is_the_toggle_and_ctrl_d_stays_the_bookmark() {
    assert_eq!(
        key_action(false, true, false, true, KeyCode::KeyD, None),
        Action::ToggleDark
    );
    assert_eq!(
        key_action(false, true, false, false, KeyCode::KeyD, None),
        Action::Bookmark
    );
}
