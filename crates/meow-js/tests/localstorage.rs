//! M6 storage: `window.localStorage` (one JSON file per origin, on disk) and `window.sessionStorage`
//! (this document only). Each test runs in its own thread with its own storage directory, so no test
//! sees another's files or the real data directory.

use std::path::Path;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

mod common;

use common::TmpDir;

/// A document over `html` with `url` as its address, scripts not run yet.
fn page(url: &str, html: &str) -> BaseDocument {
    HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner()
}

/// Run `html`'s scripts with `url` as the document URL (which is what decides the origin).
fn run(url: &str, html: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = page(url, html);
    let errs = meow_js::run_document_scripts(&mut doc, Some(url));
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// A storage directory of this test's own (the override is per thread).
fn storage(tag: &str) -> TmpDir {
    let dir = TmpDir::new(&format!("meow-js-storage-{tag}"));
    meow_js::set_storage_dir(Some(dir.to_path_buf()));
    dir
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The items JSON of the one storage file in `dir`; its first line is the origin it belongs to (S13).
fn only_file(dir: &Path) -> String {
    let names = files(dir);
    assert_eq!(names.len(), 1, "{names:?}");
    let text = std::fs::read_to_string(dir.join(&names[0])).unwrap();
    text.split_once('\n')
        .map_or_else(String::new, |(_, items)| items.to_owned())
}

#[test]
fn a_tick_flushes_batched_writes_between_parser_scripts() {
    let dir = storage("slices");
    let url = "https://a.example/";
    let mut doc = page(
        url,
        "<script>localStorage.setItem('k', 'first'); localStorage.setItem('k', 'second');</script>\
         <script>localStorage.clear();</script>",
    );
    let mut js = meow_js::prepare(
        &doc,
        Some(url),
        None,
        Default::default(),
        "",
        "UTF-8",
        "text/html",
        "",
    )
    .unwrap();
    js.begin_scripts(&mut doc);
    let (done, errors) = js.run_script_slice(&mut doc, Duration::ZERO);
    assert!(!done && errors.is_empty(), "{errors:?}");
    assert_eq!(only_file(&dir), r#"{"k":"first"}"#);
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_secs(2))
    });
    assert_eq!(only_file(&dir), r#"{"k":"second"}"#);
}

#[test]
fn local_storage_persists_per_origin_across_documents() {
    let dir = storage("persist");
    let (doc, errs) = run(
        "https://a.example/one.html",
        r#"<title>t</title><p id=o></p><script>
          localStorage.setItem('k', 'v');
          localStorage.setItem('n', '2');
          document.getElementById('o').textContent =
            localStorage.getItem('k') + '/' + localStorage.length + '/' + localStorage.key(1) + '/' + localStorage.getItem('nope');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "v/2/n/null");
    assert_eq!(files(&dir).len(), 1, "one file per origin");

    // A later visit to the same origin sees the entries; removeItem and setItem persist.
    let (doc, errs) = run(
        "https://a.example/two.html",
        r#"<p id=o></p><script>
          var seen = localStorage.getItem('k') + '/' + localStorage.getItem('n');
          localStorage.removeItem('n');
          localStorage.setItem('x', 'y');
          document.getElementById('o').textContent =
            seen + '|' + localStorage.length + '/' + (localStorage.getItem('n') === null);
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "v/2|2/true");
    let json = only_file(&dir);
    assert!(json.contains(r#""k":"v""#), "{json}");
    assert!(json.contains(r#""x":"y""#), "{json}");
    assert!(!json.contains(r#""n""#), "{json}");

    // clear() empties it for good.
    let (doc, errs) = run(
        "https://a.example/three.html",
        r#"<p id=o></p><script>
          localStorage.clear();
          document.getElementById('o').textContent =
            localStorage.length + '/' + (localStorage.getItem('k') === null) + '/' + (localStorage.key(0) === null);
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "0/true/true");
    assert_eq!(only_file(&dir), "{}");
}

#[test]
fn two_origins_do_not_see_each_other() {
    let dir = storage("origins");
    let (doc, errs) = run(
        "https://a.example/",
        r#"<title>t</title><p id=o></p><script>
          localStorage.setItem('who', 'a');
          document.getElementById('o').textContent = String(localStorage.length);
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "1");

    // Another host is another origin: it sees nothing and writes its own file.
    let (doc, errs) = run(
        "https://b.example/",
        r#"<p id=o></p><script>
          var before = localStorage.getItem('who') === null ? 'empty' : 'leak';
          localStorage.setItem('who', 'b');
          document.getElementById('o').textContent = before + '/' + localStorage.length;
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "empty/1");
    assert_eq!(files(&dir).len(), 2, "one file per origin");

    // Back on the first origin: still its own single entry.
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id=o></p><script>
          document.getElementById('o').textContent = localStorage.getItem('who') + '/' + localStorage.length;
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "a/1");

    // The scheme is part of the origin, so http:// on the same host is a third origin.
    let (doc, errs) = run(
        "http://a.example/",
        r#"<p id=o></p><script>
          document.getElementById('o').textContent = localStorage.getItem('who') === null ? 'empty' : 'leak';
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "empty");
}

#[test]
fn session_storage_is_per_document_and_never_on_disk() {
    let dir = storage("session");
    let (doc, errs) = run(
        "https://a.example/",
        r#"<title>t</title><p id=o></p><script>
          sessionStorage.setItem('s', '1');
          localStorage.setItem('l', 'x');
          document.getElementById('o').textContent = sessionStorage.getItem('s') + '/' + sessionStorage.length;
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "1/1");

    // A new document (a new tab) starts with an empty sessionStorage; only localStorage wrote a file.
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id=o></p><script>
          document.getElementById('o').textContent = sessionStorage.length + '/' + localStorage.getItem('l');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "0/x");
    assert_eq!(files(&dir).len(), 1);
}

#[test]
fn a_fifth_mib_of_one_origin_throws_a_quota_exceeded_error() {
    let dir = storage("quota");
    let (doc, errs) = run(
        "https://a.example/",
        r#"<title>t</title><p id=o></p><script>
          localStorage.setItem('keep', 'small');
          var name = 'none';
          try { localStorage.setItem('big', 'x'.repeat(5 * 1024 * 1024)); }
          catch (e) { name = e.name + ':' + (e instanceof Error); }
          document.getElementById('o').textContent = name + '/' + localStorage.length + '/' + localStorage.getItem('keep');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "QuotaExceededError:true/1/small");
    // The refused entry was rolled back: it is not in memory and not in the file.
    let json = only_file(&dir);
    assert!(!json.contains("big"), "{json}");
    assert!(json.contains(r#""keep":"small""#), "{json}");
}

#[test]
fn each_file_page_is_its_own_origin() {
    let dir = storage("file");
    let (doc, errs) = run(
        "file:///tmp/a/page.html",
        r#"<title>t</title><p id=o></p><script>
          localStorage.setItem('f', 'from-a');
          document.getElementById('o').textContent = String(localStorage.length);
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "1");

    let (doc, errs) = run(
        "file:///home/other/elsewhere.html",
        r#"<p id=o></p><script>
          document.getElementById('o').textContent = String(localStorage.getItem('f'));
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "o"),
        "null",
        "another file does not see page a's items"
    );

    // The same file again, with a query and a fragment, is still page a.
    let (doc, errs) = run(
        "file:///tmp/a/page.html?x=1#top",
        r#"<p id=o></p><script>
          localStorage.setItem('g', 'more');
          document.getElementById('o').textContent = String(localStorage.getItem('f'));
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "from-a");
    assert_eq!(
        files(&dir).len(),
        1,
        "page a's file, and nothing from the other page"
    );
}

#[test]
fn a_thousand_set_items_write_the_file_at_most_twice() {
    let dir = storage("batch");
    let before = meow_js::write_atomic_calls();
    let (_doc, errs) = run(
        "https://a.example/",
        r#"<script>
          for (let i = 0; i < 1000; i++) localStorage.setItem('k' + i, 'v' + i);
        </script>"#,
    );
    let writes = meow_js::write_atomic_calls() - before;
    assert!(errs.is_empty(), "{errs:?}");
    assert!(
        writes <= 2,
        "1,000 setItem calls wrote the file {writes} times"
    );
    let json = only_file(&dir);
    assert!(json.contains(r#""k999":"v999""#), "{json}");
}

#[test]
fn two_tabs_cannot_merge_past_the_origin_quota() {
    let dir = storage("two-tabs-quota");
    let url = "https://a.example/";
    let html_a = r#"<script>
      localStorage.setItem('a0', 'x');
      localStorage.setItem('a', 'x'.repeat(3 << 20));
    </script>"#;
    let html_b = r#"<script>
      localStorage.setItem('b', 'y'.repeat(3 << 20));
    </script>"#;
    let mut doc_a = page(url, html_a);
    let (js_a, errs_a) = meow_js::start(&mut doc_a, Some(url));
    assert!(errs_a.is_empty(), "{errs_a:?}");
    let js_a = js_a.expect("engine a");
    let mut doc_b = page(url, html_b);
    let (js_b, errs_b) = meow_js::start(&mut doc_b, Some(url));
    assert!(errs_b.is_empty(), "{errs_b:?}");
    drop(js_b.expect("engine b"));
    drop(js_a);

    let json = only_file(&dir);
    assert!(
        json.len() <= meow_js::STORAGE_QUOTA + 4096,
        "two tabs merged the file to {} bytes, past the {} byte quota",
        json.len(),
        meow_js::STORAGE_QUOTA
    );
}

#[test]
fn clear_then_set_in_one_batch_keeps_the_new_value() {
    let dir = storage("clear-then-set");
    let (_, errs) = run(
        "https://a.example/",
        r#"<script>
          localStorage.setItem('a', '1');
          localStorage.clear();
          localStorage.setItem('k', 'v');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    let json = only_file(&dir);
    assert!(json.contains("\"k\":\"v\""), "{json}");
    assert!(!json.contains("\"a\""), "{json}");
}

/// The review's blocker: one flush lays the batch's last write per key over the file in one pass. It
/// used to re-copy and re-serialise the whole store once per setItem, so 20 000 writes of one key
/// next to a 1 MiB value froze the window for minutes when the drop flushed the batch.
#[test]
fn many_writes_of_one_key_merge_in_one_pass() {
    let dir = storage("one-pass");
    let t = Instant::now();
    let (_, errs) = run(
        "https://a.example/",
        r#"<script>
          localStorage.setItem('big','x'.repeat(1<<20));
          localStorage.setItem('k','0');
          for (let i = 0; i < 20000; i++) localStorage.setItem('k', String(i));
        </script>"#,
    );
    let took = t.elapsed();
    assert!(errs.is_empty(), "{errs:?}");
    let saved = only_file(&dir);
    assert!(
        saved.contains("\"k\":\"19999\""),
        "the last write of the key did not win"
    );
    assert!(took < Duration::from_secs(5), "the batch took {took:?}");
}

#[test]
fn a_key_named_proto_is_saved_and_read_back() {
    // P2-15: a plain `{}` snapshot assigns `__proto__` to the prototype instead of an own key, so
    // that item silently disappears from the file on the next save.
    let dir = storage("proto-key");
    let (_, errs) = run(
        "https://proto.test/",
        "<script>localStorage.setItem('__proto__', 'kept'); localStorage.setItem('other', 'v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let saved = only_file(&dir);
    assert!(saved.contains("\"__proto__\":\"kept\""), "{saved}");

    let (doc, errs) = run(
        "https://proto.test/",
        "<p id=o></p><script>\
         document.getElementById('o').textContent = String(localStorage.getItem('__proto__'));\
         </script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "kept");
}
