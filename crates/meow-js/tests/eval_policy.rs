//! `script-src` without `'unsafe-eval'` refuses every string-to-code path (CSP3): `eval`, the
//! `Function` constructors of every function kind, and a timer given a string.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const URL: &str = "http://a.test/page.html";
/// A policy that admits the page's own inline script and still lacks `'unsafe-eval'`.
const REFUSING: &str = "script-src 'self' 'unsafe-inline'";
const ALLOWING: &str = "script-src 'self' 'unsafe-inline' 'unsafe-eval'";

/// Run a page whose one script is `script`, wrapped so a throw is reported as `refused:<name>`, and
/// return what it wrote into `#out` and the errors the run logged.
fn run(script: &str, policy: Option<&str>) -> (BaseDocument, Vec<String>) {
    let html = format!(
        "<!doctype html><p id=out></p><script>\
         var out = [];\
         try {{ {script} }} catch (e) {{ out.push('refused:' + e.name); }}\
         document.getElementById('out').textContent = out.join('|');\
         </script>"
    );
    let config = DocumentConfig {
        base_url: Some(URL.to_owned()),
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(&html, config).into_inner();
    let policy = policy.map(meow_net::ScriptPolicy::parse);
    let (_js, errs) = meow_js::start_with_policy(&mut doc, Some(URL), policy.as_ref());
    (doc, errs)
}

fn out(doc: &BaseDocument) -> String {
    let n = doc.get_element_by_id("out").expect("out");
    doc.get_node(n).unwrap().text_content()
}

/// Every path in one script, each result pushed to `out`.
const ALL: &str = "
  out.push(eval('1+1'));
  out.push((0, eval)('2+2'));
  out.push(Function('return 3')());
  out.push(new Function('return 4')());
  out.push((function(){}).constructor('return 5')());
  out.push((async function(){}).constructor('return 6')() instanceof Promise);
  out.push((function*(){}).constructor('yield 7')() instanceof Object);
  out.push((async function*(){}).constructor('yield 8')() instanceof Object);
  out.push(globalThis.eval('9+9'));
";

#[test]
fn a_direct_eval_is_refused_without_unsafe_eval() {
    assert_eq!(
        out(&run("out.push(eval('1+1'))", Some(REFUSING)).0),
        "refused:EvalError"
    );
}

#[test]
fn an_indirect_eval_is_refused_without_unsafe_eval() {
    assert_eq!(
        out(&run("out.push((0, eval)('1+1'))", Some(REFUSING)).0),
        "refused:EvalError"
    );
    assert_eq!(
        out(&run("out.push(globalThis.eval('1+1'))", Some(REFUSING)).0),
        "refused:EvalError"
    );
}

#[test]
fn a_function_constructor_is_refused_without_unsafe_eval() {
    assert_eq!(
        out(&run("out.push(Function('return 1')())", Some(REFUSING)).0),
        "refused:EvalError"
    );
    assert_eq!(
        out(&run("out.push(new Function('return 1')())", Some(REFUSING)).0),
        "refused:EvalError"
    );
}

#[test]
fn a_functions_constructor_property_is_refused_without_unsafe_eval() {
    assert_eq!(
        out(&run(
            "out.push((function(){}).constructor('return 1')())",
            Some(REFUSING)
        )
        .0),
        "refused:EvalError"
    );
}

/// The global `Function` is a thrower with Function's shape: a bundle that reads
/// `Function.prototype.call`/`bind`, tests `instanceof Function` or uncurries a builtin still loads
/// under a policy that refuses eval, and the thrower is named `eval` for pages that sniff it.
#[test]
fn the_function_global_keeps_its_shape_under_a_refusal() {
    let script = r#"
      out.push(typeof Function.prototype.call === 'function');
      out.push(typeof Function.prototype.bind === 'function');
      out.push((function() {}) instanceof Function);
      out.push(Function.prototype.constructor === Function);
      out.push(Function.prototype.bind.call(Function.prototype.call, Function.prototype.call)(Array.prototype.slice, [1, 2])[1] === 2);
      out.push(eval.name);
    "#;
    assert_eq!(
        out(&run(script, Some(REFUSING)).0),
        "true|true|true|true|true|eval"
    );
}

#[test]
fn an_async_functions_constructor_is_refused_without_unsafe_eval() {
    assert_eq!(
        out(&run(
            "out.push((async function(){}).constructor('return 1'))",
            Some(REFUSING)
        )
        .0),
        "refused:EvalError"
    );
}

#[test]
fn a_generators_constructor_is_refused_without_unsafe_eval() {
    assert_eq!(
        out(&run(
            "out.push((function*(){}).constructor('yield 1'))",
            Some(REFUSING)
        )
        .0),
        "refused:EvalError"
    );
}

#[test]
fn an_async_generators_constructor_is_refused_without_unsafe_eval() {
    assert_eq!(
        out(&run(
            "out.push((async function*(){}).constructor('yield 1'))",
            Some(REFUSING)
        )
        .0),
        "refused:EvalError"
    );
}

/// A page that tries to reach a constructor it could call: every route ends at the same refusing
/// value, so no recovery is possible — `Reflect.construct` takes the value it is given, and every
/// `.constructor` reachable from a function, an object, an array or a class is the same one.
#[test]
fn a_hostile_page_cannot_recover_a_constructor() {
    let script = r#"
      var tries = [
        function () { return Reflect.construct(Function, ['return 1']); },
        function () { return Reflect.construct((function(){}).constructor, ['return 1']); },
        function () { return Object.getPrototypeOf(function(){}).constructor('return 1'); },
        function () { return Object.getPrototypeOf(async function(){}).constructor('return 1'); },
        function () { return globalThis.eval('1'); },
        function () { return ({}).toString.constructor('return 1'); },
        function () { return [].map.constructor('return 1'); },
        function () { return (class {}).constructor('return 1'); },
      ];
      for (var i = 0; i < tries.length; i += 1) {
        try { tries[i](); out.push('ran:' + i); } catch (e) { out.push(e.name); }
      }
    "#;
    assert_eq!(
        out(&run(script, Some(REFUSING)).0),
        "EvalError|EvalError|EvalError|EvalError|EvalError|EvalError|EvalError|EvalError"
    );
}

/// A page cannot lift the refusal: the switch lives in the prelude's closure, not on `__meow`, so a
/// page that reaches the host object has no handle to call, and eval stays refused.
#[test]
fn a_page_cannot_lift_the_eval_refusal() {
    let script = r#"
      try { __meow.evalPolicy(false); } catch (e) { out.push('no-hook'); }
      try { out.push(eval('1+1')); } catch (e) { out.push(e.name); }
    "#;
    assert_eq!(out(&run(script, Some(REFUSING)).0), "no-hook|EvalError");
}

/// `'unsafe-eval'` in the policy allows every path, exactly as no policy does.
#[test]
fn unsafe_eval_allows_every_path() {
    let (doc, errs) = run(ALL, Some(ALLOWING));
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "2|4|3|4|5|true|true|true|18");
}

#[test]
fn with_no_policy_every_path_works() {
    let (doc, errs) = run(ALL, None);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "2|4|3|4|5|true|true|true|18");
}

/// A string timer is code: refused, it runs nothing and the refusal is reported; a function timer
/// still runs, and an inline `on…=` handler still compiles — an inline handler is inline script,
/// judged by `'unsafe-inline'`, not by `'unsafe-eval'`.
#[test]
fn a_string_timer_runs_nothing_and_an_inline_handler_still_runs() {
    let html = "<!doctype html><p id=out></p><div id=b onclick=\"out.push('handler')\"></div><script>\
         var out = [];\
         setTimeout(\"out.push('string ran')\", 0);\
         setInterval(\"out.push('string ran')\", 0);\
         setTimeout(function () { out.push('timer ran'); document.getElementById('out').textContent = out.join('|'); }, 0);\
         document.getElementById('b').dispatchEvent(new MouseEvent('click'));\
         document.getElementById('out').textContent = out.join('|');\
         </script>";
    let config = DocumentConfig {
        base_url: Some(URL.to_owned()),
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let policy = meow_net::ScriptPolicy::parse(REFUSING);
    let (js, mut errs) = meow_js::start_with_policy(&mut doc, Some(URL), Some(&policy));
    let js = js.expect("the page has a script");
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(10))
    });
    errs.extend(js.take_errors());
    assert_eq!(out(&doc), "handler|timer ran", "{errs:?}");
    let refused = errs
        .iter()
        .filter(|e| e.contains("refused by the page's Content-Security-Policy"))
        .count();
    assert_eq!(refused, 2, "each string timer is reported once: {errs:?}");
}
