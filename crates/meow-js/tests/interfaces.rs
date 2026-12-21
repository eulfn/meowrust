//! The interface globals a site feature-detects: mozilla.org's bundle dies on its first line with
//! `Element is not defined`, and every wrapper's prototype chain is already built on
//! `Node`/`Element`/`HTMLElement` — the classes were simply never exported. Window-free.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::Js;

fn page(html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some("http://example.test/".to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, Some("http://example.test/"));
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn the_interface_globals_are_the_prototypes_the_wrappers_use() {
    let (doc, _js) = page(
        r#"<div id=box><span id=it>hi</span></div><p id=o></p><script>
          var out = [];
          var div = document.getElementById('box');
          var t = document.getElementById('it').firstChild;
          out.push(typeof Node, typeof Element, typeof HTMLElement, typeof Text);
          out.push(div instanceof Element, div instanceof Node, div instanceof HTMLElement);
          out.push(t instanceof Node, t instanceof Element, t instanceof Text);
          out.push(document.body instanceof Element, document.documentElement instanceof Node);
          out.push(Object.getPrototypeOf(div) === HTMLElement.prototype);
          out.push(Object.getPrototypeOf(HTMLElement.prototype) === Element.prototype);
          out.push(Object.getPrototypeOf(Element.prototype) === Node.prototype);
          Element.prototype.marker = 7;
          out.push(div.marker, document.createElement('b').marker);
          out.push(new Event('x') instanceof Event);
          document.getElementById('o').textContent = out.join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "function|function|function|function|true|true|true|true|false|true|true|true|true|true|true|7|7|true"
    );
}

/// A page cannot forge a handle: the exported constructors refuse even a valid node id, so a wrapper
/// never bypasses the cache (identity and listener maps stay one per node).
#[test]
fn a_page_cannot_forge_a_valid_node_handle() {
    let (doc, _js) = page(
        r#"<p id=o></p><script>
          var seen = [];
          try { new Element(document.body._id); } catch (e) { seen.push(e.name); }
          try { new Node(1); } catch (e) { seen.push(e.name); }
          try { new Text(document.body.firstChild); } catch (e) { seen.push(e.name); }
          try { new HTMLElement(document.body._id); } catch (e) { seen.push(e.name); }
          document.getElementById('o').textContent = seen.join(',');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "TypeError,TypeError,TypeError,TypeError",
        "a forged valid node id must be refused, not wrapped"
    );
}

/// The exported constructors take an internal node handle, which a page cannot forge: a made-up one is
/// a catchable error, never a crash, and the page goes on to finish its script.
#[test]
fn a_page_made_wrapper_fails_catchably() {
    let (doc, _js) = page(
        r#"<p id=o></p><script>
          var seen = [];
          try { new Element().tagName; } catch (e) { seen.push(e.name); }
          try { new Node().textContent; } catch (e) { seen.push(e.name); }
          try { new Text(999999).data = 'x'; } catch (e) { seen.push(e.name); }
          document.getElementById('o').textContent = 'alive:' + seen.length;
        </script>"#,
    );
    assert_eq!(text(&doc, "o"), "alive:3");
}

/// `EventTarget` is the root of every node's chain, as in a browser: a page that patches
/// `EventTarget.prototype.addEventListener` (an instrumentation or zone library does) reaches every
/// node's listeners, and `new EventTarget()` is a standalone emitter a page can subclass.
#[test]
fn event_target_is_the_root_of_the_chain_and_a_standalone_emitter() {
    let (doc, _js) = page(
        r#"<div id=box></div><p id=o></p><script>
          var out = [];
          var div = document.getElementById('box');
          out.push(typeof EventTarget);
          out.push(Object.getPrototypeOf(Node.prototype) === EventTarget.prototype);
          out.push(div instanceof EventTarget, Object.prototype.hasOwnProperty.call(Node.prototype, 'addEventListener'));
          var seen = 0;
          var orig = EventTarget.prototype.addEventListener;
          EventTarget.prototype.addEventListener = function (t, f, o) { seen += 1; return orig.call(this, t, f, o); };
          var hits = 0;
          div.addEventListener('ping', function () { hits += 1; });
          div.dispatchEvent(new Event('ping'));
          EventTarget.prototype.addEventListener = orig;
          out.push(seen, hits);
          var et = new EventTarget();
          var got = [];
          var f = function (e) { got.push(e.type + ':' + (e.target === et)); };
          et.addEventListener('a', f);
          out.push(et.dispatchEvent(new Event('a')));
          et.removeEventListener('a', f);
          et.dispatchEvent(new Event('a'));
          out.push(got.join(','));
          class Emitter extends EventTarget { fire() { return this.dispatchEvent(new CustomEvent('x', { detail: 3 })); } }
          var em = new Emitter();
          var detail = 0;
          em.addEventListener('x', function (e) { detail = e.detail; });
          em.fire();
          out.push(em instanceof EventTarget, detail);
          document.getElementById('o').textContent = out.join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "function|true|true|false|1|1|true|a:true|true|3"
    );
}

/// The interface objects a bundle reads `.prototype` of or tests with `instanceof`: `CharacterData`
/// and `Comment` under `Node`, `Document`/`HTMLDocument` for the document and `Window` for the global.
/// None of them builds anything: each throws when a page calls it.
#[test]
fn the_document_window_and_character_data_interfaces_exist() {
    let (doc, _js) = page(
        r#"<span id=s>hi<!--note--></span><p id=o></p><script>
          var out = [];
          var span = document.getElementById('s');
          var t = span.firstChild, c = span.lastChild;
          out.push(typeof CharacterData, typeof Comment, typeof Document, typeof HTMLDocument, typeof Window);
          out.push(t instanceof CharacterData, c instanceof CharacterData, c instanceof Comment, t instanceof Comment);
          out.push(Object.getPrototypeOf(CharacterData.prototype) === Node.prototype, c.data);
          out.push(document instanceof HTMLDocument, document instanceof Document, document instanceof EventTarget);
          out.push(window instanceof Window, window instanceof EventTarget);
          var docHits = 0;
          document.addEventListener('poke', function () { docHits += 1; });
          document.dispatchEvent(new Event('poke'));
          out.push(docHits);
          var refused = [];
          [Document, HTMLDocument, Window, CharacterData, Comment].forEach(function (C) {
            try { new C(); } catch (e) { refused.push(e.name); }
          });
          out.push(refused.join(','));
          document.getElementById('o').textContent = out.join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "function|function|function|function|function|true|true|true|false|true|note|true|true|true|true|true|1|TypeError,TypeError,TypeError,TypeError,TypeError"
    );
}

/// The document's members live on the prototype side of its chain, so a page that patches
/// `Document.prototype.x` reaches `document.x` (frameworks wrap `getElementById`, `querySelector`
/// and `addEventListener` that way). The members are inherited rather than own, the getters keep
/// working, and the document's identity stays the same.
#[test]
fn the_documents_members_live_on_its_prototype() {
    let (doc, _js) = page(
        r#"<p id=o></p><p id=second></p><script>
          var out = [], o = document.getElementById('o');
          Document.prototype.getElementById = function () { return 'probe'; };
          out.push(document.getElementById('second'));
          Document.prototype.poked = 7;
          out.push(document.poked);
          out.push(Object.prototype.hasOwnProperty.call(document, 'getElementById'));
          out.push(document instanceof HTMLDocument, document instanceof Document, document instanceof EventTarget);
          out.push(typeof document.querySelector, typeof document.addEventListener);
          out.push(typeof document.cookie, typeof document.referrer, document.location === window.location);
          o.textContent = out.join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "probe|7|false|true|true|true|function|function|string|string|true"
    );
}

/// An element is wrapped in its tag's own interface where the tag has one here, so `instanceof
/// HTMLInputElement` and `HTMLAnchorElement.prototype` work; each stays an `HTMLElement` with every
/// member it had, a custom element keeps its own class, and the constructors stay illegal.
#[test]
fn an_element_is_wrapped_in_its_tags_interface() {
    let (doc, _js) = page(
        r#"<a id=a href="/next">n</a><input id=i value=v><span id=s></span><p id=o></p><script>
          var out = [];
          var a = document.getElementById('a'), i = document.getElementById('i'), s = document.getElementById('s');
          out.push(a instanceof HTMLAnchorElement, a instanceof HTMLElement, a.href);
          out.push(i instanceof HTMLInputElement, i.value, s instanceof HTMLInputElement);
          out.push(Object.getPrototypeOf(HTMLInputElement.prototype) === HTMLElement.prototype);
          out.push(document.createElement('img') instanceof HTMLImageElement, new Image() instanceof HTMLImageElement);
          out.push(document.createElement('video') instanceof HTMLMediaElement, document.createElement('audio') instanceof HTMLAudioElement);
          out.push(document.createElement('template') instanceof HTMLTemplateElement, document.createElement('h3') instanceof HTMLHeadingElement);
          out.push(document.createElement('form') instanceof HTMLFormElement, document.createElement('iframe') instanceof HTMLIFrameElement);
          HTMLInputElement.prototype.kind = 'input';
          out.push(i.kind, s.kind === undefined);
          class XThing extends HTMLElement {}
          customElements.define('x-thing', XThing);
          out.push(document.createElement('x-thing') instanceof XThing);
          var refused = 0;
          try { new HTMLInputElement(); } catch (e) { refused += e instanceof TypeError ? 1 : 0; }
          out.push(refused);
          document.getElementById('o').textContent = out.join('|');
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "true|true|http://example.test/next|true|v|false|true|true|true|true|true|true|true|true|true|input|true|true|1"
    );
}
