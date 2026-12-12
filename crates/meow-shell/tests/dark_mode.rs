//! D67: the desktop colour scheme reaches a page. With the document's viewport `color_scheme` set to
//! dark, a `@media (prefers-color-scheme: dark)` rule resolves against the dark device — no window,
//! no compositor. The scheme itself comes from [`meow_shell::scheme`] (portal / `GTK_THEME`), and
//! Ctrl+Shift+D flips it; this file proves the wiring between the setting and the resolved style.

use blitz_traits::shell::ColorScheme;
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::nav::{Action, key_action};
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

/// `PATH` and `GTK_THEME` are process-wide. Every test here that stubs `gdbus` holds this lock for
/// the whole time its stub is installed, so no other test in this binary reads either variable.
static PORTAL_ENV: Mutex<()> = Mutex::new(());

struct EnvGuard {
    path: Option<OsString>,
    theme: Option<OsString>,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: PORTAL_ENV serialises every env reader/writer in this binary (see the static), and
        // these are the exact values captured before the stub was installed.
        unsafe {
            match &self.path {
                Some(value) => std::env::set_var("PATH", value),
                None => std::env::remove_var("PATH"),
            }
            match &self.theme {
                Some(value) => std::env::set_var("GTK_THEME", value),
                None => std::env::remove_var("GTK_THEME"),
            }
        }
    }
}

fn with_gdbus_stub(script: &str, theme: Option<&str>, body: impl FnOnce()) {
    let _lock = PORTAL_ENV.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("meow-portal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let gdbus = dir.join("gdbus");
    std::fs::write(&gdbus, format!("#!/bin/sh\nexec {script}\n")).unwrap();
    std::fs::set_permissions(&gdbus, std::fs::Permissions::from_mode(0o755)).unwrap();

    let guard = EnvGuard {
        path: std::env::var_os("PATH"),
        theme: std::env::var_os("GTK_THEME"),
    };
    let mut stub_path = dir.clone().into_os_string();
    stub_path.push(":");
    stub_path.push(std::env::var_os("PATH").unwrap_or_default());
    // SAFETY: the guard above restores both values, and PORTAL_ENV is held for the whole stub lifetime.
    unsafe {
        std::env::set_var("PATH", stub_path);
        match theme {
            Some(value) => std::env::set_var("GTK_THEME", value),
            None => std::env::remove_var("GTK_THEME"),
        }
    }
    body();
    drop(guard);
    let _ = std::fs::remove_dir_all(&dir);
}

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

#[test]
fn a_portal_that_never_answers_falls_back_to_light_within_the_deadline() {
    with_gdbus_stub("sleep 5", None, || {
        let started = Instant::now();
        let scheme = meow_shell::scheme::detect();
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(1500),
            "the portal read waited {elapsed:?} for a stub that sleeps 5 s"
        );
        assert_eq!(scheme, ColorScheme::Light);
        let html = "<style>body{color:rgb(10,20,30)}\
            @media (prefers-color-scheme: dark){body{color:rgb(200,210,220)}}</style>\
            <body id=probe>text</body>";
        assert_eq!(probe(html, scheme), "rgb(10, 20, 30)");
    });
}

#[test]
fn a_portal_that_never_answers_still_uses_the_gtk_theme_fallback() {
    with_gdbus_stub("sleep 5", Some("Adwaita:dark"), || {
        let started = Instant::now();
        let scheme = meow_shell::scheme::detect();
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "the GTK_THEME fallback waited {:?}",
            started.elapsed()
        );
        assert_eq!(scheme, ColorScheme::Dark);
    });
}

#[test]
fn a_portal_that_answers_in_time_is_still_read() {
    with_gdbus_stub(r#"echo '(<<uint32 1>>,)'"#, None, || {
        assert_eq!(meow_shell::scheme::detect(), ColorScheme::Dark);
    });
}
