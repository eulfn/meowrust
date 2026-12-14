//! `console.time`/`timeEnd`/`timeLog`, `count`/`countReset` and `assert`: the standard self-measurement
//! calls a page makes. The test records what they hand `console.log`/`warn`, i.e. the messages that
//! would travel the page's `meow-js console:` line.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const URL: &str = "http://example.com/dir/";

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

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().expect("title").text_content()
}

#[test]
fn console_timers_counters_and_asserts_report_through_the_console_line() {
    let (doc, errs) = run(r#"<!doctype html><title>console</title><body><script>
          var log = [], warn = [];
          console.log = function () { log.push(Array.prototype.join.call(arguments, ' ')); };
          console.error = function () { log.push(Array.prototype.join.call(arguments, ' ')); };
          console.warn = function () { warn.push(Array.prototype.join.call(arguments, ' ')); };
          console.time('t');
          console.count();
          console.count();
          var enumerable = Object.keys(console).indexOf('time');
          console.timeEnd('t');
          console.countReset();
          console.count();
          console.timeEnd('x');
          console.assert(false, 'm');
          console.assert(true);
          var recorded = 'log=' + log.join(';') + '|warn=' + warn.join(';') +
            '|hidden=' + (enumerable < 0 && typeof console.time === 'function');
          // A hostile page cannot grow the console's tables without bound: the oldest labels drop.
          for (var i = 0; i < 1200; i++) console.time('t' + i);
          var before = warn.length;
          console.timeEnd('t0');
          var dropped = warn.length === before + 1;
          console.timeEnd('t1199');
          var kept = log[log.length - 1].indexOf('t1199: ') === 0;
          document.title = recorded + '|flood=' + (dropped && kept);
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    let title = title(&doc);
    let (log, rest) = title
        .split_once("|warn=")
        .expect("log and warn in the title");
    let (warn, rest) = rest
        .split_once("|hidden=")
        .expect("warn and hidden in the title");
    let (hidden, flood) = rest.split_once("|flood=").expect("hidden and flood");
    let log = log.strip_prefix("log=").expect("log prefix");
    let lines: Vec<&str> = log.split(';').collect();
    assert_eq!(lines.len(), 5, "{title}");
    assert_eq!(lines[0], "default: 1");
    assert_eq!(lines[1], "default: 2");
    assert!(
        lines[2].starts_with("t: ") && lines[2].ends_with(" ms"),
        "{title}"
    );
    let ms = lines[2]
        .trim_start_matches("t: ")
        .trim_end_matches(" ms")
        .parse::<f64>()
        .unwrap_or_else(|_| panic!("timeEnd did not print a number: {title}"));
    assert!(ms >= 0.0, "{title}");
    assert_eq!(lines[3], "default: 1", "{title}");
    assert_eq!(lines[4], "Assertion failed: m", "{title}");
    assert_eq!(warn, "timer 'x' does not exist", "{title}");
    assert_eq!(hidden, "true", "{title}");
    assert_eq!(flood, "true", "{title}");
}
