//! `indexedDB` on disk (D378): a site's databases are saved in its own file under the storage
//! directory and read back by the next page of that site, never by another site's; a site past its
//! quota gets a `QuotaExceededError` and nothing past it is kept.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

mod common;

use common::TmpDir;

fn storage(tag: &str) -> TmpDir {
    let dir = TmpDir::new(&format!("meow-js-idb-{tag}"));
    meow_js::set_storage_dir(Some(dir.to_path_buf()));
    dir
}

fn page(url: &str, script: &str) -> (BaseDocument, Js) {
    let html = format!(
        r#"<p id="o">waiting</p><script>
          function out(t) {{ document.getElementById("o").textContent = String(t); }}
          function p(r) {{ return new Promise(function (res, rej) {{ r.onsuccess = function () {{ res(r.result); }}; r.onerror = function () {{ rej(r.error); }}; }}); }}
          function db(name) {{
            var r = indexedDB.open(name, 1);
            r.onupgradeneeded = function () {{ r.result.createObjectStore("kv"); }};
            return p(r);
          }}
          try {{ {script} }} catch (e) {{ out("threw " + e.name + ": " + e.message); }}
        </script>"#
    );
    let mut doc = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(url));
    assert!(errors.is_empty(), "{errors:?}");
    (doc, js.expect("engine"))
}

/// Runs `script` on a page at `url` until `#o` changes, then drops the page (which saves its storage).
fn run(url: &str, script: &str) -> String {
    let (mut doc, js) = page(url, script);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let node = doc.get_element_by_id("o").expect("output");
        let got = doc.get_node(node).unwrap().text_content();
        if got != "waiting" || Instant::now() > deadline {
            drop(js);
            return got;
        }
        js.enter(&mut doc, |_| js.tick(Instant::now()));
        thread::sleep(Duration::from_millis(1));
    }
}

const WRITE: &str = r#"
  db("app").then(function (d) {
    var tx = d.transaction("kv", "readwrite");
    var s = tx.objectStore("kv");
    s.put({ when: new Date(1000), tags: new Map([["a", 1]]), set: new Set([2]), bytes: new Uint8Array([1, 2, 3]), nested: [1, "two", { three: 3 }], nothing: undefined, nan: NaN }, "rec");
    s.put("plain", 7);
    tx.oncomplete = function () { out("saved"); };
  });
"#;

const READ: &str = r#"
  indexedDB.databases().then(function (list) {
    if (!list.length) { out("none"); return; }
    return db("app").then(function (d) {
      var s = d.transaction("kv").objectStore("kv");
      return Promise.all([p(s.get("rec")), p(s.get(7)), p(s.getAllKeys())]).then(function (v) {
        var r = v[0];
        out([list[0].name + "@" + list[0].version, r.when instanceof Date && r.when.getTime(), r.tags.get("a"), r.set.has(2),
          r.bytes instanceof Uint8Array && Array.from(r.bytes).join("."), JSON.stringify(r.nested), "nothing" in r && r.nothing === undefined,
          Number.isNaN(r.nan), v[1], JSON.stringify(v[2])].join(" | "));
      });
    });
  });
"#;

/// What [`READ`] answers after [`WRITE`].
const SAVED: &str =
    r#"app@1 | 1000 | 1 | true | 1.2.3 | [1,"two",{"three":3}] | true | true | plain | [7,"rec"]"#;

/// The one database file under `dir`.
fn idb_file(dir: &Path) -> PathBuf {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir.join("indexeddb"))
        .expect("indexeddb dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    entries.into_iter().next().unwrap()
}

/// Where the bytes a page could not read are kept.
fn kept(file: &Path) -> PathBuf {
    let mut name = file.file_name().expect("file name").to_os_string();
    name.push(".bad");
    file.with_file_name(name)
}

#[test]
fn a_sites_databases_survive_to_its_next_page() {
    let _dir = storage("survive");
    assert_eq!(run("http://a.test/one.html", WRITE), "saved");
    assert_eq!(
        run("http://a.test/two.html", READ),
        r#"app@1 | 1000 | 1 | true | 1.2.3 | [1,"two",{"three":3}] | true | true | plain | [7,"rec"]"#
    );
}

#[test]
fn another_site_never_sees_them() {
    let _dir = storage("other");
    assert_eq!(run("http://a.test/one.html", WRITE), "saved");
    assert_eq!(run("http://b.test/one.html", READ), "none");
}

#[test]
fn a_deleted_database_stays_deleted() {
    let _dir = storage("delete");
    assert_eq!(run("http://a.test/one.html", WRITE), "saved");
    assert_eq!(
        run(
            "http://a.test/two.html",
            r#"indexedDB.deleteDatabase("app").onsuccess = function () { out("gone"); };"#
        ),
        "gone"
    );
    assert_eq!(run("http://a.test/three.html", READ), "none");
}

#[test]
fn a_write_past_the_sites_quota_is_refused_and_not_kept() {
    let _dir = storage("quota");
    let got = run(
        "http://a.test/one.html",
        r#"
          db("app").then(function (d) {
            var tx = d.transaction("kv", "readwrite");
            tx.objectStore("kv").put("x".repeat(17 * 1024 * 1024), "big");
            tx.oncomplete = function () { out("committed"); };
            tx.onabort = function () { out("aborted " + (tx.error && tx.error.name)); };
          });
        "#,
    );
    assert_eq!(got, "aborted QuotaExceededError");
    assert_eq!(
        run(
            "http://a.test/two.html",
            r#"db("app").then(function (d) { p(d.transaction("kv").objectStore("kv").count()).then(out); });"#
        ),
        "0"
    );
}

#[test]
fn a_damaged_file_is_kept_beside_the_one_the_page_saves_next() {
    let dir = storage("damaged");
    assert_eq!(run("http://a.test/one.html", WRITE), "saved");
    let file = idb_file(&dir);
    let origin = std::fs::read_to_string(&file)
        .unwrap()
        .split_once('\n')
        .unwrap()
        .0
        .to_owned();
    let damaged = format!("{origin}\n{{ not json");
    std::fs::write(&file, &damaged).unwrap();

    assert_eq!(run("http://a.test/two.html", READ), "none");
    assert_eq!(run("http://a.test/three.html", WRITE), "saved");

    assert_eq!(
        std::fs::read_to_string(kept(&file)).unwrap(),
        damaged,
        "the bytes the page could not read were not kept"
    );
    assert_eq!(run("http://a.test/four.html", READ), SAVED);
}

/// A file that is there but cannot be read as this site's text reads as no databases; the next save must
/// keep it all the same.
#[test]
fn a_file_that_cannot_be_read_as_the_sites_text_is_kept() {
    for damaged in [
        &b"http://a.test\n{\"v\":1,\"dbs\":[\xff"[..],
        b"http://a.tes\n{\"v\":1,\"dbs\":[]}",
    ] {
        let dir = storage("unreadable");
        assert_eq!(run("http://a.test/one.html", WRITE), "saved");
        let file = idb_file(&dir);
        std::fs::write(&file, damaged).unwrap();

        assert_eq!(run("http://a.test/two.html", WRITE), "saved");

        assert_eq!(
            std::fs::read(kept(&file)).unwrap_or_default(),
            damaged,
            "the file the page could not read was not kept"
        );
        assert_eq!(run("http://a.test/three.html", READ), SAVED);
    }
}

#[test]
fn a_clean_file_is_never_copied() {
    let dir = storage("clean");
    assert_eq!(run("http://a.test/one.html", WRITE), "saved");
    assert_eq!(run("http://a.test/two.html", READ), SAVED);
    assert_eq!(run("http://a.test/three.html", WRITE), "saved");
    assert!(
        !kept(&idb_file(&dir)).exists(),
        "a file that parsed was copied aside"
    );
}

#[test]
fn a_second_save_does_not_keep_the_damaged_bytes_twice() {
    let dir = storage("damaged-twice");
    assert_eq!(run("http://a.test/one.html", WRITE), "saved");
    let file = idb_file(&dir);
    let origin = std::fs::read_to_string(&file)
        .unwrap()
        .split_once('\n')
        .unwrap()
        .0
        .to_owned();
    let damaged = format!("{origin}\n{{ not json");
    std::fs::write(&file, &damaged).unwrap();

    assert_eq!(run("http://a.test/two.html", WRITE), "saved");
    assert_eq!(run("http://a.test/three.html", WRITE), "saved");
    assert_eq!(
        std::fs::read_to_string(kept(&file)).unwrap(),
        damaged,
        "the kept bytes were replaced by a later save"
    );
    let copies = std::fs::read_dir(dir.join("indexeddb"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.path().extension().is_some_and(|x| x == "bad"))
        })
        .count();
    assert_eq!(copies, 1);
}

/// A file whose body parses as JSON but has the wrong shape is still a file the page could not
/// read: it is kept as `<file>.bad` before the next save replaces it.
#[test]
fn a_wrong_shape_file_is_kept_before_the_next_save() {
    let dir = storage("wrong-shape");
    assert_eq!(run("http://a.test/one.html", WRITE), "saved");
    let file = idb_file(&dir);
    let origin = std::fs::read_to_string(&file)
        .unwrap()
        .split_once('\n')
        .unwrap()
        .0
        .to_owned();
    let damaged = format!("{origin}\n{{\"dbs\":[{{\"stores\":1}}]}}");
    std::fs::write(&file, &damaged).unwrap();

    assert_eq!(run("http://a.test/two.html", WRITE), "saved");
    assert_eq!(
        std::fs::read_to_string(kept(&file)).unwrap(),
        damaged,
        "the bytes the page could not read were not kept"
    );
    assert_eq!(run("http://a.test/three.html", READ), SAVED);
}
