/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::path::Path;

use crate::parser::{start_url, typed_url};

/// A folder with files in it: this package's own.
const HERE: &str = env!("CARGO_MANIFEST_DIR");

/// The rules themselves are tested in `meow-nav`; this is what the browser adds to them.
#[test]
fn the_address_row_searches_for_words_and_opens_addresses() {
    for (typed, expected) in [
        (" servo:config ", "servo:config"),
        ("example.com", "https://example.com/"),
        ("localhost:8000", "http://localhost:8000/"),
        ("VENDORED.md", "https://vendored.md/"),
        // Every sign of a search arrives, and a script typed or pasted here does not run in the open page.
        (
            "c# & c++",
            "https://html.duckduckgo.com/html/?q=c%23+%26+c%2B%2B",
        ),
        (
            "javascript:alert(1)",
            "https://html.duckduckgo.com/html/?q=javascript%3Aalert%281%29",
        ),
    ] {
        assert_eq!(
            typed_url(typed, Path::new(HERE)).unwrap().as_str(),
            expected
        );
    }
    assert!(typed_url("  ", Path::new(HERE)).is_err());
}

#[test]
fn a_file_named_on_the_command_line_is_opened() {
    let start = |input| start_url(input, Path::new(HERE)).unwrap().to_string();
    assert_eq!(start("VENDORED.md"), format!("file://{HERE}/VENDORED.md"));
    assert_eq!(start("missing.md"), "https://missing.md/");
    assert_eq!(start("https://example.com/a"), "https://example.com/a");
    assert_eq!(start("meow://start"), "meow://start");
    assert!(start_url("", Path::new(HERE)).is_err());
}
