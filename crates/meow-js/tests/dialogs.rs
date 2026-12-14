//! Alpha item 8: `alert`, `confirm` and `prompt` are the legacy calls a page still makes in a submit
//! handler or before a destructive action. This shell draws no dialogs — there is no user to ask — so
//! each answers with the safe value and the script after it runs.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn config() -> DocumentConfig {
    DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    }
}

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = HtmlDocument::from_html(html, config()).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

#[test]
fn alert_confirm_and_prompt_answer_without_a_dialog() {
    let (doc, errs) = run(r#"<title>t</title><script>
        document.title = typeof alert + '|' + confirm('x') + '|' + prompt('x', 'y');
        try { alert({}); confirm([1]); prompt(null, {}); } catch (e) { document.title = 'threw'; }
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().expect("a title").text_content(),
        "function|false|null"
    );
}
