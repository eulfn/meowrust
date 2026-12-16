//! F011 failure 5 (D78): the interface objects and members the compat survey found missing.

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
fn the_interfaces_and_members_the_survey_named_are_present() {
    let (doc, errs) = run(r#"<p id=p>x</p><div id=box></div>
        <script>
          var ok = [];
          ok.push(typeof HTMLElement, typeof HTMLLinkElement, typeof HTMLScriptElement);
          ok.push(document.body instanceof HTMLElement);
          ok.push(document.documentElement instanceof HTMLElement);
          ok.push(document.createElement('link') instanceof HTMLLinkElement);
          ok.push(document.createElement('script') instanceof HTMLScriptElement);
          ok.push(document.currentScript instanceof HTMLScriptElement);
          ok.push(document.currentScript.tagName);
          ok.push(document.readyState, document.hidden, document.cookie);
          ok.push(document.getElementsByTagName('p').length, document.getElementsByClassName('none').length);
          var box = document.getElementById('box');
          box.innerText = 'set';
          box.insertAdjacentHTML('beforeend', '<i id=it>it</i>');
          box.insertAdjacentHTML('afterbegin', '<b id=ab>ab</b>');
          ok.push(box.textContent);
          box.insertBefore(document.getElementById('it'), document.getElementById('ab'));
          ok.push(box.textContent);
          ok.push(document.fonts.ready instanceof Promise, document.all === undefined);
          ok.push(box.offsetWidth);
          box.setAttribute('data-a', '1');
          ok.push(box.getAttributeNames().includes('data-a'));
          box.dataset.fooBar = 'z';
          ok.push(box.dataset.fooBar, box.getAttribute('data-foo-bar'));
          ok.push(box.firstElementChild.id);
          ok.push(box.firstElementChild.nextElementSibling.id);
          ok.push(typeof document.createElement('canvas').getContext('2d'));
          ok.push(document.body.content === document.body);
          ok.push(document.hasFocus());
          var ev = document.createEvent('Event'); ev.initEvent('x', true, false);
          ok.push(ev.type, ev.bubbles, ev.cancelable);
          document.title = ok.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    // The script runs before `DOMContentLoaded`, so `document.readyState` is `"loading"` here (F019
    // step 5); it used to read the hardcoded `"complete"`.
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "function|function|function|true|true|true|true|true|SCRIPT|loading|false||1|0|absetit|itabset|true|true|0|true|z|z|it|ab|object|true|true|x|true|false"
    );
}

/// D90: `createElement`'s name rule is the DOM's, not "letters and a dash". Modernizr — mozilla.org's
/// `lib.js` among others — feature-tests with `document.createElement("_")`, and a browser builds it;
/// refusing the name aborted that bundle before it defined `window.Mozilla.Utils`, which is what the
/// compat survey reported as `cannot read property 'allowsMotion' of undefined`.
#[test]
fn create_element_accepts_the_names_a_browser_accepts() {
    let (doc, errs) = run(r#"<p id=p>x</p>
        <script>
          var ok = [];
          ok.push(document.createElement('_').tagName, document.createElement('x-y').tagName);
          ok.push(document.createElement('DIV').tagName, document.createElement('h1').tagName);
          try { document.createElement(''); ok.push('built'); } catch (e) { ok.push(e.name); }
          try { document.createElement('a b'); ok.push('built'); } catch (e) { ok.push(e.name); }
          document.title = ok.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "_|X-Y|DIV|H1|Error|Error"
    );
}

/// The Permissions API as a feature-detection target: a page that asks `navigator.permissions.query`
/// (geolocation, notifications, camera) must get an answer, not a TypeError that takes the rest of its
/// script with it. This browser grants no permission, so every answer is `denied` — which is true — and
/// the page's own fallback runs. `name` echoes the descriptor, `change` never fires because no state
/// ever changes, and a descriptor with no `name` rejects with a TypeError, as the spec's `query` does.
#[test]
fn navigator_permissions_answers_denied_and_never_calls_change() {
    let (doc, errs) = run(r#"<title>t</title><script>
        (async () => {
          const out = [];
          try {
            const st = await navigator.permissions.query({ name: 'geolocation' });
            out.push(st.state, st.name);
            let changed = 'nochange';
            st.addEventListener('change', () => { changed = 'fired'; });
            out.push(changed);
            try { await navigator.permissions.query({}); } catch (e) { out.push(e.name); }
            out.push('after');
            document.title = out.join('|');
          } catch (e) {
            document.title = 'threw:' + e.name;
          }
        })();
      </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "denied|geolocation|nochange|TypeError|after"
    );
}
