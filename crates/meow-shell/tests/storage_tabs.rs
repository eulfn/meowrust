//! P2-3: two tabs of one origin must not erase each other's `localStorage` keys, and a `storage`
//! listener hears another tab's writes without seeing its own.

use std::time::{Duration, Instant};

mod common;

use common::TmpDir;

fn text(page: &meow_shell::page::PageDoc, id: &str) -> String {
    let node = page.get_element_by_id(id).expect("element");
    page.get_node(node).expect("node").text_content()
}

fn origin_file(dir: &std::path::Path) -> std::path::PathBuf {
    let mut files = std::fs::read_dir(dir)
        .expect("storage dir")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"));
    files.next().expect("one origin store file")
}

#[test]
fn two_tabs_of_one_origin_do_not_erase_each_others_keys() {
    let dir = TmpDir::new("storage-tabs");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut a = meow_shell::build_page(
        "<script>localStorage.setItem('a','1'); setTimeout(() => localStorage.setItem('c','3'), 0);</script>",
        base,
        None,
    );
    let _b = meow_shell::build_page("<script>localStorage.setItem('b','2')</script>", base, None);
    a.tick(Instant::now() + Duration::from_secs(1));
    let c = meow_shell::build_document(
        "<title>x</title><script>document.title = localStorage.getItem('b') + localStorage.getItem('c')</script>",
        base,
        None,
    );
    let title = c
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    assert_eq!(title, "23", "tab A's later write erased tab B's key");
}

/// Another tab's write is diffed on the next tick and dispatched on the window as a non-bubbling
/// `storage` event with the key, old value, new value, URL and `localStorage` area, after the map
/// has been merged so a handler's `getItem` already sees it.
#[test]
fn another_tabs_write_fires_a_storage_event_and_lands_in_the_map() {
    let dir = TmpDir::new("storage-event");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o">waiting</p><script>
          var log = [];
          window.addEventListener("storage", function (e) {
            log.push([
              e.type, e.key === null ? "null" : e.key,
              e.oldValue === null ? "null" : e.oldValue,
              e.newValue === null ? "null" : e.newValue,
              String(e instanceof StorageEvent), String(e instanceof Event),
              String(e.bubbles), String(e.target === window),
              String(e.storageArea === localStorage), e.url].join(","));
            document.getElementById("o").textContent =
              log.join(";") + "|get:" + localStorage.getItem("k");
          });
        </script>"#,
        base,
        None,
    );
    let _a = meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    assert_eq!(
        text(&b, "o"),
        "storage,k,null,1,true,true,false,true,true,https://a.test/|get:1"
    );
}

/// Two changed keys in one write by another tab fire one `storage` event each, in file order, with
/// `oldValue`/`newValue` null on an addition and a removal and the map already merged.
#[test]
fn changed_keys_fire_one_storage_event_each_including_a_removal() {
    let dir = TmpDir::new("storage-remove");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          var log = [];
          window.addEventListener("storage", function (e) {
            log.push([e.key, e.oldValue === null ? "null" : e.oldValue,
                      e.newValue === null ? "null" : e.newValue].join(":"));
            document.getElementById("o").textContent = log.join(";") +
              "|k=" + String(localStorage.getItem("k")) + "|j=" + String(localStorage.getItem("j"));
          });
        </script>"#,
        base,
        None,
    );
    let _first =
        meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    assert!(text(&b, "o").ends_with("|k=1|j=null"));
    let mut second = meow_shell::build_page(
        "<script>localStorage.removeItem('k'); localStorage.setItem('j','2')</script>",
        base,
        None,
    );
    second.tick(now + Duration::from_secs(3));
    b.tick(now + Duration::from_secs(3));
    assert_eq!(text(&b, "o"), "k:null:1;j:null:2;k:1:null|k=null|j=2");
}

/// A tab's own write never fires a `storage` event on that tab, while a later write by another
/// tab still does.
#[test]
fn a_tabs_own_write_fires_no_storage_event_on_itself() {
    let dir = TmpDir::new("storage-own");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          var log = [];
          window.addEventListener("storage", function (e) {
            log.push(e.key + ":" + e.newValue);
            document.getElementById("o").textContent = log.join(";");
          });
          localStorage.setItem("mine", "1");
        </script>"#,
        base,
        None,
    );
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    assert_eq!(
        text(&b, "o"),
        "none",
        "a tab's own write fired a storage event on it"
    );
    let _a = meow_shell::build_page(
        "<script>localStorage.setItem('theirs','2')</script>",
        base,
        None,
    );
    b.tick(now + Duration::from_secs(2));
    assert_eq!(text(&b, "o"), "theirs:2");
}

/// A tab's own batched write must not swallow the other tab's change that lands with the flush:
/// the flush writes the whole map, but the poll still sees the file against the previous snapshot
/// and reports the other tab's key.
#[test]
fn a_dirty_write_does_not_swallow_another_tabs_change() {
    let dir = TmpDir::new("storage-dirty");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut a =
        meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    let now = Instant::now();
    a.tick(now + Duration::from_secs(1));
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          document.getElementById("o").textContent = "";
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent += e.key + ":" + e.oldValue + ":" + e.newValue + "|";
          });
          localStorage.setItem("y", "2");
          setTimeout(function () { localStorage.setItem("y", "3"); }, 300);
        </script>"#,
        base,
        None,
    );
    b.tick(now + Duration::from_secs(2));
    let mut c =
        meow_shell::build_page("<script>localStorage.setItem('k','2')</script>", base, None);
    c.tick(now + Duration::from_secs(3));
    b.tick(now + Duration::from_secs(4));
    assert_eq!(
        text(&b, "o"),
        "k:1:2|",
        "a flush of this tab's own write dropped another tab's change"
    );
}

/// A tab's own `clear()` removes every key without firing a `storage` event on itself.
#[test]
fn a_tab_clear_fires_no_storage_event_on_itself() {
    let dir = TmpDir::new("storage-clear");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          document.getElementById("o").textContent = "";
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent += e.key + ":" + e.oldValue + ":" + e.newValue + "|";
          });
          localStorage.setItem("k1", "1");
          localStorage.setItem("k2", "2");
          setTimeout(function () { localStorage.clear(); }, 300);
        </script>"#,
        base,
        None,
    );
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    b.tick(now + Duration::from_secs(2));
    assert_eq!(
        text(&b, "o"),
        "",
        "a tab's own clear fired storage events on it"
    );
}

/// When this tab wrote a key and another tab changed it afterwards, the event's old value is this
/// tab's value, not the older snapshot the other write superseded.
#[test]
fn a_tab_own_write_then_another_tabs_change_reports_the_tabs_value() {
    let dir = TmpDir::new("storage-own-old");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut a =
        meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    let now = Instant::now();
    a.tick(now + Duration::from_secs(1));
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          document.getElementById("o").textContent = "";
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent += e.key + ":" + e.oldValue + ":" + e.newValue + "|";
          });
          localStorage.setItem("k", "2");
        </script>"#,
        base,
        None,
    );
    b.tick(now + Duration::from_secs(2));
    let mut c =
        meow_shell::build_page("<script>localStorage.setItem('k','3')</script>", base, None);
    c.tick(now + Duration::from_secs(3));
    b.tick(now + Duration::from_secs(4));
    assert_eq!(text(&b, "o"), "k:2:3|");
}

/// A page of another origin never hears a write to `https://a.test/`'s store.
#[test]
fn a_page_of_another_origin_gets_no_storage_event() {
    let dir = TmpDir::new("storage-origin");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let listener = r#"<p id="o">none</p><script>
          window.addEventListener("storage", function (e) {
            var o = document.getElementById("o");
            o.textContent = (o.textContent === "none" ? "" : o.textContent + ";") + e.key;
          });
        </script>"#;
    let mut b = meow_shell::build_page(listener, "https://a.test/", None);
    let mut c = meow_shell::build_page(listener, "https://b.test/", None);
    let _a = meow_shell::build_page(
        "<script>localStorage.setItem('k','1')</script>",
        "https://a.test/",
        None,
    );
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    c.tick(now + Duration::from_secs(1));
    assert_eq!(text(&b, "o"), "k");
    assert_eq!(text(&c, "o"), "none");
}

/// Only a page that has added a `storage` listener polls the origin file; the first such listener
/// starts it.
#[test]
fn a_page_with_no_storage_listener_does_not_poll() {
    let dir = TmpDir::new("storage-quiet");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let before = meow_js::storage_polls();
    let mut quiet = meow_shell::build_page(
        "<p id=o>quiet</p><script>localStorage.setItem('q','1')</script>",
        base,
        None,
    );
    let now = Instant::now();
    quiet.tick(now + Duration::from_secs(1));
    assert_eq!(
        meow_js::storage_polls(),
        before,
        "a page without a storage listener polled"
    );
    let mut listening = meow_shell::build_page(
        "<p id=o>listening</p><script>window.addEventListener('storage', function () {})</script>",
        base,
        None,
    );
    listening.tick(now + Duration::from_secs(2));
    assert!(
        meow_js::storage_polls() > before,
        "a page with a storage listener did not poll"
    );
}

/// A store file that cannot be read is ignored by a poll: no event fires and nothing is cleared.
#[test]
fn a_poll_of_an_unreadable_file_is_ignored() {
    let dir = TmpDir::new("storage-unreadable");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent = e.key + ":" + e.newValue;
          });
        </script>"#,
        base,
        None,
    );
    let _a = meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    assert_eq!(text(&b, "o"), "k:1");
    let path = origin_file(dir.path());
    std::fs::write(&path, "https://a.test\nnot a store").expect("write");
    b.tick(now + Duration::from_secs(2));
    assert_eq!(
        text(&b, "o"),
        "k:1",
        "a file that is not JSON fired an event"
    );
    std::fs::remove_file(&path).expect("remove");
    b.tick(now + Duration::from_secs(3));
    assert_eq!(text(&b, "o"), "k:1", "a missing file fired an event");
}

/// A listening page polls the origin file at most once each `STORAGE_POLL_GAP` (500 ms), however
/// often its event loop wakes: a page busy with timers or animation frames ticks hundreds of times
/// a second, and each poll used to read and parse the whole file.
#[test]
fn a_busy_listening_page_polls_at_most_twice_a_second() {
    let dir = TmpDir::new("storage-busy");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent = e.key + ":" + e.newValue;
          });
        </script>"#,
        base,
        None,
    );
    let _a = meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    let now = Instant::now() + Duration::from_secs(1);
    let before = meow_js::storage_polls();
    for i in 0..100 {
        b.tick(now + Duration::from_millis(i * 4));
    }
    let polls = meow_js::storage_polls() - before;
    assert_eq!(
        polls, 1,
        "100 ticks within 400 ms read the file {polls} times"
    );
    assert_eq!(text(&b, "o"), "k:1", "the change was not delivered");
    b.tick(now + Duration::from_millis(600));
    assert_eq!(
        meow_js::storage_polls() - before,
        2,
        "the next poll did not come after the gap"
    );
}

/// A poll reads the file only when it may have changed: once the file's size and modification
/// time are known and the file was already settled when it was last read, an unchanged file is not
/// read again, and another tab's write, which moves them, is.
#[test]
fn an_unchanged_file_is_not_read_again() {
    let dir = TmpDir::new("storage-stamp");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent = e.key + ":" + e.newValue;
          });
        </script>"#,
        base,
        None,
    );
    let _a = meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    let path = origin_file(dir.path());
    // As if the other tab had written it a while ago: a settled file.
    let old = std::time::SystemTime::now() - Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .expect("open")
        .set_modified(old)
        .expect("set mtime");
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    assert_eq!(text(&b, "o"), "k:1");
    let after_first = meow_js::storage_polls();
    for s in 2..6 {
        b.tick(now + Duration::from_secs(s));
    }
    assert_eq!(
        meow_js::storage_polls(),
        after_first,
        "an unchanged, settled file was read again"
    );
    let _c = meow_shell::build_page(
        "<script>localStorage.setItem('k2','22')</script>",
        base,
        None,
    );
    b.tick(now + Duration::from_secs(7));
    assert_eq!(text(&b, "o"), "k2:22", "another tab's write was missed");
}

/// A listening page with nothing else to do still wakes for its poll: without a timer, nothing
/// else would tick it, and another tab's write would wait for the user's next key or click.
#[test]
fn an_idle_listening_page_asks_to_wake_for_its_next_poll() {
    let dir = TmpDir::new("storage-idle");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let quiet = meow_shell::build_page("<p>quiet</p>", base, None);
    assert_eq!(
        quiet.next_timer(),
        None,
        "a page with no listener wakes for nothing"
    );
    let mut b = meow_shell::build_page(
        "<p>idle</p><script>window.addEventListener('storage', function () {})</script>",
        base,
        None,
    );
    let start = Instant::now();
    b.tick(start);
    let wake = b.next_timer().expect("a listening page asks to wake");
    assert!(
        wake <= start + meow_js::STORAGE_POLL_GAP,
        "the wake came later than the poll gap"
    );
}

/// A listening page whose store is dirty (a second write inside the flush second) cannot poll until
/// the flush lands, so it must not ask the event loop to wake for a poll: a deadline in the past
/// would wake the loop at once, tick, skip the poll, and hand back the same past deadline, spinning
/// the window thread until the next flush (or forever, when the flush keeps failing).
#[test]
fn a_dirty_listening_store_does_not_ask_to_wake_at_once() {
    let dir = TmpDir::new("storage-dirty-wake");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let mut b = meow_shell::build_page(
        r#"<script>
          window.addEventListener("storage", function () {});
          localStorage.setItem("k", "1");
          localStorage.setItem("k", "2");
        </script>"#,
        "https://a.test/",
        None,
    );
    // Under a second after the first write: the flush is throttled and the store stays dirty.
    b.tick(Instant::now());
    let due = b.next_timer();
    assert!(
        due.is_none_or(|due| due > Instant::now()),
        "a dirty store asked to wake at once ({due:?}), which spins the event loop"
    );
}

/// A store whose second write fell inside the flush second is dirty with nothing else due: it asks the
/// event loop to wake when the flush may run (a second after the last one), so the write reaches the
/// file without waiting for the user's next key or click, and asks for nothing once it has.
#[test]
fn a_throttled_dirty_store_asks_to_wake_when_its_flush_is_due() {
    let dir = TmpDir::new("storage-flush-wake");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let start = Instant::now();
    let mut b = meow_shell::build_page(
        r#"<script>
          localStorage.setItem("k", "1");
          localStorage.setItem("k", "2");
        </script>"#,
        "https://a.test/",
        None,
    );
    b.tick(Instant::now());
    let due = b
        .next_timer()
        .expect("a dirty store asks to wake for its flush");
    assert!(due > start, "the flush wake is in the past");
    assert!(
        due <= Instant::now() + Duration::from_secs(1),
        "the flush wake came later than a second after the first write"
    );
    b.tick(due);
    let file = std::fs::read_to_string(origin_file(dir.path())).expect("store file");
    assert!(
        file.contains("\"k\":\"2\""),
        "the throttled write did not land: {file}"
    );
    assert_eq!(b.next_timer(), None, "a clean store still asks to wake");
}

/// A listening page whose origin file is missing, or holds what is not a store, reads it once and
/// not again on every poll: only a file whose size or time moved is read again.
#[test]
fn a_missing_or_unreadable_file_is_not_read_on_every_poll() {
    let dir = TmpDir::new("storage-missing");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let base = "https://a.test/";
    let mut b = meow_shell::build_page(
        r#"<p id="o"></p><script>
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent += e.key + ":" + e.newValue + ";";
          });
        </script>"#,
        base,
        None,
    );
    let now = Instant::now();
    let before = meow_js::storage_polls();
    for s in 1..6 {
        b.tick(now + Duration::from_secs(s));
    }
    let missing = meow_js::storage_polls() - before;
    assert!(
        missing <= 1,
        "a missing file was read {missing} times in five polls"
    );
    let _a = meow_shell::build_page("<script>localStorage.setItem('k','1')</script>", base, None);
    b.tick(now + Duration::from_secs(6));
    assert_eq!(text(&b, "o"), "k:1;", "the file's arrival was missed");
    std::fs::write(origin_file(dir.path()), "https://a.test\nnot a store").expect("write");
    // Only a stamp that had stood still long enough vouches for an unreadable file (the test
    // below): an old stamp here keeps the next polls from re-reading this one on every tick.
    std::fs::OpenOptions::new()
        .write(true)
        .open(origin_file(dir.path()))
        .expect("open")
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(10))
        .expect("mtime");
    b.tick(now + Duration::from_secs(7));
    let before = meow_js::storage_polls();
    for s in 8..13 {
        b.tick(now + Duration::from_secs(s));
    }
    assert_eq!(
        meow_js::storage_polls() - before,
        0,
        "an unchanged unreadable file was read again"
    );
    let _c = meow_shell::build_page(
        "<script>localStorage.setItem('k2','22')</script>",
        base,
        None,
    );
    b.tick(now + Duration::from_secs(14));
    // The other tab could not read the bad file either, so its write replaced it: `k` went with it.
    assert_eq!(
        text(&b, "o"),
        "k:1;k2:22;k:null;",
        "a write after the bad file was missed"
    );
}

/// A corrupt store file replaced by a valid one with the same size and modification time is read
/// again: the unreadable stamp only vouches for a file that had stood still long enough for a later
/// write to move its time, so a replacement inside the file system's mtime granularity is not missed.
#[test]
fn a_corrupt_store_replaced_with_the_same_stamp_is_read_again() {
    let dir = TmpDir::new("storage-corrupt-same-stamp");
    meow_js::set_storage_dir(Some(dir.path().to_path_buf()));
    let path = dir.path().join("https%3A%2F%2Fa.test.json");
    let corrupt = "https://a.test\nnot a store";
    let valid = "https://a.test\n{\"k\":\"123\"}";
    assert_eq!(corrupt.len(), valid.len(), "the files must share a size");
    // The poll judges the file's age against the real clock, so a stamp taken at the real `now` can
    // be past the settle window by the first tick on a loaded machine, and the corrupt read then
    // caches it — the very skew this test is about. A stamp in the future never settles, so the
    // corrupt read cannot cache it and the valid file's equal stamp is read again.
    let stamp = std::time::SystemTime::now() + Duration::from_secs(3600);
    let write_with_stamp = |contents: &str| {
        std::fs::write(&path, contents).expect("write");
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("open")
            .set_modified(stamp)
            .expect("mtime");
    };
    write_with_stamp(corrupt);
    let mut b = meow_shell::build_page(
        r#"<p id="o">none</p><script>
          window.addEventListener("storage", function (e) {
            document.getElementById("o").textContent = e.key + ":" + e.newValue;
          });
        </script>"#,
        "https://a.test/",
        None,
    );
    let now = Instant::now();
    b.tick(now + Duration::from_secs(1));
    assert_eq!(text(&b, "o"), "none", "a corrupt file fired an event");
    write_with_stamp(valid);
    b.tick(now + Duration::from_secs(2));
    assert_eq!(
        text(&b, "o"),
        "k:123",
        "a valid file with the corrupt one's stamp was missed"
    );
}
