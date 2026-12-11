//! The help page, `meow://help` (D108): the key table is [`nav::bindings`], the same rows the test feeds
//! back through `key_action`, so the page cannot list a key the shell ignores. Generated in process,
//! never fetched, like the start page.

use std::fmt::Write as _;

use meow_nav::view::BUILT_IN_STYLE;

use crate::nav::bindings;

/// Features that are not a single key. Hand-written; keep in step with the docs.
pub const FEATURES: &[(&str, &str)] = &[
    (
        "Address bar",
        "Type a URL, a file path or search words; the best match from history and bookmarks is shown, and Down accepts it. `about:help` opens this page.",
    ),
    (
        "Stop a load",
        "Esc on a slow load abandons it and keeps the page on screen.",
    ),
    (
        "Mouse",
        "The back and forward side buttons move through history.",
    ),
    (
        "Session",
        "The open tabs are saved and reopened on the next launch; a launch with a URL reopens them behind it.",
    ),
    (
        "Downloads",
        "A link to a file is saved to ~/Downloads instead of opened.",
    ),
    (
        "Bookmarks and history",
        "Plain TSV files under $XDG_DATA_HOME/meowrust, listed by Ctrl+B and Ctrl+H.",
    ),
];

fn text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The page's HTML.
pub fn help_page() -> String {
    let mut html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Help</title>{BUILT_IN_STYLE}</head>\
         <body><h1>Help</h1><h2>Keys</h2><table>"
    );
    let all = bindings();
    for editing in [false, true] {
        let heading = if editing {
            "While the address bar or find is open"
        } else {
            "On a page"
        };
        let _ = write!(html, "<tr><th colspan=\"2\">{heading}</th></tr>");
        for b in all.iter().filter(|b| b.editing == editing) {
            let _ = write!(
                html,
                "<tr><td><b>{}</b></td><td>{}</td></tr>",
                text(b.keys),
                text(b.what)
            );
        }
    }
    html.push_str("</table><h2>Features</h2><ul>");
    for (name, what) in FEATURES {
        let _ = write!(html, "<li><b>{}</b>: {}</li>", text(name), text(what));
    }
    html.push_str("</ul></body></html>");
    html
}
