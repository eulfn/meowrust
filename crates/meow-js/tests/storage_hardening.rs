//! S13 (batch-3 security review): `localStorage` is capped in total across origins, every file
//! records the origin it belongs to and is only read back for that origin, and a save is atomic.
//!
//! The review had no ready probe for S13, so these are written here in its style: each asserts the
//! safe behaviour, and the first two fail on the pre-fix tree (there was no total cap, and the file
//! was the bare JSON map with no origin line).

use std::path::Path;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

mod common;

use common::TmpDir;

/// Run `html`'s scripts with `url` as the document URL (which is what decides the origin).
fn run(url: &str, html: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = document(url, html);
    let errs = meow_js::run_document_scripts(&mut doc, Some(url));
    (doc, errs)
}

fn document(url: &str, html: &str) -> BaseDocument {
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

/// Bytes every file in `dir` takes on disk.
fn total_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

const FOUR_MIB: &str = "'x'.repeat(4 * 1024 * 1024)";

/// Mirrors `meow_js::STORAGE_TOTAL_QUOTA` so this file also compiles and runs against the pre-fix
/// tree (where the constant does not exist yet), which is how the regression was shown to fail.
const TOTAL_CAP: u64 = 10 * 1024 * 1024;

/// Two origins fill 4 MiB each; a third 4 MiB would take the directory past the total cap, so its
/// `setItem` throws and it writes no file.
#[test]
fn storage_is_capped_in_total_across_origins() {
    let dir = storage("total");
    for host in ["https://a.example/", "https://b.example/"] {
        let (_, errs) = run(
            host,
            &format!("<script>localStorage.setItem('k', {FOUR_MIB});</script>"),
        );
        assert!(errs.is_empty(), "{errs:?}");
    }
    assert_eq!(files(&dir).len(), 2, "one file per origin");
    assert!(
        total_bytes(&dir) < TOTAL_CAP,
        "two 4 MiB origins fit under the cap: {} bytes",
        total_bytes(&dir)
    );

    let (doc, errs) = run(
        "https://c.example/",
        &format!(
            "<p id=o></p><script>
             var name = 'none';
             try {{ localStorage.setItem('k', {FOUR_MIB}); }} catch (e) {{ name = e.name; }}
             document.getElementById('o').textContent = name + '/' + (localStorage.getItem('k') === null);
             </script>"
        ),
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "QuotaExceededError/true");
    assert_eq!(
        files(&dir).len(),
        2,
        "the over-cap origin wrote no file: {:?}",
        files(&dir)
    );
    assert!(
        total_bytes(&dir) < TOTAL_CAP,
        "the directory never passes the cap: {} bytes",
        total_bytes(&dir)
    );
}

/// The file's first line is the origin it belongs to, and a file relabelled as another origin is not
/// read back for this one.
#[test]
fn a_file_records_its_origin_and_is_not_read_for_another() {
    let dir = storage("origin");
    let (_, errs) = run(
        "https://a.example/",
        "<script>localStorage.setItem('k', 'v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");

    let names = files(&dir);
    assert_eq!(names.len(), 1, "{names:?}");
    let raw = std::fs::read_to_string(dir.join(&names[0])).unwrap();
    let (stored, items) = raw.split_once('\n').expect("the first line is the origin");
    assert_eq!(stored, "https://a.example", "the file records its origin");

    // Relabel it as another origin: a page at a.example must treat it as empty, not read it.
    std::fs::write(dir.join(&names[0]), format!("https://b.example\n{items}")).unwrap();
    let (doc, errs) = run(
        "https://a.example/",
        "<p id=o></p><script>
         document.getElementById('o').textContent =
           localStorage.length + '/' + (localStorage.getItem('k') === null);
         </script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "o"),
        "0/true",
        "a file naming another origin is not read"
    );

    let (_, errs) = run(
        "https://a.example/",
        "<script>localStorage.setItem('new', 'value');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let aside = dir.join(format!("{}.aside", names[0]));
    assert_eq!(
        std::fs::read_to_string(aside).unwrap(),
        format!("https://b.example\n{items}")
    );
}

/// A save goes through a temp file that is renamed into place, so only the finished file is left.
#[test]
fn a_save_leaves_one_whole_file_and_no_temp() {
    let dir = storage("atomic");
    let (_, errs) = run(
        "https://a.example/",
        "<script>localStorage.setItem('k', 'v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let names = files(&dir);
    assert_eq!(names.len(), 1, "only the finished file remains: {names:?}");
    assert!(
        !names.iter().any(|name| name.ends_with(".tmp")),
        "a temp file was left behind: {names:?}"
    );
    let raw = std::fs::read_to_string(dir.join(&names[0])).unwrap();
    let (_, items) = raw.split_once('\n').expect("the first line is the origin");
    assert!(items.contains(r#""k":"v""#), "{items}");
}

#[test]
fn a_loaded_page_keeps_corruption_found_at_save_time() {
    let dir = storage("corrupt-at-save");
    let url = "https://a.example/";
    let name = "https%3A%2F%2Fa.example.json";
    let path = dir.join(name);
    let (_, errs) = run(url, "<script>localStorage.setItem('seed', 'v')</script>");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(files(&dir), [name]);

    let set = "localStorage.setItem('new', localStorage.getItem('seed') + localStorage.length)";
    let clear = "localStorage.clear()";
    for (suffix, bad, change, expected) in [
        (".aside", &b"https://a.example\n{broken"[..], set, "v1"),
        (".aside-1", &b"no header"[..], set, "v2"),
        (".aside-2", &b"https://a.example\n\xff"[..], clear, "0"),
    ] {
        let mut doc = document(url, "<script>localStorage.getItem('seed')</script>");
        let (js, errs) = meow_js::start(&mut doc, Some(url));
        assert!(errs.is_empty(), "{errs:?}");
        let js = js.unwrap();
        std::fs::write(&path, bad).unwrap();
        js.enter(&mut doc, |_| js.eval("write", change)).unwrap();
        drop(js);
        let aside = dir.join(format!("{name}{suffix}"));
        assert_eq!(std::fs::read(aside).unwrap(), bad);
        let (doc, errs) = run(
            url,
            "<p id=o></p><script>document.getElementById('o').textContent =
             localStorage.getItem('new') || String(localStorage.length)</script>",
        );
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(text(&doc, "o"), expected);
    }
    assert_eq!(files(&dir).len(), 3);
    assert!(!dir.join(format!("{name}.aside")).exists());
}

/// A store file over the all-origin quota is not this module's (it caps a file at the quota), so a
/// planted one is kept aside and the write lands: refusing it left every `setItem` of that origin
/// throwing and each tick re-reading the file.
#[test]
fn a_planted_oversized_store_is_kept_aside_and_the_write_lands() {
    let dir = storage("planted-oversize");
    let name = "https%3A%2F%2Fa.example.json";
    let path = dir.join(name);
    let planted = vec![b'x'; TOTAL_CAP as usize + 1];
    std::fs::write(&path, &planted).unwrap();
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id="o"></p><script>
         var r = "ok";
         try { localStorage.setItem("k", "v"); } catch (e) { r = e.name; }
         document.getElementById("o").textContent = r + "/" + localStorage.getItem("k");
         </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "ok/v", "setItem threw");
    assert_eq!(
        std::fs::read(dir.join(format!("{name}.aside"))).unwrap(),
        planted,
        "the planted bytes were not kept"
    );
    assert!(
        std::fs::read_to_string(dir.join(name))
            .unwrap()
            .contains(r#""k":"v""#),
        "the write did not land"
    );
}

/// A store file the process cannot read is kept aside too, not refused on every write. Root reads a
/// 0000 file anyway, so the probe skips itself there.
#[cfg(unix)]
#[test]
fn an_unreadable_store_is_kept_aside_and_the_write_lands() {
    use std::os::unix::fs::PermissionsExt;

    let dir = storage("planted-unreadable");
    let name = "https%3A%2F%2Fb.example.json";
    let path = dir.join(name);
    let foreign = "https://b.example\n{\"old\":\"kept\"}";
    std::fs::write(&path, foreign).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        return;
    }
    let (doc, errs) = run(
        "https://b.example/",
        r#"<p id="o"></p><script>
         var r = "ok";
         try { localStorage.setItem("k", "v"); } catch (e) { r = e.name; }
         document.getElementById("o").textContent = r + "/" + localStorage.getItem("k");
         </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "ok/v", "setItem threw");
    let aside = dir.join(format!("{name}.aside"));
    // The rename keeps the 0000 mode, so read the kept copy back through a mode the test can open.
    std::fs::set_permissions(&aside, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        std::fs::read_to_string(aside).unwrap(),
        foreign,
        "the unreadable file was not kept"
    );
}

/// The planted file is kept aside once. Later writes read the live store this module wrote and
/// leave the kept copy alone, so one origin cannot pile up aside copies of the same foreign file.
#[test]
fn a_second_write_reuses_the_live_store_and_keeps_one_aside() {
    let dir = storage("planted-second-write");
    let name = "https%3A%2F%2Fa.example.json";
    let path = dir.join(name);
    let planted = vec![b'x'; TOTAL_CAP as usize + 1];
    std::fs::write(&path, &planted).unwrap();
    let (_, errs) = run(
        "https://a.example/",
        r#"<p id="o"></p><script>localStorage.setItem("k", "v");</script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        std::fs::read(dir.join(format!("{name}.aside"))).unwrap(),
        planted
    );

    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id="o"></p><script>
         var r = "ok";
         try { localStorage.setItem("k2", "v2"); } catch (e) { r = e.name; }
         document.getElementById("o").textContent = r + "/" + localStorage.getItem("k") + "/" + localStorage.getItem("k2");
         </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "ok/v/v2");
    assert_eq!(
        files(&dir),
        vec![name.to_owned(), format!("{name}.aside"),],
        "a second write made another aside"
    );
    assert_eq!(
        std::fs::read(dir.join(format!("{name}.aside"))).unwrap(),
        planted,
        "the kept copy changed"
    );
    let live = std::fs::read_to_string(&path).unwrap();
    assert!(
        live.contains(r#""k":"v""#) && live.contains(r#""k2":"v2""#),
        "both writes must be in the live store: {live}"
    );
}

/// A store this module can parse is loaded as it is and never kept aside: the aside path is only
/// for files that could not have been this module's.
#[test]
fn a_parseable_store_still_loads_its_entries_without_an_aside() {
    let dir = storage("parseable-no-aside");
    let name = "https%3A%2F%2Fa.example.json";
    let path = dir.join(name);
    std::fs::write(&path, "https://a.example\n{\"old\":\"kept\"}").unwrap();
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id="o"></p><script>
         localStorage.setItem("new", "v");
         document.getElementById("o").textContent = localStorage.getItem("old") + "/" + localStorage.getItem("new");
         </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "kept/v");
    assert_eq!(
        files(&dir),
        vec![name.to_owned()],
        "a good file was kept aside"
    );
    let live = std::fs::read_to_string(&path).unwrap();
    assert!(
        live.contains(r#""old":"kept""#) && live.contains(r#""new":"v""#),
        "the good entries must survive the write: {live}"
    );
}

#[test]
fn missing_and_clean_stores_need_no_aside() {
    let dir = storage("clean-save");
    for size in [1, 8192, 2] {
        let (_, errs) = run(
            "https://a.example/",
            &format!("<script>localStorage.setItem('k', 'x'.repeat({size}))</script>"),
        );
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(files(&dir), ["https%3A%2F%2Fa.example.json"]);
    }
}
