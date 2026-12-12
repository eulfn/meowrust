//! The desktop's colour-scheme preference (D67): the freedesktop portal setting
//! `org.freedesktop.appearance color-scheme`, with `GTK_THEME` as the fallback, and the Ctrl+Shift+D
//! toggle the shell keeps at run time. Window-free so the parsing and the toggle are testable.

use blitz_traits::shell::ColorScheme;
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `scheme` flipped: what Ctrl+Shift+D does.
pub fn toggle(scheme: ColorScheme) -> ColorScheme {
    match scheme {
        ColorScheme::Light => ColorScheme::Dark,
        ColorScheme::Dark => ColorScheme::Light,
    }
}

/// The desktop's preference at startup: the portal setting, else `GTK_THEME`, else light.
///
/// `winit`'s own `theme()` is the first source blitz-shell seeds the viewport from, but on a backend
/// that reports no theme it falls back to light. This is the answer the desktop actually gave.
pub fn detect() -> ColorScheme {
    if let Some(scheme) = portal_setting().as_deref().and_then(parse_portal) {
        return scheme;
    }
    if let Ok(theme) = std::env::var("GTK_THEME")
        && let Some(scheme) = parse_gtk_theme(&theme)
    {
        return scheme;
    }
    ColorScheme::Light
}

/// The wall-clock bound on the portal read (D152). `--timeout=1` only bounds `gdbus`'s D-Bus call:
/// a stub that accepts the connection and never answers, or a portal whose backend hangs without
/// answering the method, is not bounded by it. This probe runs before the window opens, so kill the
/// child at a few hundred milliseconds and let the caller fall back.
const PORTAL_DEADLINE: Duration = Duration::from_millis(300);

/// `org.freedesktop.appearance`'s `color-scheme` value, read over the session bus with `gdbus` (a
/// portal read is D-Bus only; this keeps the crate dependency-free). `None` when there is no session
/// bus, no portal, or no `gdbus`. Best effort: a failure is a light default, never a startup error.
fn portal_setting() -> Option<String> {
    let mut child = Command::new("gdbus")
        .args(PORTAL_ARGS)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + PORTAL_DEADLINE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                break;
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut stdout = child.stdout.take()?;
    let mut output = Vec::new();
    stdout.read_to_end(&mut output).ok()?;
    Some(String::from_utf8_lossy(&output).into_owned())
}

/// The portal read's argv (R6). `--timeout=1` bounds the call: `gdbus` waits its default 25 s when
/// the portal service exists but its backend hangs, which is the normal state on a wlroots compositor
/// with no portal backend, and this probe runs before the window opens. A second is plenty for a local
/// bus; a slower answer leaves the light default rather than stalling startup.
const PORTAL_ARGS: [&str; 11] = [
    "call",
    "--session",
    "--timeout=1",
    "--dest",
    "org.freedesktop.portal.Desktop",
    "--object-path",
    "/org/freedesktop/portal/desktop",
    "--method",
    "org.freedesktop.portal.Settings.Read",
    "org.freedesktop.appearance",
    "color-scheme",
];

/// The portal value in `gdbus`'s output, `(<<uint32 1>>,)`: 1 prefers dark, 2 prefers light, 0 is "no
/// preference" (light unless the page asks otherwise). Anything unparseable is also no preference.
pub fn parse_portal(output: &str) -> Option<ColorScheme> {
    let rest = output.split("uint32").nth(1)?;
    let digits = rest
        .trim_start()
        .split(|c: char| !c.is_ascii_digit())
        .next()?;
    match digits.parse::<u32>().ok()? {
        1 => Some(ColorScheme::Dark),
        2 => Some(ColorScheme::Light),
        _ => None,
    }
}

/// A `GTK_THEME` value like `Adwaita:dark` or `Breeze-Dark`; the `:dark`/`:light` variant names the
/// scheme, and a value with neither says nothing. `GTK_THEME=Breeze-Dark` has no `:dark`, matching how
/// GTK itself reads the variable (the variant suffix is what counts).
pub fn parse_gtk_theme(name: &str) -> Option<ColorScheme> {
    let lower = name.to_ascii_lowercase();
    if lower.contains(":dark") {
        Some(ColorScheme::Dark)
    } else if lower.contains(":light") {
        Some(ColorScheme::Light)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portal_value_names_the_scheme() {
        // `gdbus` wraps the variant in a struct: `(<<uint32 1>>,)`.
        assert_eq!(parse_portal("(<<uint32 1>>,)"), Some(ColorScheme::Dark));
        assert_eq!(parse_portal("(<<uint32 2>>,)"), Some(ColorScheme::Light));
        // 0 is "no preference", and anything not a scheme is treated the same.
        assert_eq!(parse_portal("(<<uint32 0>>,)"), None);
        assert_eq!(parse_portal("(<<uint32 3>>,)"), None);
        assert_eq!(parse_portal("garbage"), None);
        assert_eq!(parse_portal(""), None);
    }

    #[test]
    fn gtk_theme_reads_the_variant_suffix() {
        assert_eq!(parse_gtk_theme("Adwaita:dark"), Some(ColorScheme::Dark));
        assert_eq!(parse_gtk_theme("Adwaita:Dark"), Some(ColorScheme::Dark));
        assert_eq!(parse_gtk_theme("Adwaita:light"), Some(ColorScheme::Light));
        // A name with no variant says nothing about the scheme.
        assert_eq!(parse_gtk_theme("Adwaita"), None);
        assert_eq!(parse_gtk_theme("Breeze-Dark"), None);
    }

    #[test]
    fn ctrl_shift_d_flips_the_scheme() {
        assert_eq!(toggle(ColorScheme::Light), ColorScheme::Dark);
        assert_eq!(toggle(ColorScheme::Dark), ColorScheme::Light);
    }

    #[test]
    fn the_portal_read_is_bounded_by_a_timeout() {
        // R6: the probe runs before the window opens, and `gdbus`'s default D-Bus timeout is 25 s
        // when the portal service exists but its backend hangs. One argument, one second.
        assert!(
            PORTAL_ARGS.contains(&"--timeout=1"),
            "the portal read has no bound: {PORTAL_ARGS:?}"
        );
    }
}
