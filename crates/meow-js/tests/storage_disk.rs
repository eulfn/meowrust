//! Batch 5 R4 / S13: `localStorage` is capped by disk use, the total pre-check uses UTF-8
//! bytes, a save that throws leaves no in-memory value, and a file is named by its origin rather than
//! a hash. Adapted from the review's P8 probe (the disk count) plus the three sub-findings it lists;
//! each asserted the safe behaviour and failed on the pre-fix tree.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

/// Mirrors `meow_js::STORAGE_TOTAL_QUOTA` so this file also compiles against the pre-fix tree.
const TOTAL_CAP: u64 = 10 * 1024 * 1024;
/// One tiny file still takes a block and an inode; the fix counts each file as at least this much.
const FILE_FLOOR: u64 = 4096;

fn run(url: &str, html: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(url));
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// A storage directory of this test's own (the override is per thread).
fn storage(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("meow-js-r4-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    meow_js::set_storage_dir(Some(dir.clone()));
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The items JSON `json_object` writes for this file's alphanumeric keys and values.
fn json(items: &[(String, String)]) -> String {
    let list: Vec<String> = items
        .iter()
        .map(|(k, v)| format!("\"{k}\":\"{v}\""))
        .collect();
    format!("{{{}}}", list.join(","))
}

/// P8: a chain of script navigations across origins cannot fill the disk past the total cap. The
/// probe's 2 700-document loop takes about 100 s in debug, so this seeds the directory to the cap at
/// the per-file floor (the same state the loop reaches) and asserts one more origin is refused. A
/// file is counted by its block, not its (tiny) logical size; `metadata().blocks()` under-reports on
/// btrfs (inline data reads as 0), so the file count times the floor is the portable measure.
#[test]
fn disk_use_stays_under_the_total_cap() {
    let dir = storage("disk");
    let at_cap = (TOTAL_CAP / FILE_FLOOR) as usize;
    for i in 0..at_cap {
        std::fs::write(dir.join(format!("seed{i}.json")), b"x").unwrap();
    }
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id=o></p><script>
           var name = 'none';
           try { localStorage.setItem('k', 'v'); } catch (e) { name = e.name; }
           document.getElementById('o').textContent = name;
           </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    let files = names(&dir).len() as u64;
    let physical: u64 = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.blocks() * 512)
        .sum();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        text(&doc, "o"),
        "QuotaExceededError",
        "a directory already at the cap refuses another origin"
    );
    assert!(
        files * FILE_FLOOR <= TOTAL_CAP,
        "{files} files, {physical} bytes on disk, for a {TOTAL_CAP} byte cap"
    );
}

/// `storeFits` must be asked with the UTF-8 byte length: 3 000 x 'é' is 3 000 UTF-16 units but 6 000
/// UTF-8 bytes, so a UTF-16 pre-check would pass a value the save then refuses, leaving it in memory.
#[test]
fn a_multibyte_value_near_the_total_cap_is_refused_and_not_kept() {
    let dir = storage("utf8");
    // A file counted at its real size that leaves 4 500 bytes under the cap.
    let big = (TOTAL_CAP - 4_500) as usize;
    std::fs::write(dir.join("big.json"), vec![b'x'; big]).unwrap();
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id=o></p><script>
           var name = 'none';
           try { localStorage.setItem('k', 'é'.repeat(3000)); } catch (e) { name = e.name; }
           document.getElementById('o').textContent = name + '/' + (localStorage.getItem('k') === null);
           </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        text(&doc, "o"),
        "QuotaExceededError/true",
        "a value whose UTF-8 bytes do not fit is refused and not kept"
    );
}

/// When the save itself throws (an unwritable directory here), the value the map already took is
/// rolled back, so `getItem` does not report a value that was never stored.
#[test]
fn a_failed_save_rolls_back_the_in_memory_value() {
    let dir = std::env::temp_dir().join(format!("meow-js-r4-{}-blocked", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let blocked = dir.join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    meow_js::set_storage_dir(Some(blocked)); // the storage "directory" is a plain file
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id=o></p><script>
           var threw = 'no';
           try { localStorage.setItem('k', 'v'); } catch (e) { threw = 'yes'; }
           document.getElementById('o').textContent = threw + '/' + (localStorage.getItem('k') === null);
           </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(
        text(&doc, "o"),
        "yes/true",
        "a save that throws keeps nothing"
    );
}

/// The first failed save must not mark the batch as already flushed: a second `setItem` has to try
/// (and throw) again, or the page sees a successful write that never reached the disk.
#[test]
fn a_second_write_after_a_failed_first_still_throws() {
    let dir = std::env::temp_dir().join(format!("meow-js-r4-{}-blocked-twice", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let blocked = dir.join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    meow_js::set_storage_dir(Some(blocked));
    let (doc, errs) = run(
        "https://a.example/",
        r#"<p id=o></p><script>
           var first = 'no', second = 'no';
           try { localStorage.setItem('a', '1'); } catch (e) { first = 'yes'; }
           try { localStorage.setItem('b', '2'); } catch (e) { second = 'yes'; }
           document.getElementById('o').textContent = first + '/' + second;
           </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(
        text(&doc, "o"),
        "yes/yes",
        "a later write was accepted after the first save failed"
    );
}

/// The file name is the origin with its unsafe bytes escaped, so two origins can never name the same
/// file (an FNV-1a hash could be made to collide).
#[test]
fn storage_files_are_named_by_the_escaped_origin() {
    let dir = storage("name");
    let (_, errs) = run(
        "https://a.example/",
        "<script>localStorage.setItem('k','v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let names = names(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        names,
        vec!["https%3A%2F%2Fa.example.json".to_owned()],
        "the file is named by its escaped origin: {names:?}"
    );
}

/// An origin whose escaped name would pass the file-name limit is stored under a shortened, hashed
/// name: the write succeeds, the next run finds it, and a different long origin gets a different file.
#[test]
fn an_origin_with_a_very_long_name_is_hashed_and_still_stored() {
    let dir = storage("long");
    let host_a = format!("{}.example", "a".repeat(240));
    let host_b = format!("{}.example", "b".repeat(240));
    let set = "<script>localStorage.setItem('k','v');</script>";
    let (_, errs) = run(&format!("https://{host_a}/"), set);
    assert!(errs.is_empty(), "{errs:?}");
    let (_, errs) = run(&format!("https://{host_b}/"), set);
    assert!(errs.is_empty(), "{errs:?}");
    let names = names(&dir);
    assert_eq!(names.len(), 2, "one file each: {names:?}");
    assert!(
        names.iter().all(|n| n.len() <= 200 && n.contains('~')),
        "{names:?}"
    );

    let (doc, errs) = run(
        &format!("https://{host_a}/"),
        "<p id=o></p><script>document.getElementById('o').textContent = localStorage.getItem('k');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "v", "the next run finds the hashed file");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `data:` document's origin is opaque, and `Url::origin` serializes every opaque origin as the
/// string `null`, so two different `data:` pages used to share one store: each could read and
/// overwrite the other's keys. Two `data:` URLs are two documents, so each gets a store of its own.
#[test]
fn two_data_documents_do_not_share_one_store() {
    let dir = storage("data-two");
    let (_, errs) = run(
        "data:text/html,<p>first</p>",
        "<script>localStorage.setItem('k','first');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let (doc, errs) = run(
        "data:text/html,<p>second</p>",
        "<p id=o></p><script>\
           localStorage.setItem('j','second');\
           document.getElementById('o').textContent = 'seen=' + localStorage.getItem('k');\
         </script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let names = names(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        text(&doc, "o"),
        "seen=null",
        "one data: page read the other's localStorage"
    );
    assert_eq!(names.len(), 2, "one file per data: URL: {names:?}");
}

/// The same `data:` URL opened again keeps its keys: the key is the URL, so it must be stable.
#[test]
fn the_same_data_url_keeps_its_keys() {
    let dir = storage("data-same");
    let url = "data:text/html,<p>same</p>";
    let (_, errs) = run(url, "<script>localStorage.setItem('k','v');</script>");
    assert!(errs.is_empty(), "{errs:?}");
    let (doc, errs) = run(
        url,
        "<p id=o></p><script>document.getElementById('o').textContent = localStorage.getItem('k');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        text(&doc, "o"),
        "v",
        "the same data: URL must find its store"
    );
}

/// A document with no URL of its own still has a working `localStorage`: it lives in that document's
/// memory for as long as the document does, and leaves nothing on disk (01-opaque-document-store).
#[test]
fn a_document_with_no_url_still_has_a_store() {
    let dir = storage("no-url");
    let (doc, errs) = run(
        "",
        "<p id=o></p><script>localStorage.setItem('k','v');\
         document.getElementById('o').textContent = localStorage.getItem('k');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let names = names(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        text(&doc, "o"),
        "v",
        "a document with no URL lost its store"
    );
    assert!(
        names.is_empty(),
        "a document with no URL wrote a store: {names:?}"
    );
}

/// b98910f review: `merge_with_file` scanned the local map and the file once per touched key, so a
/// tab that touched 20 000 keys over a 20 000-entry file paid about 4 x 10^8 key comparisons on the
/// window tick. The indexed pass makes two lookups per key and writes the same file.
#[test]
fn a_twenty_thousand_key_merge_is_indexed_and_writes_the_old_file() {
    let dir = storage("merge-index");
    let origin = "https://a.example";
    let path = dir.join("https%3A%2F%2Fa.example.json");
    let file: Vec<(String, String)> = (0..20_000)
        .map(|i| (format!("k{i}"), format!("v{i}")))
        .collect();
    std::fs::write(&path, format!("{origin}\n{}", json(&file))).unwrap();

    // The batch: 19 000 replaced keys, 500 appended keys and 500 removed keys — 20 000 touched
    // keys over a 20 000-entry file, through all three branches of the merge.
    let mut entries = Vec::new();
    let mut touched = Vec::new();
    for i in 0..19_000 {
        let key = format!("k{i}");
        entries.push((key.clone(), format!("new{i}")));
        touched.push(key);
    }
    for i in 0..500 {
        let key = format!("n{i}");
        entries.push((key.clone(), format!("n{i}")));
        touched.push(key);
    }
    for i in 19_000..19_500 {
        touched.push(format!("k{i}"));
    }
    for i in 19_500..20_000 {
        entries.push((format!("k{i}"), format!("v{i}")));
    }

    let before = meow_js::merge_comparisons();
    meow_js::flush_store_for_test(origin, &path, entries, touched).expect("flush");
    let comparisons = meow_js::merge_comparisons() - before;

    let written = std::fs::read_to_string(&path).unwrap();
    let items = written.split_once('\n').expect("origin line").1;

    let expected: Vec<(String, String)> = (0..19_000)
        .map(|i| (format!("k{i}"), format!("new{i}")))
        .chain((19_500..20_000).map(|i| (format!("k{i}"), format!("v{i}"))))
        .chain((0..500).map(|i| (format!("n{i}"), format!("n{i}"))))
        .collect();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        comparisons < 100_000,
        "the merge made {comparisons} key comparisons"
    );
    assert_eq!(items, json(&expected), "the indexed merge changed the file");
}

/// A document with an opaque origin is an origin of its own: `about:` and `blob:` pages, and a page
/// with no address at all, each keep a store that lives and dies with the document — one cannot read or
/// overwrite another's keys, and nothing reaches the disk (01-opaque-document-store; a `data:` page is
/// the documented exception, keyed by its URL, and `storage_disk.rs`'s `two_data_documents_do_not_share_one_store`
/// pins that).
#[test]
fn two_documents_with_an_opaque_origin_do_not_share_one_store() {
    let dir = storage("opaque");
    let (_, errs) = run(
        "about:blank",
        "<script>localStorage.setItem('k','v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let (doc, errs) = run(
        "about:blank",
        "<p id=o></p><script>document.getElementById('o').textContent = String(localStorage.getItem('k'));</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "o"),
        "null",
        "one about:blank page read another's localStorage"
    );

    // A document with no address of its own: the same rule, and nothing on disk either.
    let (_, errs) = run("", "<script>localStorage.setItem('k','v');</script>");
    assert!(errs.is_empty(), "{errs:?}");
    let (doc, errs) = run(
        "",
        "<p id=o></p><script>document.getElementById('o').textContent = String(localStorage.getItem('k'));</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "o"),
        "null",
        "one address-less page read another's localStorage"
    );
    let names = names(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        names.is_empty(),
        "an opaque-origin document wrote a store: {names:?}"
    );
}

/// A storage file whose body is not JSON must not be silently replaced by the page's first write
/// (a hand edit, a half-written file, another program's clobber). The bytes are renamed aside once,
/// out of the `*.json` set this module reads and counts, and the page carries on with an empty store.
#[test]
fn an_unparseable_store_is_set_aside_once_before_the_first_write() {
    let dir = storage("corrupt");
    let origin = "https://a.example";
    let live = dir.join("https%3A%2F%2Fa.example.json");
    std::fs::write(&live, format!("{origin}\n{{not json")).unwrap();
    let (doc, errs) = run(
        &format!("{origin}/"),
        r#"<p id=o></p><script>
           var old = localStorage.getItem('old');
           localStorage.setItem('k', 'v');
           document.getElementById('o').textContent =
             String(old) + '/' + localStorage.getItem('k') + '/' + (localStorage.getItem('old') === null);
           </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "o"),
        "null/v/true",
        "the page sees an empty store, then its own key"
    );
    // The unreadable bytes are still on disk, under the aside name, not overwritten.
    let aside = dir.join("https%3A%2F%2Fa.example.json.aside");
    assert_eq!(
        std::fs::read_to_string(&aside).unwrap(),
        format!("{origin}\n{{not json"),
        "the corrupt bytes are kept"
    );
    // A second page and write sees the valid file: no second aside copy.
    let (_, errs) = run(
        &format!("{origin}/"),
        "<script>localStorage.setItem('k2','v2');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let asides = names(&dir).iter().filter(|n| n.ends_with(".aside")).count();
    assert_eq!(asides, 1, "{:?}", names(&dir));
    // And a valid file still round-trips across a reload.
    let (doc, errs) = run(
        &format!("{origin}/"),
        "<p id=o></p><script>document.getElementById('o').textContent = localStorage.getItem('k') + ',' + localStorage.getItem('k2');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "o"), "v,v2", "a valid file round-trips");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The 65be427 review's after-promotion 3: a second unparseable file replaced the first `.aside` copy,
/// so the older bytes — the only record of those keys — were destroyed. Each keep gets its own name.
#[test]
fn a_second_unparseable_store_keeps_the_first_aside_copy() {
    let dir = storage("aside-twice");
    let origin = "https://a.example";
    let live = dir.join("https%3A%2F%2Fa.example.json");
    std::fs::write(&live, format!("{origin}\n{{first corrupt")).unwrap();
    let (_, errs) = run(
        &format!("{origin}/"),
        "<script>localStorage.setItem('k','v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");

    // A hand edit makes the store unreadable again: the second keep must not destroy the first.
    std::fs::write(&live, format!("{origin}\n{{second corrupt")).unwrap();
    let (_, errs) = run(
        &format!("{origin}/"),
        "<script>localStorage.setItem('k2','v2');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");

    let all = names(&dir);
    assert_eq!(
        std::fs::read_to_string(dir.join("https%3A%2F%2Fa.example.json.aside")).unwrap(),
        format!("{origin}\n{{first corrupt"),
        "the first kept copy survives: {all:?}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("https%3A%2F%2Fa.example.json.aside-1")).unwrap(),
        format!("{origin}\n{{second corrupt"),
        "the second keep has its own name: {all:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The 39c12b1 review: the `.aside-N` copies were never pruned, so every unreadable store ever seen
/// stayed on disk for ever — and they are not `*.json`, so the storage quota never counted them. The
/// two newest are kept; the older ones go.
#[test]
fn a_third_unparseable_store_prunes_the_oldest_aside_copy() {
    let dir = storage("aside-prune");
    let origin = "https://a.example";
    let live = dir.join("https%3A%2F%2Fa.example.json");
    for round in 1..=3 {
        std::fs::write(&live, format!("{origin}\n{{corrupt {round}")).unwrap();
        let (_, errs) = run(
            &format!("{origin}/"),
            "<script>localStorage.setItem('k','v');</script>",
        );
        assert!(errs.is_empty(), "{errs:?}");
    }
    let asides: Vec<String> = names(&dir)
        .into_iter()
        .filter(|name| name.contains(".aside"))
        .collect();
    assert_eq!(asides.len(), 2, "the older copies are pruned: {asides:?}");
    assert!(
        asides
            .iter()
            .any(|name| std::fs::read_to_string(dir.join(name))
                .unwrap()
                .ends_with("{corrupt 3")),
        "the newest copy survives: {asides:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 167ec67's after-promotion 1: the data directory is created by whichever writer comes first, and on a
/// fresh profile that can be a page's own `localStorage` save — during the first page's build, before
/// the shell writes its history. Leaving the modes to the umask left the whole directory 0755 and every
/// store file in it 0644, and those files hold page data, often login state.
#[test]
fn a_store_file_and_the_directories_it_makes_are_private() {
    let root = std::env::temp_dir().join(format!("meow-js-r4-{}-private", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // Neither this directory nor the ones above it exist: meow-js makes them, which is the case here.
    let dir = root.join("meowrust/storage");
    meow_js::set_storage_dir(Some(dir.clone()));
    let (_, errs) = run(
        "https://private.example/",
        "<script>localStorage.setItem('k','v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let file = dir.join("https%3A%2F%2Fprivate.example.json");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().mode() & 0o777;
    let shown = (mode(&root), mode(&dir), mode(&file));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        shown,
        (0o700, 0o700, 0o600),
        "the directory meow-js made, the storage directory and the store file are {:o}/{:o}/{:o}",
        shown.0,
        shown.1,
        shown.2
    );
}

/// 2b1e974 review 5: `create + truncate` keeps a `.tmp` file's existing mode, and the rename passes it on,
/// so a temp an older build or a crash left 0644 gave the store 0644 as well. The private rule has to
/// reach the temp file itself, not only the one it creates.
#[cfg(unix)]
#[test]
fn a_stale_temp_file_does_not_keep_its_old_mode() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = storage("stale-tmp");
    let tmp = dir.join("https%3A%2F%2Fstale.example.json.tmp");
    std::fs::write(&tmp, "leftover").unwrap();
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();
    let (_, errs) = run(
        "https://stale.example/",
        "<script>localStorage.setItem('k','v');</script>",
    );
    assert!(errs.is_empty(), "{errs:?}");
    let mode = std::fs::metadata(dir.join("https%3A%2F%2Fstale.example.json"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(mode, 0o600, "the store kept the stale temp's mode");
}
