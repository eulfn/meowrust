//! P2-3: two tabs of one origin must not erase each other's `localStorage` keys.

use std::time::{Duration, Instant};

#[test]
fn two_tabs_of_one_origin_do_not_erase_each_others_keys() {
    let dir = std::env::temp_dir().join(format!("meow-shell-storage-tabs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    meow_js::set_storage_dir(Some(dir.clone()));
    let base = "https://a.test/";
    let mut a = meow_shell::build_page(
        "<script>localStorage.setItem('a','1'); setTimeout(() => localStorage.setItem('c','3'), 0);</script>",
        base,
        None,
    );
    let _b = meow_shell::build_page("<script>localStorage.setItem('b','2')</script>", base, None);
    a.tick(Instant::now() + Duration::from_secs(1));
    let c = meow_shell::build_document(
        "<title>x</title><script>document.title = localStorage.getItem('b') + localStorage.getItem('c')</script>",
        base,
        None,
    );
    let title = c
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(title, "23", "tab A's later write erased tab B's key");
}
