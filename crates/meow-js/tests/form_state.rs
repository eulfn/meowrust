//! Form state a script can read and set (M6): `checked`, `defaultChecked`, `disabled`, a select's
//! `value`, `selectedIndex` and `options`, an option's `selected` and `value`. The state is the one the
//! shell's form data set reads, so a script-set value is what a submit would send.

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

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_script_reads_and_sets_checkboxes_radios_selects_and_disabled() {
    let (doc, errs) = run(r#"<form id=f>
          <input type=checkbox id=c>
          <input type=radio name=r id=r1 checked>
          <input type=radio name=r id=r2>
          <select id=s><option value=a>A</option><option value=b>B</option><option>C</option></select>
          <input id=t disabled>
        </form><p id=out></p>
        <script>
          var $ = (id) => document.getElementById(id);
          var out = [];
          out.push($('c').checked);
          $('c').checked = true;
          out.push($('c').checked);
          out.push($('r1').checked);
          $('r2').checked = true;
          out.push($('r1').checked);
          out.push($('r2').checked);
          var s = $('s');
          out.push(s.value, s.selectedIndex);
          s.value = 'b';
          out.push(s.value, s.selectedIndex);
          out.push(s.options.length, s.options[2].value, s.options[1].selected, s.options[0].selected);
          out.push($('t').disabled);
          $('t').disabled = false;
          out.push($('t').getAttribute('disabled'));
          out.push($('r1').defaultChecked);
          $('out').textContent = out.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "false,true,true,false,true,a,0,b,1,3,C,true,false,true,,true"
    );
}

/// A file input's value can only be cleared by a script, never set to another string: a browser
/// throws InvalidStateError and keeps the user's choice. The shell keeps the chosen files only while
/// the shown value still names the first one, so a write that landed would silently drop them.
#[test]
fn a_nonempty_write_to_a_file_inputs_value_throws_and_keeps_its_value() {
    let (doc, errs) = run(r#"<form id=f>
          <input type=file id=file value="C:\fakepath\photo.png">
          <input type=hidden id=h>
          <input type=checkbox id=c>
          <input type=radio id=r>
        </form><p id=out></p>
        <script>
          var $ = (id) => document.getElementById(id);
          function write(el, v) { try { el.value = v; return 'ok'; } catch (e) { return e.name; } }
          var out = [];
          out.push(write($('file'), 'x'));
          out.push($('file').value);
          out.push($('file').getAttribute('value'));
          out.push(write($('file'), ''));
          out.push($('file').value);
          out.push(write($('h'), 'hid'), $('h').value);
          out.push(write($('c'), 'on'), $('c').value);
          out.push(write($('r'), 'yes'), $('r').value);
          $('out').textContent = out.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "InvalidStateError,C:\\fakepath\\photo.png,C:\\fakepath\\photo.png,ok,,ok,hid,ok,on,ok,yes"
    );
}

#[test]
fn a_multiple_select_keeps_every_marked_option_and_a_script_does_not_fire_change() {
    let (doc, errs) = run(
        r#"<select id=m multiple><option id=x selected>X</option><option id=y>Y</option></select>
        <p id=out></p>
        <script>
          var fired = 0;
          var m = document.getElementById('m');
          m.addEventListener('change', function () { fired++; });
          m.options[1].selected = true;
          document.getElementById('out').textContent =
            m.selectedOptions.length + ',' + m.options[0].selected + ',' + fired;
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "2,true,0");
}
