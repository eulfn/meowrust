//! F016: `DocumentConfig::font_ctx` is how a document skips the font collection `BaseDocument::new`
//! otherwise builds, and building one is a fontconfig scan of every installed font (~18.6 ms on a laptop
//! with 732 fonts). The shell hands every page the collection its window thread made on the first one, so
//! a navigation, a restored tab and an `<iframe>` reuse that scan: a second page must not build another.

use meow_shell::{build_page, font_context_builds};

const PAGE: &str = "<p>x</p>";
const AT: &str = "http://example.test/";

#[test]
fn two_pages_built_on_one_thread_share_one_font_collection() {
    let before = font_context_builds();
    let first = build_page(PAGE, AT, None);
    let after_first = font_context_builds();
    drop(first);
    let second = build_page(PAGE, AT, None);
    let after_second = font_context_builds();
    drop(second);
    assert_eq!(
        after_first - before,
        1,
        "the first page did not build its font collection"
    );
    assert_eq!(
        after_second - before,
        1,
        "the second page built another collection: {} built for two pages",
        after_second - before
    );
}
