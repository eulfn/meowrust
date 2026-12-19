//! `<script type="module">`: most sites built since 2020 ship as JavaScript modules, and a page whose
//! scripts were all modules did nothing at all. A module runs deferred, in its own strict scope, and
//! its imports load from the page's own origin. Window-free, against a loopback server.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::start;

/// Serves each path in `files` as JavaScript, and a 404 for anything else.
fn serve(files: &[(&str, &str)]) -> String {
    let files: HashMap<String, String> = files
        .iter()
        .map(|(p, b)| ((*p).to_owned(), (*b).to_owned()))
        .collect();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&raw);
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let response = match files.get(&path) {
                Some(body) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned(),
            };
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

/// Run a page at `url` and return what its scripts wrote into `#o`, and the errors the run logged.
fn run(html: &str, url: &str) -> (String, Vec<String>) {
    let html = format!(
        "<p id=o></p><script>function L(s) {{ var o = document.getElementById('o'); o.textContent += (o.textContent ? ',' : '') + s; }}</script>{html}"
    );
    let mut doc: BaseDocument = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (_js, errors) = start(&mut doc, Some(url));
    let n = doc.get_element_by_id("o").unwrap();
    (doc.get_node(n).unwrap().text_content(), errors)
}

#[test]
fn a_module_runs_after_the_parser_scripts_in_document_order() {
    let base = serve(&[("/m.js", "L('external module');")]);
    let (got, errors) = run(
        r#"<script type="module">L('inline module');</script>
           <script>L('classic');</script>
           <script type="module" src="/m.js"></script>
           <script defer src="/missing-is-fine.js"></script>
           <script>L('classic 2');</script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(
        got, "classic,classic 2,inline module,external module",
        "{errors:?}"
    );
}

#[test]
fn imports_load_relative_to_the_importing_module() {
    let base = serve(&[
        (
            "/app/main.js",
            "import { twice } from './lib/math.js'; import name from '/shared/name.js'; L(name + ':' + twice(21));",
        ),
        (
            "/app/lib/math.js",
            "import { one } from '../one.js'; export const twice = (n) => n * 2 * one;",
        ),
        ("/app/one.js", "export const one = 1;"),
        ("/shared/name.js", "export default 'answer';"),
    ]);
    let (got, errors) = run(
        r#"<script type="module" src="/app/main.js"></script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "answer:42", "{errors:?}");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_module_is_strict_and_keeps_its_own_scope() {
    let base = serve(&[("/a.js", "export const shared = {};")]);
    let (got, errors) = run(
        r#"<script type="module">
             import { shared } from '/a.js';
             var hidden = 1;
             shared.n = (shared.n || 0) + 1;
             L(typeof this + ':' + (typeof window.hidden) + ':' + shared.n);
             let threw = false;
             try { undeclared = 1; } catch (e) { threw = e instanceof ReferenceError; }
             L('strict:' + threw);
           </script>
           <script type="module">import { shared } from '/a.js'; shared.n++; L('once:' + shared.n);</script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(
        got, "undefined:undefined:1,strict:true,once:2",
        "{errors:?}"
    );
}

#[test]
fn a_nomodule_script_does_not_run() {
    let (got, _errors) = run(
        r#"<script nomodule>L('legacy');</script><script type="module">L('modern');</script>"#,
        "http://127.0.0.1/page.html",
    );
    assert_eq!(got, "modern");
}

#[test]
fn top_level_await_and_dynamic_import() {
    let base = serve(&[("/late.js", "export const value = 'late';")]);
    let (got, errors) = run(
        r#"<script>import('/late.js').then(m => L('dynamic:' + m.value));</script>
           <script type="module">await Promise.resolve(); L('after await');</script>"#,
        &format!("{base}/page.html"),
    );
    let mut parts: Vec<&str> = got.split(',').collect();
    parts.sort_unstable();
    assert_eq!(parts, ["after await", "dynamic:late"], "{errors:?}");
}

#[test]
fn a_failed_or_cross_origin_import_stops_that_module_only() {
    let base = serve(&[
        ("/bad.js", "import './nowhere.js'; L('bad ran');"),
        (
            "/away.js",
            "import 'http://other.test/x.js'; L('away ran');",
        ),
    ]);
    let (got, errors) = run(
        r#"<script type="module" src="/bad.js"></script>
           <script type="module" src="/away.js"></script>
           <script type="module">L('still here');</script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "still here");
    let all = errors.join("\n");
    assert!(all.contains("nowhere.js"), "{all}");
    assert!(all.contains("other.test"), "{all}");
}

#[test]
fn a_module_the_page_adds_runs_as_a_module() {
    let base = serve(&[
        ("/added.js", "import { v } from './v.js'; L('added:' + v);"),
        ("/v.js", "export const v = 7;"),
    ]);
    let (got, errors) = run(
        r#"<script>
             var s = document.createElement('script');
             s.type = 'module';
             s.textContent = "import { v } from '/v.js'; L('inline added:' + v);";
             document.body.appendChild(s);
           </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "inline added:7", "{errors:?}");
}

#[test]
fn a_module_script_from_another_origin_is_refused_before_any_fetch() {
    let base = serve(&[("/own.js", "L('own ran');")]);
    let (got, errors) = run(
        r#"<script type="module" src="http://other.test/m.js"></script>
           <script type="module" src="/own.js"></script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "own ran", "{errors:?}");
    let all = errors.join("\n");
    assert!(all.contains("cross-origin modules are not loaded"), "{all}");
}
