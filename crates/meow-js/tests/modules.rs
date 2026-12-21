//! `<script type="module">`: most sites built since 2020 ship as JavaScript modules, and a page whose
//! scripts were all modules did nothing at all. A module runs deferred, in its own strict scope; its
//! imports load from the page's own origin, and a module on another origin only when that origin's
//! answer allows the page. Window-free, against loopback servers.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{start, with_script_budget};

/// Serves each path in `files` as JavaScript, and a 404 for anything else, with `headers` on every
/// answer, and counts the requests it takes.
fn serve_with(files: &[(&str, &str)], headers: &str) -> (String, Arc<AtomicUsize>) {
    let files: HashMap<String, String> = files
        .iter()
        .map(|(p, b)| ((*p).to_owned(), (*b).to_owned()))
        .collect();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&hits);
    let headers = headers.to_owned();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            counted.fetch_add(1, Ordering::Relaxed);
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
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
                    body.len()
                ),
                None => format!(
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n{headers}Connection: close\r\n\r\n"
                ),
            };
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, hits)
}

/// [`serve_with`] without an extra header.
fn serve(files: &[(&str, &str)]) -> String {
    serve_with(files, "").0
}

/// Serves every path with a 404 carrying `body` as JavaScript, with `headers` on the answer.
fn serve_404(body: &str, headers: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 404 Not Found\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
        body.len()
    );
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
fn import_maps_resolve_exact_prefix_and_scoped_specifiers() {
    let base = serve(&[
        ("/app.js", "export default 'app';"),
        ("/lib/util.js", "export default 'util';"),
        ("/specific/util.js", "export default 'specific';"),
        ("/scoped.js", "export default 'scoped';"),
        ("/area/main.js", "import v from 'app'; L(v);"),
    ]);
    let (got, errors) = run(
        r#"<script type="importmap">{
             "imports": {"app": "/app.js", "lib/": "/lib/", "lib/deep/": "/specific/"},
             "scopes": {"/area/": {"app": "/scoped.js"}}
           }</script>
           <script type="module">
             import app from 'app'; import util from 'lib/util.js';
             import deep from 'lib/deep/util.js'; L(app + ':' + util + ':' + deep);
           </script>
           <script type="module" src="/area/main.js"></script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "app:util:specific,scoped", "{errors:?}");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn import_maps_are_inline_and_only_the_first_before_modules_counts() {
    let base = serve(&[("/app.js", "export default 'first';")]);
    let page = format!("{base}/page.html");
    let (got, errors) = run(
        r#"<script type="importmap">{"imports":{"app":"/app.js"}}</script>
           <script type="importmap">{"imports":{"app":"/wrong.js"}}</script>
           <script type="module">import app from 'app'; L(app);</script>"#,
        &page,
    );
    assert_eq!(got, "first", "{errors:?}");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("import map"), "{errors:?}");

    let (got, errors) = run(
        r#"<script type="module">L('started');</script>
           <script type="importmap">{"imports":{"app":"/app.js"}}</script>
           <script type="module">import 'app'; L('unexpected');</script>"#,
        &page,
    );
    assert_eq!(got, "started", "{errors:?}");
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(
        errors
            .iter()
            .any(|line| line.contains("import map ignored")),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|line| line.contains(
            "the bare specifier 'app' needs an import map, which this build does not read"
        )),
        "{errors:?}"
    );

    for map in [
        r#"<script type="importmap">{</script>"#,
        r#"<script type="importmap" src="/app.js">{}</script>"#,
    ] {
        let (got, errors) = run(
            &format!("{map}<script type=module>L('ok');</script>"),
            &page,
        );
        assert_eq!(got, "ok", "{errors:?}");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("import map"), "{errors:?}");
    }
}

#[test]
fn mapped_imports_go_through_the_same_origin_and_script_policy_checks() {
    let base = serve(&[
        ("/ok/app.js", "export default 'ok';"),
        ("/blocked.js", "export default 'blocked';"),
    ]);
    let other = serve(&[("/away.js", "L('unexpected');")]);
    let page = format!("{base}/page.html");
    let (got, errors) = run(
        &format!(
            r#"<script type="importmap">{{"imports":{{"away":"{other}/away.js"}}}}</script>
               <script type="module">import 'away';</script>"#
        ),
        &page,
    );
    assert!(got.is_empty(), "{got}");
    assert!(errors.join("\n").contains(&other), "{errors:?}");

    let html = r#"<script type="importmap">{"imports":{"app":"/ok/app.js","blocked":"/blocked.js"}}</script>
        <script type="module" nonce="R">
            import('app').then(m => L(m.default), () => L('app refused'));
            import('blocked').then(m => L(m.default), () => L('blocked refused'));
        </script>"#;
    assert_eq!(
        run_with_policy(
            html,
            &page,
            &format!("script-src 'unsafe-inline' {base}/ok/")
        ),
        "blocked refused,ok"
    );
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

/// A module on another origin runs when that origin's answer allows this page, whether the page's own
/// module imports it or the element names it as its `src`, and its export reads.
#[test]
fn a_cross_origin_module_runs_on_an_answer_that_allows_the_page() {
    let (other, _) = serve_with(
        &[
            ("/mod.js", "export const v = 'remote';"),
            ("/root.js", "L('root ran');"),
        ],
        "Access-Control-Allow-Origin: *\r\n",
    );
    let own = format!("import {{ v }} from '{other}/mod.js'; L('import:' + v);");
    let base = serve(&[("/own.js", own.as_str())]);
    let (got, errors) = run(
        &format!(
            r#"<script type="module" src="{other}/root.js"></script>
               <script type="module" src="/own.js"></script>"#
        ),
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "root ran,import:remote", "{errors:?}");
    assert!(errors.is_empty(), "{errors:?}");
}

/// Without that answer the module does not run — neither a `src` nor an import — the page's own
/// module keeps running, and the failure names the origin that did not allow the page.
#[test]
fn a_cross_origin_module_without_the_answer_does_not_run_and_the_page_keeps_going() {
    let (other, _) = serve_with(
        &[
            ("/root.js", "L('root ran');"),
            ("/lib.js", "export const v = 'remote';"),
        ],
        "",
    );
    let own = format!("import {{ v }} from '{other}/lib.js'; L('import ran');");
    let base = serve(&[("/own.js", own.as_str())]);
    let (got, errors) = run(
        &format!(
            r#"<script type="module" src="{other}/root.js"></script>
               <script type="module" src="/own.js"></script>
               <script type="module">L('still here');</script>"#
        ),
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "still here", "{errors:?}");
    let all = errors.join("\n");
    assert!(
        all.contains(&other),
        "the failure does not name the origin that refused: {all}"
    );
}

/// A cross-origin module answer that allows the page still has to be a successful response: a 404
/// with `Access-Control-Allow-Origin: *` and a body is not run, and the failure names its URL.
#[test]
fn a_cross_origin_404_module_does_not_run_even_when_the_answer_allows_the_page() {
    let other = serve_404("L('ran');", "Access-Control-Allow-Origin: *\r\n");
    let base = serve(&[("/own.js", "L('still here');")]);
    let (got, errors) = run(
        &format!(
            r#"<script type="module" src="{other}/root.js"></script>
               <script type="module" src="/own.js"></script>"#
        ),
        &format!("{base}/page.html"),
    );
    assert_eq!(got, "still here", "{errors:?}");
    let all = errors.join("\n");
    assert!(
        all.contains(&format!("{other}/root.js")),
        "the failure does not name the URL: {all}"
    );
}

/// The page's `script-src` refuses a module on another origin before any request leaves: the second
/// server takes none, from a `src` or from an import.
#[test]
fn a_script_src_self_page_never_reaches_the_other_origin() {
    let (other, hits) = serve_with(
        &[
            ("/root.js", "L('root ran');"),
            ("/lib.js", "export const v = 'remote';"),
        ],
        "Access-Control-Allow-Origin: *\r\n",
    );
    let own = format!("import('{other}/lib.js').then(m => L(m.v), () => L('import refused'));");
    let base = serve(&[("/own.js", own.as_str())]);
    let got = run_with_policy(
        &format!(
            r#"<script type="module" src="{other}/root.js"></script>
               <script type="module" src="/own.js"></script>"#
        ),
        &format!("{base}/page.html"),
        "script-src 'self' 'unsafe-inline'",
    );
    assert_eq!(
        hits.load(Ordering::Relaxed),
        0,
        "a request reached the other origin"
    );
    assert_eq!(
        got, "import refused",
        "a module on another origin ran: {got}"
    );
}

/// A `file:` page reads only its own folder: a module from another origin is refused, and the server
/// takes no request.
#[test]
fn a_file_page_still_refuses_a_module_from_another_origin() {
    let (other, hits) = serve_with(
        &[("/lib.js", "export const v = 'remote';")],
        "Access-Control-Allow-Origin: *\r\n",
    );
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("meow-module-file-cors-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = url::Url::from_file_path(dir.join("page.html")).unwrap();
    let (got, errors) = run(
        &format!(
            r#"<script type="module">import('{other}/lib.js')
                 .then(m => L(m.v), e => L('remote refused: ' + e.message));</script>"#
        ),
        page.as_str(),
    );
    std::fs::remove_dir_all(&dir).ok();
    assert!(got.contains("remote refused"), "{got}");
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        hits.load(Ordering::Relaxed),
        0,
        "a request reached the other origin"
    );
}

/// A server whose `/hold.js` is taken and never answered (each connection on a thread of its own),
/// so a module load from it waits out the network timeout (30 s) unless something stops waiting.
fn serve_holding() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            thread::spawn(move || {
                let _held = stream;
                thread::sleep(Duration::from_secs(40));
            });
        }
    });
    base
}

/// A module the page's thread must wait for (one the prefetch missed, or an `import()`) is waited
/// for within the running script's budget, and that wait is the script's time: a server that never
/// answers cannot hold the window for the 30 s network timeout per import.
#[test]
fn a_dynamic_import_from_a_server_that_never_answers_is_held_to_the_script_budget() {
    let base = serve_holding();
    let started = std::time::Instant::now();
    let (_got, _errors) = run(
        r#"<script type="module">import('/hold.js').then(() => L('loaded'), () => L('failed'));</script>"#,
        &format!("{base}/page.html"),
    );
    let took = started.elapsed();
    assert!(
        took < Duration::from_secs(10),
        "the page's thread waited {took:?} on one import"
    );
}

/// The prefetch of a module graph's static imports runs before the page's scripts, on the page's
/// thread: it gives up at its deadline even while a fetch is still waiting, and the import it
/// missed is then held to the script budget, so the page's thread is not held for the network
/// timeout either.
#[test]
fn a_static_import_from_a_server_that_never_answers_does_not_hold_the_page() {
    let base = serve_holding();
    let started = std::time::Instant::now();
    let (_got, errors) = run(
        r#"<script type="module">import '/hold.js'; L('ran');</script>"#,
        &format!("{base}/page.html"),
    );
    let took = started.elapsed();
    assert!(
        took < Duration::from_secs(10),
        "the page's thread waited {took:?} on one static import"
    );
    assert!(
        !errors.is_empty(),
        "the import that never arrived was not reported"
    );
}

/// [`run`] under a `Content-Security-Policy`; the page's own helper script carries the nonce `R`.
fn run_with_policy(html: &str, url: &str, policy: &str) -> String {
    let html = format!(
        "<p id=o></p><script nonce=R>function L(s) {{ var o = document.getElementById('o'); o.textContent += (o.textContent ? ',' : '') + s; }}</script>{html}"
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
    let policy = meow_net::ScriptPolicy::parse(policy);
    let _ = meow_js::start_with_policy(&mut doc, Some(url), Some(&policy));
    let n = doc.get_element_by_id("o").unwrap();
    let mut parts: Vec<String> = doc
        .get_node(n)
        .unwrap()
        .text_content()
        .split(',')
        .map(str::to_owned)
        .collect();
    parts.sort_unstable();
    parts.join(",")
}

/// An import is a script fetch: a same-origin path the page's `script-src` leaves out is not
/// loaded, while a nonce or `'strict-dynamic'` on the policy admits what the page's admitted
/// module imports (CSP3: the module graph inherits the root's nonce).
#[test]
fn imports_are_held_to_the_pages_script_src() {
    let base = serve(&[
        ("/ok/a.js", "export const v = 'a';"),
        ("/no/b.js", "export const v = 'b';"),
    ]);
    let page = format!("{base}/page.html");
    let imports = r#"<script type="module" nonce="R">
        import('/ok/a.js').then(m => L(m.v), () => L('a refused'));
        import('/no/b.js').then(m => L(m.v), () => L('b refused'));
    </script>"#;
    assert_eq!(
        run_with_policy(
            imports,
            &page,
            &format!("script-src 'unsafe-inline' {base}/ok/")
        ),
        "a,b refused"
    );
    assert_eq!(
        run_with_policy(imports, &page, "script-src 'nonce-R'"),
        "a,b"
    );
    assert_eq!(
        run_with_policy(imports, &page, "script-src 'nonce-R' 'strict-dynamic'"),
        "a,b"
    );
}

/// A `file:` page imports modules from its own folder and below, not from anywhere on the disk.
#[test]
fn a_file_page_imports_only_from_its_own_folder() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("meow-module-folder-{}", std::process::id()));
    let inner = dir.join("site");
    std::fs::create_dir_all(inner.join("lib")).unwrap();
    std::fs::write(inner.join("lib/in.js"), "export const v = 'in';").unwrap();
    std::fs::write(dir.join("out.js"), "export const v = 'out';").unwrap();
    let page = url::Url::from_file_path(inner.join("page.html")).unwrap();
    let (got, _) = run(
        r#"<script type="module">
            import('./lib/in.js').then(m => L(m.v), () => L('in refused'));
            import('../out.js').then(m => L(m.v), () => L('out refused'));
        </script>"#,
        page.as_str(),
    );
    std::fs::remove_dir_all(&dir).ok();
    let mut parts: Vec<&str> = got.split(',').collect();
    parts.sort_unstable();
    assert_eq!(parts, ["in", "out refused"]);
}

/// A symlink inside the page's folder that points outside it is outside it: the folder check is made
/// on where the file really is, not on the name the page used.
#[cfg(unix)]
#[test]
fn a_file_page_cannot_import_through_a_symlink_out_of_its_folder() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("meow-module-symlink-{}", std::process::id()));
    let inner = dir.join("site");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(dir.join("secret.js"), "export const v = 'secret';").unwrap();
    std::fs::write(inner.join("ok.js"), "export const v = 'ok';").unwrap();
    std::os::unix::fs::symlink(dir.join("secret.js"), inner.join("link.js")).unwrap();
    let page = url::Url::from_file_path(inner.join("page.html")).unwrap();
    let (got, _) = run(
        r#"<script type="module">
            import('./link.js').then(m => L(m.v), e => L('link refused: ' + e.message));
            import('./ok.js').then(m => L(m.v), () => L('ok refused'));
        </script>"#,
        page.as_str(),
    );
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        !got.contains("secret"),
        "the symlink reached outside the folder: {got}"
    );
    assert!(got.contains("link refused"), "{got}");
    assert!(got.contains("outside the page's folder"), "{got}");
    assert!(got.split(',').any(|part| part == "ok"), "{got}");
}

/// A page at the disk's root has the root as its folder, and that folder is the whole disk: it may
/// import a file in `/` itself, never one in a folder under it.
#[test]
fn a_file_page_at_the_disk_root_imports_nothing_below_the_root() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("meow-module-root-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("deep.js"), "export const v = 'deep';").unwrap();
    let deep = url::Url::from_file_path(dir.join("deep.js")).unwrap();
    let (got, _) = run(
        &format!(
            r#"<script type="module">
            import('{deep}').then(m => L(m.v), e => L('deep refused: ' + e.message));
        </script>"#
        ),
        "file:///page.html",
    );
    std::fs::remove_dir_all(&dir).ok();
    assert!(got.starts_with("deep refused"), "{got}");
    assert!(got.contains("outside the page's folder"), "{got}");
}

/// A `../` import out of a `file:` page's folder says so, and does not call the file another origin.
#[test]
fn an_import_out_of_a_file_pages_folder_says_so() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("meow-module-message-{}", std::process::id()));
    let inner = dir.join("site");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(dir.join("out.js"), "export const v = 'out';").unwrap();
    let page = url::Url::from_file_path(inner.join("page.html")).unwrap();
    let (got, _) = run(
        r#"<script type="module">
            import('../out.js').then(m => L(m.v), e => L(e.message));
        </script>"#,
        page.as_str(),
    );
    std::fs::remove_dir_all(&dir).ok();
    assert!(got.contains("outside the page's folder"), "{got}");
    assert!(!got.contains("another origin"), "{got}");
}

/// The module caps are the page's: a page that has loaded its 512 modules refuses the next, and the
/// page built after it (a navigation in the same tab) starts with its own count at zero.
#[test]
fn a_new_page_gets_its_own_module_count() {
    let first = with_script_budget(Duration::from_secs(10), || {
        run(
            r#"<script type="module">let n = 0;
               for (let i = 0; i < 513; i++) {
                 try { await import('data:,export const v = ' + i); n++; }
                 catch (e) { L(n + ':' + String(e.message || e)); break; }
               }</script>"#,
            "http://example.test/one.html",
        )
    });
    assert!(
        first.0.starts_with("512:"),
        "the page loaded {:?} modules: {:?}",
        first.0,
        first.1
    );
    let second = with_script_budget(Duration::from_secs(10), || {
        run(
            r#"<script type="module">import('data:,export const v = 1')
                 .then(() => L('ok'), (e) => L('failed: ' + (e && e.message)));</script>"#,
            "http://example.test/two.html",
        )
    });
    assert_eq!(second.0, "ok", "{:?}", second.1);
}

/// A page whose `imports` holds exactly `entries` specifiers, `app` among them, and a module that
/// imports `app`.
fn import_map_page(entries: usize) -> String {
    let mut imports = String::new();
    for i in 0..entries.saturating_sub(1) {
        imports.push_str(&format!("\"k{i}\":\"/app.js\","));
    }
    imports.push_str("\"app\":\"/app.js\"");
    format!(
        "<script type=\"importmap\">{{\"imports\":{{{imports}}}}}</script>\
         <script type=module>import app from 'app'; L(app);</script>"
    )
}

/// An import map is bounded like every other page-controlled list: more than 1024 entries and the
/// whole map is ignored, so no page hands the resolver a map whose scan per specifier can hang it.
#[test]
fn an_import_map_over_1024_entries_is_ignored() {
    let base = serve(&[("/app.js", "export default 'first';")]);
    let (got, errors) = run(&import_map_page(1025), &format!("{base}/page.html"));
    assert!(got.is_empty(), "{got:?} {errors:?}");
    assert!(
        errors
            .iter()
            .any(|line| line.contains("import map ignored")),
        "{errors:?}"
    );
}

#[test]
fn an_import_map_of_1024_entries_is_accepted() {
    let base = serve(&[("/app.js", "export default 'first';")]);
    let (got, errors) = run(&import_map_page(1024), &format!("{base}/page.html"));
    assert_eq!(got, "first", "{errors:?}");
    assert!(errors.is_empty(), "{errors:?}");
}

/// A specifier of 13 000 bytes, as the `data:text/javascript,` URLs pages import are: longer than the
/// 256-byte buffer QuickJS builds an error message in, so the name in the error is shortened to a
/// prefix, an ellipsis and its byte count and the reason after it stays inside the cut.
#[test]
fn a_long_refused_specifier_shows_its_reason_inside_the_error_cut() {
    let prefix = "data:text/javascript,";
    let long = format!("{prefix}{}", "a".repeat(13_000 - prefix.len()));
    assert_eq!(long.len(), 13_000);
    let html = format!(
        r#"<script type="module" nonce="R">
            import({long:?}).then(() => L('loaded'), (e) => L(e.message));
        </script>"#
    );
    let got = run_with_policy(&html, "http://x.test/page.html", "script-src 'nonce-R'");
    assert!(
        got.contains("refused by the page's Content-Security-Policy"),
        "{got}"
    );
    let at = got.find("refused by the page's").unwrap_or(usize::MAX);
    assert!(at < 200, "the reason starts at byte {at}: {got:?}");
    assert!(got.len() <= 256, "bounded: {} bytes: {got:?}", got.len());
    assert!(got.contains("13000 bytes"), "names the byte count: {got:?}");
}

/// The loader's refusal (a `data:` module of a type that is not JavaScript) names a specifier
/// 13 000 bytes long the same way, so its reason stays inside QuickJS's error buffer.
#[test]
fn a_long_specifier_the_loader_refuses_shows_its_reason() {
    let prefix = "data:text/plain,";
    let long = format!("{prefix}{}", "a".repeat(13_000 - prefix.len()));
    let html = format!(
        r#"<script type="module">
            import({long:?}).then(() => L('loaded'), (e) => L(e.message));
        </script>"#
    );
    let (got, errors) = run(&html, "http://x.test/page.html");
    assert!(
        got.contains("a data: module is not JavaScript: text/plain"),
        "{got:?} {errors:?}"
    );
    let at = got.find("a data: module is not").unwrap_or(usize::MAX);
    assert!(at < 200, "the reason starts at byte {at}: {got:?}");
    assert!(got.len() <= 256, "bounded: {} bytes: {got:?}", got.len());
    assert!(got.contains("13000 bytes"), "names the byte count: {got:?}");
}

/// A refused specifier that fits is named in full: the shortening only touches a name past the
/// prefix bound.
#[test]
fn a_short_refused_specifier_keeps_its_full_url() {
    let (got, errors) = run(
        r#"<script type="module">
            import('data:text/plain,x').then(() => L('loaded'), (e) => L(e.message));
        </script>"#,
        "http://x.test/page.html",
    );
    assert!(
        got.contains("'data:text/plain,x'"),
        "the whole URL: {got:?} {errors:?}"
    );
    assert!(got.contains("is not JavaScript"), "{got:?}");
    let got = run_with_policy(
        r#"<script type="module" nonce="R">
            import('data:text/javascript,x').then(() => L('loaded'), (e) => L(e.message));
        </script>"#,
        "http://x.test/page.html",
        "script-src 'nonce-R'",
    );
    assert!(got.contains("'data:text/javascript,x'"), "{got:?}");
    assert!(got.contains("Content-Security-Policy"), "{got:?}");
}

/// `import.meta.url` is the module's own address, which bundles build their chunks' URLs from: a
/// module script's is its `src`, an import's its own URL, and an inline module's the document's.
#[test]
fn import_meta_url_is_the_modules_own_address() {
    let base = serve(&[
        (
            "/app/main.js",
            "import { there } from './lib/chunk.js'; L(import.meta.url); L(there);
             L(new URL('../style.css', import.meta.url).href);
             import('./lib/late.js').then((m) => L(m.late));",
        ),
        ("/app/lib/chunk.js", "export const there = import.meta.url;"),
        ("/app/lib/late.js", "export const late = import.meta.url;"),
    ]);
    let page = format!("{base}/dir/page.html");
    let (got, errors) = run(
        r#"<script type="module" src="/app/main.js"></script>
           <script type="module">L(import.meta.url)</script>
           <script type="module">L(import.meta.url)</script>"#,
        &page,
    );
    assert!(errors.is_empty(), "{errors:?}");
    let want = [
        format!("{base}/app/main.js"),
        format!("{base}/app/lib/chunk.js"),
        format!("{base}/style.css"),
        format!("{base}/app/lib/late.js"),
        page.clone(),
        page,
    ];
    assert_eq!(got.split(',').collect::<Vec<_>>(), want);
}
