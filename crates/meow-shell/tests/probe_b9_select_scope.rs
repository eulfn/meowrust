//! Batch 9 probe P16 (V1b): html5ever closes an open optgroup only while a `select` is in default scope.
//! A scope boundary between the select and the optgroups makes them nest, so the scan must count them.

use meow_shell::depth::{MAX_DEPTH, scan};

#[test]
fn optgroups_behind_a_scope_boundary_in_a_select_still_count_as_depth() {
    for boundary in ["marquee", "object", "applet"] {
        let html = format!("<select><{boundary}>{}", "<optgroup>".repeat(9_000));
        let depth = scan(&html).depth;
        assert!(depth > MAX_DEPTH, "{boundary}: scanned as depth {depth}");
    }
    // Control: with the select in scope the parser does close them.
    let flat = format!("<select>{}", "<optgroup>".repeat(9_000));
    assert!(scan(&flat).depth <= 4, "{}", scan(&flat).depth);
}

#[test]
fn a_boundary_that_has_been_closed_no_longer_hides_the_select() {
    // Once the marquee is closed the select is in scope again, so the optgroups after it are siblings.
    let html = format!(
        "<select><marquee></marquee>{}",
        "<optgroup>".repeat(9_000)
    );
    let depth = scan(&html).depth;
    assert!(depth <= 5, "{depth}");
}
