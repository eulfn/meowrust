//! Window-free navigation controller: entry -> load -> history, over file:// fixtures.

use std::path::PathBuf;

use meow_shell::nav::{Action, Navigator, key_action};
use winit::keyboard::KeyCode;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn url(name: &str) -> String {
    format!("file://{}", dir().join(name).display())
}

fn nav() -> Navigator {
    let mut nav = Navigator::new(dir());
    nav.start("nav_a.html");
    nav
}

#[test]
fn entry_loads_and_pushes_history() {
    let mut nav = nav();
    let page = nav.enter(&url("nav_b.html"));
    assert!(!page.failed && page.html.contains("page b"));
    assert_eq!(nav.current().unwrap().as_str(), url("nav_b.html"));
    let back = nav.back().unwrap();
    assert!(back.html.contains("page a"));
    assert!(nav.back().is_none());
    assert!(nav.forward().unwrap().html.contains("page b"));
    assert!(nav.forward().is_none());
    assert!(nav.reload().unwrap().html.contains("page b"));
}

#[test]
fn a_relative_entry_resolves_against_cwd() {
    let mut nav = nav();
    assert!(nav.enter("nav_b.html").html.contains("page b"));
}

#[test]
fn a_failed_load_is_an_error_page_and_not_in_history() {
    let mut nav = nav();
    let missing = url("no_such_page.html");
    let page = nav.enter(&missing);
    assert!(page.failed);
    assert!(page.html.contains("Cannot load this page") && page.html.contains("no_such_page.html"));
    assert_eq!(nav.current().unwrap().as_str(), url("nav_a.html"));
    assert!(nav.back().is_none());
}

#[test]
fn a_bad_or_empty_entry_is_an_error_page() {
    let mut nav = nav();
    assert!(nav.enter("").failed);
    assert!(nav.enter("http://").failed);
    assert_eq!(nav.current().unwrap().as_str(), url("nav_a.html"));
}

#[test]
fn the_error_page_escapes_the_target() {
    let page = Navigator::new(dir()).enter("http://<script>x</script>");
    assert!(page.failed);
    assert!(!page.html.contains("<script>"));
}

#[test]
fn an_entry_after_back_drops_forward() {
    let mut nav = nav();
    nav.enter(&url("nav_b.html"));
    nav.back();
    nav.enter(&url("nav_a.html"));
    assert!(nav.forward().is_none());
}

#[test]
fn keys_map_to_actions() {
    let k = |editing, ctrl, alt, key, text| key_action(editing, ctrl, alt, false, key, text);
    assert_eq!(k(false, true, false, KeyCode::KeyL, None), Action::Focus);
    assert_eq!(k(false, true, false, KeyCode::KeyR, None), Action::Reload);
    assert_eq!(k(false, false, false, KeyCode::F5, None), Action::Reload);
    assert_eq!(
        k(false, false, true, KeyCode::ArrowLeft, None),
        Action::Back
    );
    assert_eq!(
        k(false, false, true, KeyCode::ArrowRight, None),
        Action::Forward
    );
    assert_eq!(
        k(false, false, false, KeyCode::ArrowLeft, None),
        Action::Pass
    );
    assert_eq!(
        k(false, false, false, KeyCode::KeyL, Some("l")),
        Action::Pass
    );
    assert_eq!(
        k(true, false, false, KeyCode::KeyA, Some("a")),
        Action::Type("a".into())
    );
    assert_eq!(
        k(true, false, false, KeyCode::Enter, Some("\r")),
        Action::Submit
    );
    assert_eq!(k(true, false, false, KeyCode::Escape, None), Action::Cancel);
    assert_eq!(
        k(true, false, false, KeyCode::Backspace, None),
        Action::Backspace
    );
    assert_eq!(
        k(true, true, false, KeyCode::KeyL, Some("l")),
        Action::Swallow
    );
    assert_eq!(k(true, false, false, KeyCode::F5, None), Action::Swallow);
}

#[test]
fn url_entry_selection_semantics() {
    use meow_shell::nav::UrlEntry;
    let seeded = || UrlEntry::seed("file:///a/small.html".into());
    let mut e = seeded();
    assert!(e.title().contains("[file:///a/small.html]"));
    e.type_str("/x");
    e.type_str("y");
    assert_eq!(e.text, "/xy");
    assert!(e.title().contains("/xy_"));
    let mut e = seeded();
    e.backspace();
    assert_eq!(e.text, "");
    e.type_str("ab");
    e.backspace();
    assert_eq!(e.text, "a");
    // Enter on an untouched seed submits the seeded URL unchanged.
    assert_eq!(seeded().text, "file:///a/small.html");
    let mut e = seeded();
    e.type_str("q");
    e.select_all();
    e.type_str("z");
    assert_eq!(e.text, "z");
    assert_eq!(
        key_action(true, true, false, false, KeyCode::KeyA, Some("a")),
        Action::SelectAll
    );
}

#[test]
fn a_link_opened_in_a_new_tab_follows_the_same_rules_as_a_click() {
    let nav = nav(); // on a file:// page, so file links are allowed
    let (mut tab, page) = nav.open_link(url("nav_b.html").parse().unwrap());
    assert!(!page.failed && page.html.contains("page b"));
    assert_eq!(tab.current().unwrap().as_str(), url("nav_b.html"));
    assert!(tab.back().is_none(), "a new tab starts its own history");
    // The opener is untouched.
    assert_eq!(nav.current().unwrap().as_str(), url("nav_a.html"));

    // Unsupported schemes are refused with no request, exactly like `go`.
    let (tab, page) = nav.open_link("javascript:alert(1)".parse().unwrap());
    assert!(page.html.contains("unsupported link scheme javascript"));
    assert!(tab.current().is_none());

    // From a web page a file link is refused; from no page at all too.
    let web = Navigator::new(dir());
    let (_, page) = web.open_link(url("nav_b.html").parse().unwrap());
    assert!(page.html.contains("cannot open a local file"));
}
