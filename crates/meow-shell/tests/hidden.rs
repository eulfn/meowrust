//! `Element.hidden` (alpha item 7): the property was missing, so `el.hidden = true` wrote a plain
//! JavaScript own property and the element stayed visible. The test also proves the `hidden`
//! attribute reaches layout, so the UA sheet only needs a rule if this fails without one.

use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::page::PageDoc;

/// `build_page` lays the page out once, after its scripts have run: the state a first paint sees.
fn laid_out(html: &str) -> PageDoc {
    let mut doc = build_page(html, "http://example.com/hidden.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

fn title(doc: &PageDoc) -> String {
    doc.find_title_node().unwrap().text_content()
}

fn height(doc: &PageDoc, id: &str) -> f32 {
    let node = doc.get_element_by_id(id).expect("the element");
    doc.get_node(node)
        .expect("the node")
        .final_layout()
        .size
        .height
}

/// A `<p hidden>` reads `hidden === true`, carries the attribute, and has no box.
#[test]
fn a_hidden_paragraph_reads_true_and_has_no_box() {
    let doc = laid_out(
        r#"<!doctype html><title>t</title><body><p id=p hidden>x</p><script>
        var p = document.getElementById('p');
        document.title = [String(p.hidden), String(p.hasAttribute('hidden'))].join('|');
        </script></body>"#,
    );
    assert_eq!(title(&doc), "true|true");
    assert_eq!(height(&doc, "p"), 0.0, "the hidden paragraph was laid out");
}

/// The property writes the attribute both ways, and the box follows it: hiding a visible paragraph
/// removes its box, showing a hidden one gives it back.
#[test]
fn setting_hidden_writes_the_attribute_and_the_box() {
    let doc = laid_out(
        r#"<!doctype html><title>t</title><body><p id=p hidden>x</p><p id=v>visible</p><script>
        var p = document.getElementById('p'), v = document.getElementById('v');
        p.hidden = false;
        v.hidden = true;
        document.title = [String(p.hidden), String(p.hasAttribute('hidden')),
                          String(v.hidden), String(v.hasAttribute('hidden'))].join('|');
        </script></body>"#,
    );
    assert_eq!(title(&doc), "false|false|true|true");
    assert!(height(&doc, "p") > 0.0, "showing the paragraph left no box");
    assert_eq!(
        height(&doc, "v"),
        0.0,
        "the hidden paragraph still has a box"
    );
}
