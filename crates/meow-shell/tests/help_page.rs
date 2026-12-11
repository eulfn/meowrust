//! The help page lists only keys the shell handles (D108): every row of the key table the page is
//! generated from goes back through the real `key_action`.

use meow_shell::help::{FEATURES, help_page};
use meow_shell::nav::{Action, bindings, key_action};
use winit::keyboard::KeyCode;

#[test]
fn every_listed_key_is_handled_as_listed() {
    let rows = bindings();
    assert!(rows.len() > 20, "the table is not empty");
    for row in &rows {
        assert_eq!(
            row.handled(),
            row.action,
            "{} ({}) is listed but handled differently",
            row.keys,
            row.what
        );
        assert_ne!(
            row.handled(),
            Action::Pass,
            "{} falls through to the page",
            row.keys
        );
    }
}

#[test]
fn f1_shows_help_and_the_page_lists_every_key_and_feature() {
    assert_eq!(
        key_action(false, false, false, false, KeyCode::F1, None),
        Action::ShowHelp
    );
    let html = help_page();
    for row in bindings() {
        assert!(
            html.contains(&row.keys.replace('&', "&amp;")),
            "{} missing",
            row.keys
        );
        assert!(html.contains(row.what), "{} missing", row.what);
    }
    for (name, _) in FEATURES {
        assert!(html.contains(name), "{name} missing");
    }
    assert!(html.contains("<title>Help</title>"));
}
