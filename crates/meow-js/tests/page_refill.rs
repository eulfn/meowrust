//! FR4: the page's JS budget is a burst that comes back while the page idles, so a long-lived page keeps
//! answering instead of going deaf for good once it has used 5 s.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::start;

#[test]
fn a_page_that_used_its_budget_answers_again_after_idling() {
    let mut doc: BaseDocument = HtmlDocument::from_html(
        "<p>x</p><script>1</script>",
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, None);
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("engine");
    // Two seconds, two seconds, and the last one: 5 s of the page's budget, back to back.
    for _ in 0..3 {
        assert!(js.eval("spin", "while(true){}").is_err());
    }
    // Four idle seconds earn a quarter of that back: a full second of JS.
    std::thread::sleep(Duration::from_secs(4));
    let started = Instant::now();
    let answer = js.eval("spin", "while(true){}");
    assert!(answer.is_err(), "the spin was not interrupted");
    assert!(
        started.elapsed() > Duration::from_millis(500),
        "the page got no budget back: {:?}",
        started.elapsed()
    );
}
