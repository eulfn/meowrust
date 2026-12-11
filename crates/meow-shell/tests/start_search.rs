//! Full review, meow-shell low 7: the start page's search box goes to the engine the settings file chose
//! (D99), not the built-in DuckDuckGo one. Its own test binary, because the engine is set once per process.

use meow_nav::Url;
use meow_shell::store::Store;

#[test]
fn the_start_page_searches_the_configured_engine() {
    // A GET form drops its action's query, so the engine's own pairs must come back as hidden inputs.
    let engine = Url::parse("https://s.test/find?client=meow&x=%22%3E").unwrap();
    assert!(meow_nav::set_search_url(engine));
    let home = std::env::temp_dir().join(format!("meow-start-search-{}", std::process::id()));
    let html = Store::for_data_home(&home).start_page();

    assert!(
        html.contains("<form method=\"get\" action=\"https://s.test/find\">"),
        "{html}"
    );
    assert!(
        html.contains("<input type=\"hidden\" name=\"client\" value=\"meow\">"),
        "{html}"
    );
    assert!(
        html.contains("<input type=\"hidden\" name=\"x\" value=\"&quot;&gt;\">"),
        "the engine's values are escaped: {html}"
    );
    assert!(!html.contains("duckduckgo"), "{html}");
}
