use std::net::TcpListener;
use std::time::{Duration, Instant};

use meow_shell::chrome::{
    AddressDropdown, AddressSelection, TabStrip, address_caret_at, address_caret_x, address_row,
};
use meow_shell::nav::UrlEntry;
use meow_shell::store::Store;
use winit::keyboard::KeyCode;

mod common;

#[test]
fn arrows_hit_testing_and_dismissal_use_the_visible_rows_without_connecting() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let home = common::TmpDir::new("dropdown");
    let store = Store::for_data_home(home.path());
    let typed = format!("http://{}/", listener.local_addr().unwrap());
    let first = format!("{typed}first");
    let second = format!("{typed}second");
    store.record_visit(&second, "Second");
    store.bookmark(&first, "First");
    let mut dropdown = AddressDropdown::default();
    dropdown.update(Some(&typed), &store);
    assert_eq!(dropdown.input(&typed), typed);
    assert!(dropdown.key(KeyCode::ArrowDown, true));
    assert_eq!(dropdown.input(&typed), first);
    assert!(dropdown.key(KeyCode::ArrowDown, true));
    assert!(dropdown.key(KeyCode::ArrowDown, true));
    assert_eq!(dropdown.input(&typed), second);
    assert!(dropdown.key(KeyCode::ArrowUp, true));
    assert!(dropdown.key(KeyCode::ArrowUp, true));
    assert!(dropdown.key(KeyCode::ArrowUp, true));
    assert_eq!(dropdown.input(&typed), typed);

    let tabs = TabStrip::default();
    let row = address_row(&tabs, 1.5, 800);
    assert_eq!(
        dropdown.hit(&tabs, 1.5, 800, 20.0, row.y1),
        Some(first.as_str())
    );
    assert_eq!(
        dropdown.hit(&tabs, 1.5, 800, 20.0, row.y1 + row.height()),
        Some(second.as_str())
    );
    assert_eq!(dropdown.hit(&tabs, 1.5, 800, 20.0, row.y1 - 1.0), None);

    // Navigation and the first Escape dismiss until the text changes.
    assert!(dropdown.key(KeyCode::Escape, true));
    assert!(!dropdown.key(KeyCode::Escape, true));
    dropdown.update(Some(&typed), &store);
    assert!(!dropdown.dismiss());
    assert_eq!(dropdown.input(&typed), typed);
    dropdown.update(Some(&format!("{typed}s")), &store);
    assert_eq!(
        dropdown.hit(&tabs, 1.5, 800, 20.0, row.y1),
        Some(second.as_str())
    );
    assert!(dropdown.dismiss()); // Navigation.
    dropdown.update(Some(&typed), &store);
    // Losing focus clears the rows.
    dropdown.update(None, &store);
    assert!(!dropdown.dismiss());
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn drag_and_double_click_share_the_editable_selection() {
    let mut entry = UrlEntry::typed("héllo.world".into());
    let mut mouse = AddressSelection::default();
    let now = Instant::now();
    let tabs = TabStrip::default();
    let at = |index| {
        let x = address_caret_x(&tabs, 1.0, 800, "héllo.world", index);
        address_caret_at(&tabs, 1.0, 800, "héllo.world", x + 0.5)
    };
    mouse.press(&mut entry, at(6), now);
    mouse.drag(&mut entry, at(1));
    assert_eq!(entry.selection(), "éllo");
    mouse.release();
    assert_eq!(entry.cut(), "éllo");
    assert_eq!(entry.text, "h.world");

    mouse.press(&mut entry, 4, now + Duration::from_secs(1));
    mouse.release();
    mouse.press(&mut entry, 4, now + Duration::from_millis(1100));
    assert_eq!(entry.selection(), "world");
    entry.type_str("test");
    assert_eq!(entry.text, "h.test");
}
