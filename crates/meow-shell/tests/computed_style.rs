//! `getComputedStyle` (M6 pass) against the shell's own page: the style pass the window's first frame
//! runs, then the page's scripts, reading what they computed. The prelude answers from the inline
//! `style` attribute first and the document's resolved style after, and only falls back to the initial
//! `display`/`visibility` when the resolved style has nothing to say.

use meow_shell::build_page_unscripted;

/// The page: a class that hides, a rule that colours, the same rule on an element with its own inline
/// colour, and an unstyled sibling. The scripts run after the style pass, as the window's first frame
/// runs them.
const PAGE: &str = r#"<!doctype html><style>
  .hidden { display: none }
  #x { color: red }
  #i { color: red }
</style><body>
  <div id=hidden class=hidden>h</div>
  <div id=x>x</div>
  <div id=u>u</div>
  <div id=i style="color: green">i</div>
  <i id=out></i>
  <script>
    var hidden = getComputedStyle(document.getElementById('hidden'));
    var x = getComputedStyle(document.getElementById('x'));
    var u = getComputedStyle(document.getElementById('u'));
    var i = getComputedStyle(document.getElementById('i'));
    var detached = getComputedStyle(document.createElement('div'));
    document.getElementById('out').textContent = [
      hidden.display,
      x.color,
      u.color,
      x.getPropertyValue('display') === x.display,
      i.color,
      detached.color,
    ].join('|');
  </script></body>"#;

/// Build the page unscripted, run the style pass, then the scripts, and return what they wrote into
/// `#out`.
fn run() -> String {
    let mut page = build_page_unscripted(PAGE, "http://127.0.0.1/", None);
    page.resolve_at_time_origin();
    page.run_scripts();
    let id = page.get_element_by_id("out").expect("#out");
    page.get_node(id).unwrap().text_content()
}

#[test]
fn a_stylesheet_hidden_and_colored_node_resolves_before_the_scripts() {
    let got = run();
    let p: Vec<&str> = got.split('|').collect();
    assert_eq!(p.len(), 6, "{got:?}");
    assert_eq!(
        p[0], "none",
        "a class of display:none reads the initial block: {got:?}"
    );
    assert!(
        !p[1].is_empty(),
        "#x{{color:red}} has no resolved color: {got:?}"
    );
    assert_ne!(
        p[1], p[2],
        "#x reads the stylesheet color and its sibling the same: {got:?}"
    );
    assert_eq!(
        p[3], "true",
        "getPropertyValue('display') and .display disagree: {got:?}"
    );
}

#[test]
fn inline_style_still_wins_over_the_stylesheet() {
    let got = run();
    let p: Vec<&str> = got.split('|').collect();
    assert_eq!(p.len(), 6, "{got:?}");
    assert_eq!(
        p[4], "green",
        "the inline color lost to the stylesheet rule: {got:?}"
    );
}

#[test]
fn a_detached_node_has_no_resolved_style() {
    let got = run();
    let p: Vec<&str> = got.split('|').collect();
    assert_eq!(p.len(), 6, "{got:?}");
    assert_eq!(
        p[5], "",
        "a detached node reads a color it was never given: {got:?}"
    );
}

/// A page can take its own `<html>` out of the document (into a fragment); the document then has no
/// root element, and `getComputedStyle` must still answer with the initial fallback instead of
/// panicking the window thread, as `root_element()` (an unwrap) did.
#[test]
fn a_document_without_a_root_element_still_answers_computed_style() {
    let mut page = meow_shell::build_page(
        r#"<div id=d>d</div><script>
          var d = document.getElementById('d');
          var root = document.documentElement;
          document.createDocumentFragment().appendChild(root);
          // The page's own nodes are out of the document now, so the answer leaves as an error line,
          // from a timer. No style pass runs here (there is no root to style): what the call must do
          // is answer without panicking.
          setTimeout(function () {
            throw new Error('got ' + document.documentElement + ':' + getComputedStyle(d).display);
          }, 0);
        </script>"#,
        "http://127.0.0.1/",
        None,
    );
    page.resolve_at_time_origin();
    page.tick(std::time::Instant::now() + std::time::Duration::from_millis(10));
    let errors = page.take_js_errors();
    assert!(
        errors.iter().any(|e| e.contains("got null:block")),
        "{errors:?}"
    );
}
