//! `element.style` behaves as a CSSStyleDeclaration for code that inspects it rather than only
//! reading named properties: `in` answers for CSS properties, `for…in` lists property names (not the
//! engine's own bookkeeping), and the declarations are indexed with `length`, `[i]` and `item(i)`.
//! The web-animations polyfill (loaded by YouTube, among others) wraps an animated element's style
//! in an object it builds from that listing, so a page's later `el.style.display = "none"` only
//! reaches the element when the listing names `display`.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn title(html: &str) -> String {
    let (doc, errs) = run(html);
    assert!(errs.is_empty(), "{errs:?}");
    doc.find_title_node().unwrap().text_content()
}

#[test]
fn in_answers_for_css_properties_and_the_declaration_members() {
    let got = title(
        r#"<title>t</title><script>
        var s = document.body.style, out = [];
        ['opacity', 'transform', 'backgroundColor', 'display', 'cssText', 'length', 'setProperty',
         'getPropertyValue', 'item', 'webkitTransform', 'notAProperty'].forEach(function (p) {
          out.push(p + ':' + (p in s));
        });
        document.title = out.join(' ');
      </script>"#,
    );
    assert_eq!(
        got,
        "opacity:true transform:true backgroundColor:true display:true cssText:true length:true \
         setProperty:true getPropertyValue:true item:true webkitTransform:false notAProperty:false"
    );
}

#[test]
fn for_in_lists_css_property_names_only() {
    let got = title(
        r#"<title>t</title><script>
        var keys = [];
        for (var p in document.documentElement.style) keys.push(p);
        var want = ['display', 'opacity', 'backgroundColor', 'transform', 'color', 'width'];
        document.title = want.filter(function (k) { return keys.indexOf(k) < 0; }).join(',') + '|' +
          ['id', 'cur'].filter(function (k) { return keys.indexOf(k) >= 0; }).join(',') + '|' +
          (keys.length > 100);
      </script>"#,
    );
    assert_eq!(got, "||true", "missing | leaked | many");
}

#[test]
fn declarations_are_indexed_with_length_and_item() {
    let got = title(
        r#"<title>t</title><div id=d style="color: red; width: 5px"></div><script>
        var s = document.getElementById('d').style;
        var out = [s.length, s[0], s[1], String(s[2]), s.item(1), JSON.stringify(s.item(2))];
        s.setProperty('height', '3px');
        out.push(s.length, s[2]);
        s.removeProperty('color');
        out.push(s.length, s[0]);
        out.push(JSON.stringify(s.getPropertyPriority('width')), String(s.parentRule));
        document.title = out.join(' ');
      </script>"#,
    );
    assert_eq!(
        got,
        "2 color width undefined width \"\" 3 height 2 width \"\" null"
    );
}

#[test]
fn declaration_priority_survives_cssom_reads_and_css_text() {
    let got = title(
        r#"<title>t</title><div id=d style="color: red !important"></div><script>
        var s = document.getElementById('d').style;
        var out = [s.getPropertyValue('color'), s.getPropertyPriority('color')];
        s.setProperty('width', '1px', 'ImPoRtAnT');
        out.push(s.getPropertyValue('width'), s.getPropertyPriority('width'));
        s.setProperty('width', '2px', 'invalid');
        out.push(s.cssText, s.getPropertyPriority('width'), s.item(1));
        s.cssText = s.cssText;
        out.push(s.width, s.getPropertyPriority('width'));
        s.setProperty('width', '', 'important');
        out.push(s.width, s.getPropertyPriority('width'), s.length, s.item(0));
        document.title = out.join('|');
      </script>"#,
    );
    assert_eq!(
        got,
        "red !important||1px|important|color: red !important; width: 1px !important|important|width|1px|important|||1|color"
    );
}

/// A trailing `!important` in a value written through a property setter or `setProperty` is split off
/// before Blitz parses it: left in the text the parse fails and Blitz drops the declaration while the
/// mirror still reports it. The priority reads back as `important`, and the value is applied.
#[test]
fn a_trailing_important_in_a_value_is_split_before_blitz_parses_it() {
    let (mut doc, errs) = run(
        r#"<title>t</title><div id=d style="color: blue">x</div><script>
        var s = document.getElementById('d').style;
        s.color = 'red !important';
        s.setProperty('background-color', 'rgb(1, 2, 3) !important');
        document.title = [s.getPropertyValue('color'), s.getPropertyPriority('color'),
          s.getPropertyValue('background-color'), s.getPropertyPriority('background-color'),
          s.cssText].join('|');
      </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "red|important|rgb(1, 2, 3)|important|\
         color: red !important; background-color: rgb(1, 2, 3) !important"
    );
    doc.resolve_at_time_origin();
    let id = doc.get_element_by_id("d").expect("#d");
    assert_eq!(doc.resolved_style_value(id, "color"), "rgb(255, 0, 0)");
    assert_eq!(
        doc.resolved_style_value(id, "background-color"),
        "rgb(1, 2, 3)"
    );
}

/// A trailing space after `!important` is still split off: left in the value it fails Blitz's parse,
/// which drops the declaration while the mirror reports it.
#[test]
fn a_trailing_important_with_space_after_it_is_split_before_blitz_parses_it() {
    let (mut doc, errs) = run(
        r#"<title>t</title><div id=d style="color: blue">x</div><script>
        var s = document.getElementById('d').style;
        s.color = 'red !important ';
        s.setProperty('background-color', 'rgb(1, 2, 3) !important  ');
        document.title = [s.getPropertyValue('color'), s.getPropertyPriority('color'),
          s.getPropertyValue('background-color'), s.getPropertyPriority('background-color')].join('|');
      </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "red|important|rgb(1, 2, 3)|important"
    );
    doc.resolve_at_time_origin();
    let id = doc.get_element_by_id("d").expect("#d");
    assert_eq!(doc.resolved_style_value(id, "color"), "rgb(255, 0, 0)");
    assert_eq!(
        doc.resolved_style_value(id, "background-color"),
        "rgb(1, 2, 3)"
    );
}

/// A whitespace-only value removes the declaration in Blitz, and it leaves the mirror too: the
/// declaration is gone from `length`, `cssText` and `getPropertyValue`.
#[test]
fn a_whitespace_only_value_removes_the_declaration_from_the_mirror() {
    let (doc, errs) = run(
        r#"<title>t</title><div id=d style="color: red"></div><script>
        var s = document.getElementById('d').style;
        s.setProperty('color', '   ');
        var out = [s.getPropertyValue('color'), s.length, JSON.stringify(s.cssText)];
        s.width = '  ';
        out.push(s.getPropertyValue('width'), s.length, JSON.stringify(s.cssText));
        document.title = out.join('|');
      </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "|0|\"\"||0|\"\""
    );
}

/// The polyfill's pattern, cut down: a wrapper whose prototype forwards every listed property to the
/// element's own style is installed as `el.style`. A write the page makes afterwards must reach the
/// element: once laid out, the hidden `<div>` takes no height.
#[test]
fn a_wrapper_built_from_the_listing_forwards_a_pages_later_writes() {
    let (mut doc, errs) = run(r#"<title>t</title><div id=d>x</div><script>
        var el = document.getElementById('d'), real = el.style;
        function Wrapped() {}
        for (var p in document.documentElement.style) {
          (function (p) {
            Object.defineProperty(Wrapped.prototype, p, {
              get: function () { return real[p]; },
              set: function (v) { real[p] = v; },
              enumerable: true, configurable: true
            });
          })(p);
        }
        var w = new Wrapped();
        Object.defineProperty(el, 'style', { get: function () { return w; }, configurable: true });
        el.style.display = 'none';
        document.title = el.style.display + ' ' + real.display;
      </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(doc.find_title_node().unwrap().text_content(), "none none");
    doc.resolve_at_time_origin();
    let id = doc.get_element_by_id("d").expect("#d");
    let height = doc.get_node(id).unwrap().final_layout().size.height;
    assert_eq!(height, 0.0, "the page's write never reached the element");
}
