//! `indexedDB` (D375), kept in memory for the page's run: open with an upgrade, object stores with key
//! paths and generated keys, indexes, cursors, key ranges, transactions that commit when their last
//! request is done and roll back on abort. Window-free: the timers the shell would tick are ticked here.

use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

fn page(script: &str) -> (BaseDocument, Js) {
    let url = "http://127.0.0.1:1/page.html";
    let html = format!(
        r#"<p id="o">waiting</p><script>
          function out(t) {{ document.getElementById("o").textContent = String(t); }}
          function p(r) {{ return new Promise(function (res, rej) {{ r.onsuccess = function () {{ res(r.result); }}; r.onerror = function () {{ rej(r.error); }}; }}); }}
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

/// Ticks the page's timers until `#o` changes, and answers what it holds.
fn run(script: &str) -> String {
    let (mut doc, js) = page(script);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let node = doc.get_element_by_id("o").expect("output");
        let got = doc.get_node(node).unwrap().text_content();
        if got != "waiting" || Instant::now() > deadline {
            return got;
        }
        js.enter(&mut doc, |_| js.tick(Instant::now()));
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn open_upgrades_then_a_put_is_read_back_as_a_copy() {
    let got = run(r#"
      var log = [];
      var req = indexedDB.open("app", 1);
      req.onupgradeneeded = function (e) {
        e.target.result.createObjectStore("kv");
        log.push("upgrade " + e.oldVersion + "->" + e.newVersion);
      };
      req.onsuccess = function () {
        var db = req.result;
        var value = { a: 1, d: new Date(5) };
        var tx = db.transaction("kv", "readwrite");
        tx.objectStore("kv").put(value, "k");
        value.a = 99;
        tx.oncomplete = function () {
          db.transaction("kv").objectStore("kv").get("k").onsuccess = function (e) {
            var v = e.target.result;
            out(log.join(",") + " " + v.a + " " + (v.d instanceof Date) + " " + db.version + " " + db.objectStoreNames.contains("kv"));
          };
        };
      };
    "#);
    assert_eq!(got, "upgrade 0->1 1 true 1 true");
}

#[test]
fn key_paths_generated_keys_indexes_cursors_and_ranges() {
    let got = run(r#"
      var req = indexedDB.open("people", 1);
      req.onupgradeneeded = function () {
        var s = req.result.createObjectStore("people", { keyPath: "id", autoIncrement: true });
        s.createIndex("byAge", "age");
        s.createIndex("byName", "name", { unique: true });
      };
      req.onsuccess = async function () {
        var db = req.result;
        var tx = db.transaction("people", "readwrite");
        var s = tx.objectStore("people");
        var ids = [await p(s.add({ name: "a", age: 30 })), await p(s.add({ name: "b", age: 20 })), await p(s.add({ name: "c", age: 40 }))];
        var byAge = (await p(s.index("byAge").getAll())).map(function (x) { return x.name; });
        var back = [];
        await new Promise(function (done) {
          s.openCursor(null, "prev").onsuccess = function (e) {
            var c = e.target.result;
            if (!c) { done(); return; }
            back.push(c.key + ":" + c.value.name);
            c.continue();
          };
        });
        var mid = await p(s.index("byAge").count(IDBKeyRange.bound(25, 35)));
        var dup = "none";
        try { await p(s.add({ name: "a", age: 1 })); } catch (e) { dup = e.name; }
        out(ids.join(",") + " " + byAge.join(",") + " " + back.join(",") + " " + mid + " " + dup);
      };
    "#);
    assert_eq!(got, "1,2,3 b,a,c 3:c,2:b,1:a 1 ConstraintError");
}

#[test]
fn an_aborted_transaction_leaves_nothing_behind() {
    let got = run(r#"
      var req = indexedDB.open("undo", 1);
      req.onupgradeneeded = function () { req.result.createObjectStore("kv").put("kept", "old"); };
      req.onsuccess = function () {
        var db = req.result;
        var tx = db.transaction(["kv"], "readwrite");
        var s = tx.objectStore("kv");
        s.put("new", "x");
        s.delete("old");
        tx.onabort = function () {
          var r = db.transaction("kv").objectStore("kv");
          Promise.all([p(r.get("x")), p(r.get("old")), p(r.count())]).then(function (v) {
            out(String(v[0]) + " " + v[1] + " " + v[2] + " " + tx.error);
          });
        };
        tx.oncomplete = function () { out("committed"); };
        s.get("x").onsuccess = function () { tx.abort(); };
      };
    "#);
    assert_eq!(got, "undefined kept 1 null");
}

#[test]
fn requests_chained_through_promises_stay_in_one_transaction() {
    let got = run(r#"
      var req = indexedDB.open("chain", 1);
      req.onupgradeneeded = function () { req.result.createObjectStore("kv"); };
      req.onsuccess = async function () {
        var db = req.result;
        var tx = db.transaction("kv", "readwrite");
        var s = tx.objectStore("kv");
        var done = new Promise(function (res) { tx.oncomplete = res; });
        await p(s.put(1, "a"));
        await p(s.put(2, "b"));
        await Promise.resolve();
        var all = await p(s.getAll());
        var keys = await p(s.getAllKeys());
        await done;
        out(all.join(",") + " " + keys.join(","));
      };
    "#);
    assert_eq!(got, "1,2 a,b");
}

#[test]
fn versions_reopen_upgrade_refuse_an_older_one_and_delete() {
    let got = run(r#"
      var log = [];
      var a = indexedDB.open("v", 1);
      a.onupgradeneeded = function () { a.result.createObjectStore("one"); };
      a.onsuccess = function () {
        a.result.close();
        var b = indexedDB.open("v", 2);
        b.onupgradeneeded = function (e) { log.push(e.oldVersion + "->" + e.newVersion); b.result.createObjectStore("two"); };
        b.onsuccess = function () {
          log.push(Array.from(b.result.objectStoreNames).join("+"));
          b.result.close();
          var c = indexedDB.open("v", 1);
          c.onerror = function (e) {
            log.push(c.error.name);
            e.preventDefault();
            indexedDB.deleteDatabase("v").onsuccess = function () {
              indexedDB.databases().then(function (list) { out(log.join(" ") + " " + list.length); });
            };
          };
        };
      };
    "#);
    assert_eq!(got, "1->2 one+two VersionError 0");
}

/// A version change waits for the database's other open connections: each hears `versionchange`,
/// the opening request hears `blocked` while one is still open and nothing is upgraded yet, and
/// closing the last one runs `upgradeneeded` then `success` and stores the new version.
#[test]
fn a_version_change_waits_for_another_connection_to_close() {
    let got = run(r#"
      var log = [];
      var first = indexedDB.open("blocked", 1);
      first.onupgradeneeded = function () { first.result.createObjectStore("one"); };
      first.onsuccess = function () {
        var keep = first.result;
        keep.onversionchange = function (e) { log.push("vc " + e.oldVersion + "->" + e.newVersion + " " + keep.version); };
        var second = indexedDB.open("blocked", 2);
        second.onblocked = function (e) {
          log.push("blocked " + e.oldVersion + "->" + e.newVersion + " " + keep.version);
          keep.close();
        };
        second.onupgradeneeded = function (e) { log.push("upgrade " + e.oldVersion + "->" + e.newVersion); second.result.createObjectStore("two"); };
        second.onsuccess = function () {
          log.push("success " + second.result.version + " " + Array.from(second.result.objectStoreNames).join("+"));
          out(log.join(" | "));
        };
      };
    "#);
    assert_eq!(
        got,
        "vc 1->2 1 | blocked 1->2 1 | upgrade 1->2 | success 2 one+two"
    );
}

/// An open with no other connection of the database behaves as before: no `blocked`, and the
/// upgrade runs at once.
#[test]
fn a_lone_open_at_a_higher_version_hears_no_blocked() {
    let got = run(r#"
      var saw = "none";
      var req = indexedDB.open("solo", 2);
      req.onblocked = function () { saw = "blocked"; };
      req.onupgradeneeded = function () { req.result.createObjectStore("kv"); };
      req.onsuccess = function () { out(saw + " " + req.result.version); };
    "#);
    assert_eq!(got, "none 2");
}

/// A connection that closes inside its `versionchange` handler leaves none open, so the upgrade
/// runs without the request ever hearing `blocked`.
#[test]
fn closing_inside_versionchange_lets_the_upgrade_run() {
    let got = run(r#"
      var log = [];
      var a = indexedDB.open("eager", 1);
      a.onupgradeneeded = function () { a.result.createObjectStore("kv"); };
      a.onsuccess = function () {
        var keep = a.result;
        keep.onversionchange = function () { log.push("vc"); keep.close(); };
        var b = indexedDB.open("eager", 2);
        b.onblocked = function () { log.push("blocked"); };
        b.onupgradeneeded = function () { log.push("upgrade"); };
        b.onsuccess = function () { out(log.join(",")); };
      };
    "#);
    assert_eq!(got, "vc,upgrade");
}

/// An open left blocked by a connection that never closes holds its request pending without
/// stopping the page's timers or upgrading the database behind the open connection's back.
#[test]
fn a_blocked_open_leaves_the_tick_running() {
    let got = run(r#"
      var log = [];
      var a = indexedDB.open("held", 1);
      a.onupgradeneeded = function () { a.result.createObjectStore("kv"); };
      a.onsuccess = function () {
        var keep = a.result;
        var b = indexedDB.open("held", 2);
        b.onblocked = function () {
          log.push("blocked");
          setTimeout(function () { log.push("tick " + keep.version + " " + b.readyState); out(log.join(",")); }, 0);
        };
        b.onupgradeneeded = function () { log.push("upgrade"); };
      };
    "#);
    assert_eq!(got, "blocked,tick 1 pending");
}

#[test]
fn keys_compare_in_the_specs_order_and_bad_keys_are_refused() {
    let got = run(r#"
      var c = [indexedDB.cmp(1, "a"), indexedDB.cmp(["x"], "a"), indexedDB.cmp(new Date(0), 5), indexedDB.cmp("a", "a"), indexedDB.cmp([1, 2], [1, 3])];
      var bad = "none";
      try { indexedDB.cmp({}, 1); } catch (e) { bad = e.name; }
      var range = IDBKeyRange.lowerBound(5, true);
      out(c.join(",") + " " + bad + " " + range.includes(5) + range.includes(6));
    "#);
    assert_eq!(got, "-1,1,1,0,-1 DataError falsetrue");
}
