//! D100: `customElements` (F013: "customElements is not defined" killed `example.com`'s inline script).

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
fn define_upgrades_existing_and_later_elements_and_resolves_when_defined() {
    let (doc, errs) = run(r#"<x-a id=a></x-a><i id=out></i>
        <script>
          var log = [];
          customElements.whenDefined('x-a').then(function (c) { log.push('when:' + (c === XA)); });
          class XA extends HTMLElement {
            connectedCallback() { this.setAttribute('data-up', 'yes'); }
            hello() { return 'hi'; }
          }
          log.push(String(customElements.get('x-a')));
          customElements.define('x-a', XA);
          log.push(customElements.get('x-a') === XA);
          var a = document.getElementById('a');
          log.push(a.getAttribute('data-up') + ':' + a.hello());
          var made = document.createElement('x-a');
          log.push(made.hello());
          var bad = [];
          try { customElements.define('x-a', XA); } catch (e) { bad.push('dup'); }
          try { customElements.define('nodash', XA); } catch (e) { bad.push('name'); }
          log.push(bad.join('+'));
          Promise.resolve().then(function () {
            document.getElementById('out').textContent = log.join(',');
          });
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "undefined,true,yes:hi,hi,dup+name,when:true"
    );
}

#[test]
fn a_name_with_a_dot_upgrades_only_its_own_elements() {
    // C1: the name went into querySelectorAll as written, so `x-a.b` meant "x-a with class b" and upgraded
    // the wrong element (or none).
    let (doc, errs) = run(
        r#"<x-a id=a></x-a><x-b id=b></x-b><x-a.b id=ab></x-a.b><x-a id=c class=b></x-a>
        <i id=out></i>
        <script>
          class Dotted extends HTMLElement { who() { return 'dotted'; } }
          customElements.define('x-a.b', Dotted);
          var seen = ['a', 'b', 'ab', 'c'].map(function (id) {
            return typeof document.getElementById(id).who === 'function' ? id : '-';
          });
          document.getElementById('out').textContent = seen.join('');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "--ab-");
}

#[test]
fn invalid_names_still_throw_a_syntax_error() {
    let (doc, errs) = run(r#"<i id=out></i>
        <script>
          class C extends HTMLElement {}
          var names = ['nodash', 'X-upper', 'x-a:b', 'x-a b', 'x-a[b]', '1-a', ''];
          var kinds = names.map(function (n) {
            try { customElements.define(n, C); return 'ok'; } catch (e) { return e.name; }
          });
          document.getElementById('out').textContent = kinds.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "SyntaxError,SyntaxError,SyntaxError,SyntaxError,SyntaxError,SyntaxError,SyntaxError"
    );
}

/// docs.rs's rustdoc top bar attaches a shadow root from its `connectedCallback` and fills it; this
/// build renders no shadow DOM, but the call and the root's ordinary DOM reads must still work, or the
/// whole script after it dies.
#[test]
fn a_component_that_attaches_a_shadow_root_can_fill_it() {
    let (doc, errs) = run(r#"<x-bar id=b></x-bar><i id=out></i>
        <script>
          var log = [];
          class XB extends HTMLElement {
            connectedCallback() {
              var root = this.attachShadow({ mode: 'open' });
              root.innerHTML = '<p id=in>shadow text</p>';
              log.push(root.querySelector('#in').textContent);
              log.push(String(this.shadowRoot === root));
            }
          }
          customElements.define('x-bar', XB);
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "shadow text,true",
        "a component that attached a shadow root could not fill it"
    );
}

/// `attachShadow` refuses what a browser refuses: a missing init, a mode that is neither `open` nor
/// `closed`, and a second root on the same element; a `closed` root is not exposed through the host.
#[test]
fn attach_shadow_refuses_a_bad_init_and_a_second_root() {
    let (doc, errs) = run(r#"<div id=d></div><i id=out></i>
        <script>
          var log = [];
          var d = document.getElementById('d');
          function t(f) { try { f(); log.push('no error'); } catch (e) { log.push(e.name); } }
          t(function () { d.attachShadow(); });
          t(function () { d.attachShadow({ mode: 'nope' }); });
          var closed = d.attachShadow({ mode: 'closed' });
          log.push(String(d.shadowRoot) + ':' + closed.mode);
          t(function () { d.attachShadow({ mode: 'open' }); });
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "TypeError,TypeError,null:closed,NotSupportedError",
        "attachShadow accepted a shape a browser refuses"
    );
}

/// docs.rs and crates.io: `connectedCallback: TypeError: not a function`. A class field or an arrow
/// member is assigned by the class's constructor, which this registry never ran: the element got the
/// prototype but not the state, so every callback that read it threw.
#[test]
fn a_custom_element_starts_with_the_fields_its_constructor_sets() {
    let (doc, errs) = run(r#"<x-c id=c></x-c><i id=out></i>
        <script>
          var log = [];
          class XC extends HTMLElement {
            constructor() {
              super();
              this.hits = 0;
              this.go = () => { this.hits += 1; };
            }
            connectedCallback() { this.go(); log.push('up:' + this.hits); }
          }
          customElements.define('x-c', XC);
          log.push('after:' + document.getElementById('c').hits);
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "up:1,after:1",
        "the constructor did not run before connectedCallback read its fields"
    );
}

/// An element created after `define` gets the constructor's fields too, and keeps them when it is
/// inserted; without this the later element's `connectedCallback` threw exactly like the upgraded one.
#[test]
fn an_element_created_after_define_starts_with_its_constructors_fields() {
    let (doc, errs) = run(r#"<div id=box></div><i id=out></i>
        <script>
          var log = [];
          class XD extends HTMLElement {
            constructor() { super(); this.hits = 0; this.go = () => { this.hits += 1; }; }
          }
          customElements.define('x-d', XD);
          var made = document.createElement('x-d');
          log.push(typeof made.go + ':' + made.hits);
          document.getElementById('box').appendChild(made);
          made.go();
          log.push('inserted:' + made.hits);
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "function:0,inserted:1",
        "an element created after define had no constructor state"
    );
}

/// A constructor that throws is logged once and the element stays usable: its prototype, its own
/// attributes and its `connectedCallback` all still work.
#[test]
fn a_constructor_that_throws_logs_once_and_leaves_the_element_usable() {
    let (doc, errs) = run(r#"<x-e id=e></x-e><i id=out></i>
        <script>
          class XE extends HTMLElement {
            constructor() { super(); throw new Error('boom'); }
            hello() { return 'hi'; }
            connectedCallback() { this.setAttribute('data-up', 'yes'); }
          }
          customElements.define('x-e', XE);
          var e = document.getElementById('e');
          e.setAttribute('data-x', '1');
          document.getElementById('out').textContent =
            [e.hello(), e.getAttribute('data-x'), e.getAttribute('data-up')].join(',');
        </script>"#);
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("boom"), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "hi,1,yes",
        "a throwing constructor took the element with it"
    );
}

/// `define`'s own walk wraps each element before it sets the prototype, so the creation path and the
/// upgrade path both see it; the element must be constructed once, not twice.
#[test]
fn an_upgrade_constructs_one_element_once() {
    let (doc, errs) = run(r#"<x-f id=f></x-f><i id=out></i>
        <script>
          class XF extends HTMLElement {
            constructor() { super(); XF.built = (XF.built || 0) + 1; }
          }
          customElements.define('x-f', XF);
          var e = document.getElementById('f');
          document.querySelectorAll('x-f');
          e.setAttribute('data-built', String(XF.built));
          document.getElementById('out').textContent =
            [XF.built, e.getAttribute('data-built')].join(':');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "1:1",
        "an element was constructed more than once"
    );
}

/// A constructor that reaches its own node during the upgrade gets the one cached wrapper and runs once.
#[test]
fn a_constructor_that_queries_its_own_element_runs_once() {
    let (doc, errs) = run(r#"<x-r id=r></x-r><i id=out></i>
        <script>
          var runs = 0;
          class XR extends HTMLElement {
            constructor() { super(); runs += 1; this.me = document.getElementById('r'); }
          }
          customElements.define('x-r', XR);
          var r = document.getElementById('r');
          document.getElementById('out').textContent = runs + ':' + (r.me === r);
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "1:true",
        "the constructor forked or re-ran its element"
    );
}

/// `observedAttributes` names the attributes that call `attributeChangedCallback(name, oldValue,
/// newValue)`: the list is read once per class at define (not per element or per change), only the
/// observed names reach the callback, and an absent old or new value is `null`.
#[test]
fn attribute_changes_reach_the_observed_attributes_of_an_upgraded_element() {
    let (doc, errs) = run(r#"<x-g id=g></x-g><i id=out></i>
        <script>
          var log = [];
          var reads = 0;
          class XG extends HTMLElement {
            static get observedAttributes() { reads += 1; return ['x']; }
            attributeChangedCallback(name, oldValue, newValue) {
              log.push(name + ':' + oldValue + ':' + newValue);
            }
          }
          customElements.define('x-g', XG);
          var g = document.getElementById('g');
          g.setAttribute('x', '1');
          g.setAttribute('x', '2');
          g.removeAttribute('x');
          g.setAttribute('y', '1');
          document.getElementById('out').textContent = log.join(',') + ' reads=' + reads;
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "x:null:1,x:1:2,x:2:null reads=1",
        "attributeChangedCallback did not hear the observed attribute, or heard too much"
    );
}

/// `disconnectedCallback` runs once when an upgraded element leaves the document (`remove()`, which
/// goes through `removeChild`, and `replaceChild`), and appending it again runs `connectedCallback`.
#[test]
fn removing_an_upgraded_element_disconnects_and_appending_it_again_reconnects() {
    let (doc, errs) = run(r#"<x-h id=h></x-h><div id=box></div><i id=out></i>
        <script>
          var log = [];
          class XH extends HTMLElement {
            connectedCallback() { log.push('on'); }
            disconnectedCallback() { log.push('off'); }
          }
          customElements.define('x-h', XH);
          var h = document.getElementById('h');
          var box = document.getElementById('box');
          h.remove();
          box.appendChild(h);
          box.replaceChild(document.createElement('span'), h);
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "on,off,on,off",
        "lifecycle callbacks did not follow the element out and back in, or fired more than once"
    );
}

/// A removed or inserted subtree reacts as a whole: an upgraded custom element inside it hears
/// `disconnectedCallback` / `connectedCallback` with the container it travels in.
#[test]
fn lifecycle_callbacks_follow_a_whole_subtree() {
    let (doc, errs) = run(
        r#"<div id=wrap><x-i id=i></x-i></div><div id=box></div><i id=out></i>
        <script>
          var log = [];
          class XI extends HTMLElement {
            connectedCallback() { log.push('on'); }
            disconnectedCallback() { log.push('off'); }
          }
          customElements.define('x-i', XI);
          var wrap = document.getElementById('wrap');
          var box = document.getElementById('box');
          wrap.remove();
          box.appendChild(wrap);
          document.getElementById('out').textContent = log.join(',');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "on,off,on",
        "a subtree's custom elements missed their lifecycle callbacks"
    );
}

/// A `connectedCallback` that inserts a custom element child must not call the child's callback
/// a second time from the enclosing walk: the walk collects its targets before it runs page code,
/// so the child is called once, by the append that inserted it.
#[test]
fn a_connected_callback_inserting_a_child_calls_it_once() {
    let (doc, errs) = run(r#"<div id=box></div><i id=out></i>
        <script>
          var log = [];
          class XC extends HTMLElement { connectedCallback() { log.push('c'); } }
          class XP extends HTMLElement {
            connectedCallback() { log.push('p'); this.appendChild(document.createElement('x-c')); }
          }
          customElements.define('x-c', XC);
          customElements.define('x-p', XP);
          var box = document.getElementById('box');
          box.appendChild(document.createElement('x-p'));
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "p,c");
}

/// A `connectedCallback` that takes a later element of the same inserted subtree out of the document:
/// that element was collected for the walk, but it is detached by its turn, so it hears only its
/// `disconnectedCallback`, never a `connectedCallback` while it is out of the document.
#[test]
fn an_element_removed_by_an_earlier_reaction_hears_no_connected_callback() {
    let (doc, errs) = run(r#"<i id=out></i>
        <script>
          var log = [];
          class XR extends HTMLElement {
            connectedCallback() {
              log.push('up:' + this.id + ':' + this.isConnected);
              var next = document.getElementById('r2');
              if (this.id === 'r1' && next) next.parentNode.removeChild(next);
            }
            disconnectedCallback() { log.push('down:' + this.id); }
          }
          customElements.define('x-r', XR);
          var box = document.createElement('div');
          box.innerHTML = '<x-r id=r1></x-r><x-r id=r2></x-r>';
          document.body.appendChild(box);
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "up:r1:true,down:r2");
}

/// The subtree walk reads the document, not the page-replaceable `childNodes`: a container whose
/// `childNodes` the page hid still connects the custom element inside it.
#[test]
fn a_hidden_child_nodes_getter_does_not_hide_a_custom_element_from_the_walk() {
    let (doc, errs) = run(r#"<i id=out></i>
        <script>
          var log = [];
          class XH extends HTMLElement {
            connectedCallback() { log.push('up:' + this.id); }
          }
          customElements.define('x-h', XH);
          var box = document.createElement('div');
          box.innerHTML = '<span><x-h id=h1></x-h></span>';
          Object.defineProperty(box, 'childNodes', { get: function () { return []; } });
          document.body.appendChild(box);
          document.getElementById('out').textContent = log.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "up:h1");
}
