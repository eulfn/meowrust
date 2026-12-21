//! Window-free navigation controller: entry -> load -> history, over file:// fixtures.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use blitz_traits::time::Timestamp;
use meow_nav::Url;
use meow_shell::interact::{LinkNav, NavRequest, link_at, scroll_to};
use meow_shell::nav::{Action, Download, Navigator, Next, key_action, mouse_action};
use meow_shell::{build_document, build_page};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn url(name: &str) -> String {
    format!("file://{}", dir().join(name).display())
}

fn nav() -> Navigator {
    let mut nav = Navigator::new(dir());
    nav.start("./nav_a.html");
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
    assert!(nav.enter("./nav_b.html").html.contains("page b"));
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
fn ctrl_shift_s_asks_for_a_screenshot() {
    let k = |ctrl, shift, alt, key| key_action(false, ctrl, alt, shift, key, None);
    assert_eq!(k(true, true, false, KeyCode::KeyS), Action::Screenshot);
    // Plain Ctrl+S is not the shell's: a screenshot is Ctrl+Shift+S, and nothing else binds Ctrl+S.
    assert_eq!(k(true, false, false, KeyCode::KeyS), Action::Pass);
    // Nor is Alt+S, whatever Shift says.
    assert_eq!(k(true, true, true, KeyCode::KeyS), Action::Pass);
}

#[test]
fn select_all_and_copy_keys_map_to_actions() {
    let k = |editing, ctrl, key| key_action(editing, ctrl, false, false, key, None);
    // On a page, Ctrl+A is the page's select-all; while editing the entry it selects the entry.
    assert_eq!(k(false, true, KeyCode::KeyA), Action::SelectAllPage);
    assert_eq!(k(true, true, KeyCode::KeyA), Action::SelectAll);
    // On a page Ctrl+C is never the shell's: a page selection or a focused text field copies through
    // the page. While editing, the page never sees it, and it copies the entry's selection (D386).
    assert_eq!(k(false, true, KeyCode::KeyC), Action::Pass);
    assert_eq!(k(true, true, KeyCode::KeyC), Action::Copy);
}

#[test]
fn zoom_keys_map_to_actions() {
    let k = |ctrl, alt, key| key_action(false, ctrl, alt, false, key, None);
    assert_eq!(k(true, false, KeyCode::Equal), Action::ZoomIn);
    assert_eq!(k(true, false, KeyCode::Minus), Action::ZoomOut);
    assert_eq!(k(true, false, KeyCode::Digit0), Action::ZoomReset);
    // Without Ctrl they belong to the page.
    assert_eq!(k(false, false, KeyCode::Equal), Action::Pass);
    assert_eq!(k(false, false, KeyCode::Minus), Action::Pass);
    assert_eq!(k(false, false, KeyCode::Digit0), Action::Pass);
    // Ctrl+1..9 are still tab switches, not zoom.
    assert_eq!(k(true, false, KeyCode::Digit1), Action::GotoTab(0));
    assert_eq!(k(true, false, KeyCode::Digit9), Action::GotoTab(8));
    // While an entry is being typed the key is swallowed, as the other shortcuts are.
    assert_eq!(
        key_action(true, true, false, false, KeyCode::Equal, None),
        Action::Swallow
    );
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

/// `/a` redirects to `/dir/b.html`, which carries a relative link. Answers both requests.
fn serve_redirect() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        use std::io::{Read, Write};
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let response = if String::from_utf8_lossy(&request).starts_with("GET /a ") {
                "HTTP/1.1 302 Found\r\nLocation: /dir/b.html\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
            } else {
                let body = r#"<html><head><title>b</title></head><body><a id="rel" href="c.html">c</a></body></html>"#;
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            let _ = stream.write_all(response.as_bytes());
        }
    });
    base
}

#[test]
fn a_redirected_page_bases_links_history_and_its_url_on_the_final_url() {
    let base = serve_redirect();
    let requested = Url::parse(&format!("{base}a")).unwrap();
    let final_url = format!("{base}dir/b.html");
    let mut nav = Navigator::new(".".into());

    let page = nav.go(requested.clone(), Download::Allow);
    assert!(!page.failed, "{}", page.html);
    assert!(page.html.contains("c.html"));
    assert_eq!(page.url, final_url, "the title-bar URL is the final URL");
    assert_eq!(
        nav.current().unwrap().as_str(),
        final_url,
        "history stores it"
    );

    // `build_page` builds the document base from `page.target`: a relative link must resolve under
    // /dir/, not under / (where the redirect was requested).
    let doc = build_document(&page.html, &page.target, None);
    let id = doc.query_selector("#rel").unwrap().unwrap();
    assert_eq!(
        link_at(&doc, id).unwrap().as_str(),
        format!("{base}dir/c.html")
    );
}

fn header_of<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// A page's `Referrer-Policy` is the next navigation's: `/one` answers `origin` and links to `/two`,
/// and the request for `/two` carries the origin only.
#[test]
fn a_pages_referrer_policy_travels_to_the_next_links_request() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut request = [0u8; 2048];
            let read = stream.read(&mut request).unwrap_or(0);
            let head = String::from_utf8_lossy(&request[..read]).into_owned();
            let one = head.starts_with("GET /one ");
            let (policy, body) = if one {
                (
                    "Referrer-Policy: origin\r\n",
                    r#"<html><head><title>one</title></head><body><a id=l href="/two">two</a></body></html>"#,
                )
            } else {
                (
                    "",
                    "<html><head><title>two</title></head><body>two</body></html>",
                )
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n{policy}\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            tx.send(head).ok();
        }
    });

    let mut nav = Navigator::new(".".into());
    let page = nav.enter(&format!("{base}one"));
    assert!(!page.failed, "{}", page.html);
    assert_eq!(
        page.referrer_policy,
        meow_net::ReferrerPolicy::Origin,
        "the response's header is on the page"
    );
    let page = nav.go(Url::parse(&format!("{base}two")).unwrap(), Download::Allow);
    assert!(!page.failed, "{}", page.html);

    let first = rx.recv().expect("the first request");
    let second = rx.recv().expect("the second request");
    assert_eq!(header_of(&first, "referer"), None, "{first}");
    assert_eq!(
        header_of(&second, "referer"),
        Some(base.as_str()),
        "the page's policy was not applied to the link's request: {second}"
    );
}

#[test]
fn alt_home_f5_and_escape_map_to_the_right_actions() {
    let k = |ctrl, alt, key| key_action(false, ctrl, alt, false, key, None);
    assert_eq!(k(false, true, KeyCode::Home), Action::Home);
    // Home with no modifier still scrolls the page.
    assert_eq!(k(false, false, KeyCode::Home), Action::Pass);
    // F5 is Reload, exactly like Ctrl+R.
    assert_eq!(k(false, false, KeyCode::F5), Action::Reload);
    assert_eq!(k(true, false, KeyCode::KeyR), Action::Reload);
    // A top-level load is synchronous here, so Escape while not editing stays inert: it is the
    // page's key, never Cancel.
    assert_eq!(k(false, false, KeyCode::Escape), Action::Pass);
    assert_eq!(
        key_action(true, false, false, false, KeyCode::Escape, None),
        Action::Cancel
    );
}

#[test]
fn mouse_side_buttons_map_to_history_actions() {
    assert_eq!(mouse_action(MouseButton::Back), Some(Action::Back));
    assert_eq!(mouse_action(MouseButton::Forward), Some(Action::Forward));
    for button in [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::Button6,
    ] {
        assert_eq!(mouse_action(button), None, "{button:?} is not ours");
    }
}

#[test]
fn alt_home_returns_to_the_page_the_window_opened_with() {
    let mut nav = nav(); // started on nav_a.html
    nav.enter(&url("nav_b.html"));
    let home = nav.home().expect("the start target is kept");
    assert!(home.html.contains("page a"), "{}", home.html);
    // It lands as a new history entry, so Back goes to where we were.
    assert_eq!(nav.current().unwrap().as_str(), url("nav_a.html"));
    assert!(nav.back().unwrap().html.contains("page b"));
}

#[test]
fn a_navigator_without_a_start_target_has_no_home() {
    let mut nav = Navigator::new(dir());
    assert!(nav.home().is_none());
}

#[test]
fn about_blank_shows_the_blank_page_and_enters_history() {
    let mut nav = nav();
    let page = nav.enter("about:blank");
    assert!(!page.failed, "{}", page.html);
    assert_eq!(page.url, "about:blank");
    assert_eq!(page.html, meow_shell::BLANK_PAGE);
    assert_eq!(nav.current().unwrap().as_str(), "about:blank");
    assert!(nav.back().unwrap().html.contains("page a"));
}

/// Runs a `Next` that must be a load, the way the window's worker does, and lands it.
fn land(nav: &mut Navigator, next: Next) -> meow_shell::nav::Page {
    let Next::Load(load) = next else {
        panic!("a GET history move is a load");
    };
    nav.land(load.run())
}

fn three_deep() -> Navigator {
    let mut nav = nav();
    nav.enter(&url("nav_b.html"));
    nav.enter(&url("nav_c.html"));
    assert_eq!(nav.current().unwrap().as_str(), url("nav_c.html"));
    nav
}

#[test]
fn a_double_back_before_the_first_load_lands_moves_two_entries() {
    // U7: the first Back's load is abandoned (one pending load per window) when the second starts, so the
    // second must step from the entry the user is heading to, not from the one still shown.
    let mut nav = three_deep();
    let first = nav.back_next().expect("an earlier entry");
    let second = nav.back_next().expect("one further back");
    drop(first); // abandoned by the window before it ran
    let page = land(&mut nav, second);
    assert!(page.html.contains("page a"), "{}", page.html);
    assert_eq!(nav.current().unwrap().as_str(), url("nav_a.html"));
    assert!(nav.back_next().is_none(), "that was the first entry");

    // A Forward from there is one step.
    let page = nav.forward().expect("a later entry");
    assert!(page.html.contains("page b"), "{}", page.html);
    assert_eq!(nav.current().unwrap().as_str(), url("nav_b.html"));
}

#[test]
fn back_stepped_after_the_first_load_landed_is_still_one_step_each() {
    let mut nav = three_deep();
    let first = nav.back_next().unwrap();
    assert!(land(&mut nav, first).html.contains("page b"));
    let second = nav.back_next().unwrap();
    assert!(land(&mut nav, second).html.contains("page a"));
}

#[test]
fn a_stopped_back_is_forgotten_so_the_next_one_steps_from_the_page_on_screen() {
    let mut nav = three_deep();
    drop(nav.back_next().unwrap()); // Esc
    nav.forget_moves();
    let again = nav.back_next().unwrap();
    assert!(land(&mut nav, again).html.contains("page b"));
}

#[test]
fn a_back_during_a_typed_load_steps_from_the_entry_that_load_replaces() {
    let mut nav = three_deep();
    drop(nav.back_next().unwrap());
    // The user types an address: that load replaces the move that was heading back.
    let typed = nav.enter_next(&url("nav_a.html"));
    drop(typed); // abandoned by the Back below
    let back = nav.back_next().expect("an earlier entry");
    let page = land(&mut nav, back);
    assert!(page.html.contains("page b"), "{}", page.html);
    assert_eq!(nav.current().unwrap().as_str(), url("nav_b.html"));
}

#[test]
fn a_back_after_scrolling_reports_the_offset_of_the_entry_left() {
    let mut nav = nav(); // on nav_a.html
    nav.enter(&url("nav_b.html"));
    // The window records where the page being left is scrolled, as it does before a navigation.
    nav.set_scroll(400.0);
    assert!(nav.back().unwrap().html.contains("page a"));
    assert_eq!(nav.scroll(), 0.0, "a was never scrolled");
    assert_eq!(
        nav.peek_scroll(1),
        400.0,
        "the entry we left (b) keeps the offset"
    );
}

#[test]
fn a_push_after_back_drops_forward_entries_and_their_offsets() {
    let mut nav = nav();
    nav.enter(&url("nav_b.html"));
    nav.enter(&url("nav_c.html"));
    nav.set_scroll(400.0);
    nav.back();
    assert_eq!(nav.peek_scroll(1), 400.0);
    nav.enter(&url("nav_a.html")); // a push truncates what was ahead
    assert!(nav.forward().is_none());
    assert_eq!(
        nav.peek_scroll(1),
        0.0,
        "the dropped entry's offset went too"
    );
}

/// A restored offset larger than the page is clamped to the document, as keyboard scrolling is:
/// the offset comes from a history entry but the page may have shrunk since it was left.
#[test]
fn a_restore_larger_than_the_page_clamps() {
    let html = "<html><body><div style=\"height: 2000px\">tall</div></body></html>";
    let mut doc = build_document(html, "file:///tall.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    scroll_to(&mut doc, 1_000_000.0);
    let y = doc.viewport_scroll().y;
    assert!(
        y > 0.0 && y < 1_000_000.0,
        "the restore must clamp to the page, got {y}"
    );
    // A still larger offset cannot move past the same end.
    scroll_to(&mut doc, 2_000_000.0);
    assert_eq!(doc.viewport_scroll().y, y);
}

/// A one-page server: `/` answers `header` (and a marker body), `/next` answers the next page, and
/// every other path is an ordinary page with no header. One request per connection.
fn serve_refresh(header: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => raw.extend_from_slice(&buf[..read]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let (body, extra) = match path.as_str() {
                "/next" => ("next page", ""),
                "/" => ("refresh page", header),
                _ => ("other page", ""),
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{extra}Content-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

/// A `Refresh` response header is the same instruction as the meta form: the page's own 0 s refresh
/// is followed through the meta route (`follow_refresh_next`), never as the user's navigation.
#[test]
fn a_refresh_header_navigates_through_the_meta_route() {
    let base = serve_refresh("Refresh: 0;url=/next\r\n");
    let mut nav = nav();
    let page = nav.enter(&base);
    let refresh = page.refresh.expect("the response header is a refresh");
    assert_eq!(refresh.delay, std::time::Duration::ZERO);
    assert_eq!(refresh.url.as_str(), format!("{base}/next"));
    let next = nav.follow_refresh(refresh.url);
    assert_eq!(next.target, format!("{base}/next"));
    assert!(next.html.contains("next page"), "{}", next.html);
}

/// A 5 s header refresh is held for its delay; the next load replaces the queue, so it is cancelled
/// (the window sets its one `refresh` from the page it shows).
#[test]
fn a_refresh_header_delay_is_held_and_a_second_load_cancels_it() {
    let base = serve_refresh("Refresh: 5;url=/next\r\n");
    let mut nav = nav();
    let page = nav.enter(&base);
    let refresh = page.refresh.expect("5 seconds is a refresh");
    assert_eq!(refresh.delay, std::time::Duration::from_secs(5));
    let second = nav.enter(&format!("{base}/other"));
    assert!(
        second.refresh.is_none(),
        "a new page cancels the queued refresh"
    );
    assert_eq!(nav.current().unwrap().as_str(), format!("{base}/other"));
}

/// A header the crate cannot parse changes nothing: the page stays where it is.
#[test]
fn an_unparseable_refresh_header_changes_nothing() {
    let base = serve_refresh("Refresh: nonsense\r\n");
    let mut nav = nav();
    let page = nav.enter(&base);
    assert!(
        page.refresh.is_none(),
        "unparseable Refresh: {:?}",
        page.refresh
    );
    assert_eq!(nav.current().unwrap().as_str(), format!("{base}/"));
}

/// `/start` answers `start_html`, `/next` says "next page"; every other path is an ordinary page.
fn serve_load_time(start_html: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => raw.extend_from_slice(&buf[..read]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/");
            let body = if path == "/next" {
                "next page"
            } else {
                start_html
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

/// The window's start in miniature: build the page, install the queue the window would install, and
/// deliver the navigation its load-time script asked for. Returns the requests the page queued.
fn load_time_navigation(html: &str, target: &str) -> Vec<NavRequest> {
    let mut doc = build_page(html, target, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    links.take()
}

/// KNOWN_ISSUES (M6): `location.href = x` in a load-time script used to go nowhere, because the
/// scripts ran before the window installed its `LinkNav`. The request now waits with the page and is
/// played once that queue is in place, so the tab lands `/next` as any script navigation would.
#[test]
fn a_load_time_location_href_lands_the_next_page_as_the_tabs_page() {
    let base = serve_load_time("<script>location.href = '/next';</script>");
    let start = Url::parse(&format!("{base}/start")).unwrap();
    let mut nav = Navigator::new(".".into());
    let landing = nav.go(start, Download::Allow);
    assert!(landing.html.contains("location.href"), "{}", landing.html);

    let queued = load_time_navigation(&landing.html, &landing.target);
    assert_eq!(queued.len(), 1, "a load-time location.href went nowhere");
    assert_eq!(
        queued[0].download,
        Download::Refuse,
        "S11's script mark was lost"
    );

    let next = nav.go(queued[0].url.clone(), queued[0].download);
    assert!(next.html.contains("next page"), "{}", next.html);
    assert_eq!(nav.current().unwrap().path(), "/next");
}

/// `location.replace` navigates in the current entry's place: after the load-time script's replace,
/// Back must not return to the page the script replaced, because that entry is gone.
#[test]
fn a_load_time_location_replace_does_not_add_a_history_entry() {
    let base = serve_load_time("<script>location.replace('/next');</script>");
    let start = Url::parse(&format!("{base}/start")).unwrap();
    let mut nav = Navigator::new(".".into());
    let landing = nav.go(start, Download::Allow);

    let queued = load_time_navigation(&landing.html, &landing.target);
    assert_eq!(queued.len(), 1, "a load-time location.replace went nowhere");
    assert!(
        queued[0].replace,
        "location.replace was queued as a plain push"
    );

    let next = nav.replace(queued[0].url.clone(), queued[0].download);
    assert!(next.html.contains("next page"), "{}", next.html);
    assert_eq!(nav.current().unwrap().path(), "/next");
    assert!(
        nav.back().is_none(),
        "location.replace left the page it replaced in history"
    );
}

/// A load-time `javascript:` assignment is refused where every script navigation is: the navigator
/// answers with its refusal page and no history entry, so the tab's page does not change.
#[test]
fn a_load_time_javascript_location_navigates_nowhere() {
    let base = serve_load_time("<script>location.href = 'javascript:alert(1)';</script>");
    let start = Url::parse(&format!("{base}/start")).unwrap();
    let mut nav = Navigator::new(".".into());
    let landing = nav.go(start, Download::Allow);
    assert!(landing.html.contains("javascript:"), "{}", landing.html);

    let queued = load_time_navigation(&landing.html, &landing.target);
    assert_eq!(queued.len(), 1, "the javascript: request was not delivered");

    let refused = nav.go(queued[0].url.clone(), queued[0].download);
    assert!(
        refused.html.contains("unsupported link scheme javascript"),
        "{}",
        refused.html
    );
    assert_eq!(
        nav.current().unwrap().path(),
        "/start",
        "a javascript: assignment entered history"
    );
}

/// Serves the response `answer(path)` names on `ip`, recording every request head it saw, oldest
/// first.
fn serve_recorded(
    ip: &str,
    answer: impl Fn(&str) -> String + Send + 'static,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind((ip, 0)).expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 2048];
            while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => raw.extend_from_slice(&buf[..read]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            log.lock().unwrap().push(head);
            stream.write_all(answer(&path).as_bytes()).ok();
        }
    });
    (base, seen)
}

/// Every request head a recording server saw, oldest first.
fn requests(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    seen.lock().unwrap().clone()
}

/// The cookie pairs a request head carried, split on `;` as the header carries them.
fn cookies_of(head: &str) -> Vec<String> {
    head.lines()
        .find(|line| line.to_ascii_lowercase().starts_with("cookie:"))
        .map(|line| {
            line[7..]
                .split(';')
                .map(|cookie| cookie.trim().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// A reload is same-site only if the reloaded page was itself reached by a same-site request
/// (RFC 6265bis 5.2). A history move does not change how its entry was reached, so a reload after
/// Back and Forward withhold the `SameSite=Strict` cookie a page first reached cross-site set —
/// while a reload of a page the user typed still sends it, because nothing started that navigation.
/// The move names no initiator of its own, so its `document.referrer` is empty and the
/// private-network rule does not judge it; the `SameSite=Strict` rule still judges it by how the
/// entry was first reached, as the reload is judged.
#[test]
fn a_reload_after_a_move_judges_the_strict_cookie_by_how_its_entry_was_reached() {
    let (b, seen_b) = serve_recorded("127.0.0.6", |_| {
        let body = "<title>page b</title>";
        format!(
            "HTTP/1.1 200 OK\r\nSet-Cookie: rs=1; SameSite=Strict; Path=/\r\n\
             Content-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    });
    let link = format!("{b}/page");
    let linked = link.clone();
    let (a, _seen_a) = serve_recorded("127.0.0.5", move |_| {
        let body = format!("<title>page a</title><a id=\"link\" href=\"{linked}\">b</a>");
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
    });

    let mut nav = Navigator::new(".".into());
    assert!(!nav.enter(&format!("{a}/start")).failed);
    // The link is cross-site, so the page it lands on was reached cross-site: that is the value its
    // entry keeps, whatever the user does to it afterwards.
    assert!(!nav.go(Url::parse(&link).unwrap(), Download::Allow).failed);
    nav.back();
    nav.forward();
    let reloaded = nav.reload().expect("a reload");
    let heads = requests(&seen_b);
    assert_eq!(
        heads.len(),
        3,
        "the link, the move and the reload: {heads:?}"
    );
    let moved = &heads[1];
    assert!(
        !cookies_of(moved).iter().any(|cookie| cookie == "rs=1"),
        "a move to an entry first reached cross-site sent the Strict cookie: {moved}"
    );
    let reload = &heads[2];
    assert!(
        !cookies_of(reload).iter().any(|cookie| cookie == "rs=1"),
        "a reload after a move sent the Strict cookie: {reload}"
    );
    assert!(
        reloaded.referrer.is_none(),
        "a move-reload's document.referrer is empty: {:?}",
        reloaded.referrer
    );

    // The same reload of a page the user typed sends it: nothing started that navigation.
    let mut typed = Navigator::new(".".into());
    assert!(!typed.enter(&link).failed);
    typed.reload().expect("a reload");
    let heads = requests(&seen_b);
    let reload = heads.last().expect("the reload asked for the page");
    assert!(
        cookies_of(reload).iter().any(|cookie| cookie == "rs=1"),
        "a reload of a typed page withheld its Strict cookie: {reload}"
    );
}
