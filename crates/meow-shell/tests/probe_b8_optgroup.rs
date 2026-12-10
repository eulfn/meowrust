//! V1: the sibling pops in the depth scan must not fire where the parser nests: `<optgroup>` outside a
//! `<select>`, and `<option>`/`<optgroup>` in foreign content.

use meow_shell::depth::{MAX_DEPTH, scan};

#[test]
fn siblings_the_parser_nests_still_count_as_depth() {
    for (label, html) in [
        ("optgroup outside select", "<optgroup>".repeat(9_000)),
        (
            "option in svg",
            format!("<svg>{}", "<option>".repeat(9_000)),
        ),
        (
            "optgroup in math",
            format!("<math>{}", "<optgroup>".repeat(9_000)),
        ),
    ] {
        let depth = scan(&html).depth;
        assert!(depth > MAX_DEPTH, "{label}: scanned as depth {depth}");
    }
    // Inside a select the parser does close them, and the scan may too.
    let flat = format!("<select>{}", "<optgroup><option>x".repeat(9_000));
    let depth = scan(&flat).depth;
    assert!(depth <= 4, "{depth}");
}
