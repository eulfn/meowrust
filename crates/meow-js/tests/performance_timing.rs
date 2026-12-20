//! GitHub issue #8: youtube.com throws on `performance.timing.responseStart` (read at load by its
//! beacon). `window.performance` was only `{ now }`, so the object itself was undefined.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const URL: &str = "http://example.com/page";

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        base_url: Some(URL.to_owned()),
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(URL));
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// A page reads the navigation timing the way a beacon does: `performance.timing.responseStart` is a
/// finite epoch millisecond, every mark equals the time origin (this build has no network timings),
/// `performance.now()` still rises, and the entries API answers empty arrays while marks store nothing.
#[test]
fn performance_names_a_time_origin_and_a_navigation_timing() {
    let (doc, errs) = run(
        r#"<!doctype html><title>perf</title><body><p id=out></p><script>
          var t = performance.timing;
          var a = performance.now();
          for (var i = 0; i < 200000; i++) Math.sqrt(i);
          var b = performance.now();
          var out = [
            isFinite(performance.timeOrigin) && performance.timeOrigin > 0,
            typeof t.responseStart,
            isFinite(t.responseStart) && t.responseStart > 0,
            t.navigationStart === performance.timeOrigin &&
              t.fetchStart === t.responseStart && t.requestStart === t.responseStart &&
              t.responseEnd === t.responseStart && t.domContentLoadedEventEnd === t.responseStart &&
              t.loadEventEnd === t.responseStart,
            b > 0 && b >= a,
            performance.getEntriesByType('navigation').length,
            performance.getEntriesByName('anything').length,
          ];
          for (var j = 0; j < 1000; j++) performance.mark('m' + j);
          performance.measure('m1');
          performance.clearMarks();
          performance.clearMeasures();
          out.push(performance.getEntriesByName('m1').length, 'no throw');
          var mk = performance.mark('x');
          var ms = performance.measure('y');
          out.push(typeof mk.startTime, mk.startTime > 0, mk.entryType,
                   ms.entryType, performance.getEntries().length,
                   performance.navigation.type, performance.navigation.redirectCount,
                   performance.toJSON().timeOrigin === performance.timeOrigin);
          document.getElementById('out').textContent = out.join('|');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "true|number|true|true|true|0|0|0|no throw|number|true|mark|measure|0|0|0|true",
        "the timing, the origin, a rising now, empty entries, inert marks that still return entries"
    );
}

/// `performance.now()` is coarsened to 100 µs steps, as browsers clamp theirs against
/// fingerprinting, and never goes backwards: every read is a whole number of 100 µs steps.
#[test]
fn performance_now_reads_in_hundred_microsecond_steps() {
    let (doc, errs) = run(
        r#"<!doctype html><title>perf</title><body><p id=out></p><script>
          var bad = '';
          var last = 0;
          for (var i = 0; i < 500; i++) {
            var t = performance.now();
            if (t < last) bad = 'backwards';
            var steps = t * 10;
            if (Math.abs(steps - Math.round(steps)) > 1e-9) bad = 'resolution ' + t;
            last = t;
          }
          document.getElementById('out').textContent = bad || 'coarse';
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "coarse");
}
