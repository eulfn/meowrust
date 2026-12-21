//! Batch-6 T3: the saved session (open tab URLs) round-trips, is written atomically, and a corrupt or empty
//! file is no session rather than an error that stops the window.
//!
//! batch-6 T3: a restored tab used to be shown as HTML whatever its `Content-Type`, so a `text/plain`
//! body with markup in it became a document in that site's origin, with its scripts. `fetch_page` is the
//! one place the startup target and the restore now choose the view, and these tests hold it to the
//! in-window rule: text stays text, an image stays an image.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime};

use meow_shell::nav::{Navigator, Tabs, fetch_page};
use meow_shell::session::{MAX_OPEN_TABS, SESSION_MAX_BYTES, Session, landed};
use meow_shell::store::Store;

mod common;

use common::TmpDir;

/// A data home of this test's own.
fn home(tag: &str) -> TmpDir {
    TmpDir::new(&format!("session-{tag}"))
}

/// Serves one response with `content_type`, `status` and `body` on loopback and returns its URL. The
/// path ends in `.txt` so the name cannot be what makes a text body text: the `Content-Type` must.
fn serve(content_type: &str, status: &str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/note.txt", listener.local_addr().unwrap());
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(body.as_bytes());
            let _ = socket.flush();
        }
    });
    url
}

/// Answers every request with a 302 to `to`, and returns its URL.
fn redirect(to: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/out", listener.local_addr().unwrap());
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.flush();
        }
    });
    url
}

#[test]
fn a_fetched_page_names_the_url_it_came_from_after_redirects() {
    // F3: the startup target and a restored tab build their document from this, so it is the origin the
    // page's scripts, storage and cookies belong to.
    let landed = serve("text/html", "200 OK", "<p>there</p>");
    let asked = redirect(landed.clone());
    assert_ne!(asked, landed);
    let fetched = fetch_page(&asked).expect("the redirect is followed");
    assert!(fetched.html.contains("<p>there</p>"), "{}", fetched.html);
    assert_eq!(fetched.final_url, landed);

    // A page with no redirect is its own final URL.
    assert_eq!(fetch_page(&landed).expect("loads").final_url, landed);
}

#[test]
fn a_saved_session_round_trips_in_order() {
    let home = home("round-trip");
    let session = Session::for_data_home(&home);
    let urls = vec![
        "https://a.example/".to_owned(),
        "https://b.example/page?q=1".to_owned(),
    ];
    session.save(&urls);
    assert_eq!(session.load(), urls);

    // Atomic: the finished file is the only one left, never the temp file it was written through.
    let names: Vec<String> = std::fs::read_dir(home.join("meowrust"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session".to_owned()], "{names:?}");
}

#[test]
fn an_empty_or_missing_file_is_no_session() {
    let home = home("empty");
    let session = Session::for_data_home(&home);
    // Missing entirely.
    assert!(session.load().is_empty());
    // Present but empty.
    std::fs::create_dir_all(home.join("meowrust")).unwrap();
    std::fs::write(session.path().expect("a data home"), b"").unwrap();
    assert!(session.load().is_empty());
    // Saving nothing removes the file, so a launch with no tabs opens the start page.
    session.save(&[]);
    assert!(!session.path().expect("a data home").exists());
}

/// A page can navigate a tab to a URL as large as `nav::MAX_URL_BYTES` (2 MiB) and a window holds
/// `MAX_OPEN_TABS` (64) of them, so the saved tab list alone can describe 128 MiB. Past
/// `SESSION_MAX_BYTES` a save keeps the tabs that fit and the file stays bounded.
#[test]
fn a_session_over_the_cap_writes_no_more_than_the_cap() {
    let home = home("cap-save");
    let session = Session::for_data_home(&home);
    let pad = "x".repeat(8000);
    let urls: Vec<String> = (0..MAX_OPEN_TABS + 16)
        .map(|n| format!("https://t{n}.example/{pad}"))
        .collect();
    session.save(&urls);

    let path = session.path().expect("a data home");
    let len = std::fs::metadata(path).expect("a saved session").len();
    assert!(
        len <= SESSION_MAX_BYTES as u64,
        "the session file is {len} bytes, over {SESSION_MAX_BYTES}"
    );
    let loaded = session.load();
    assert_eq!(
        loaded.as_slice(),
        &urls[..loaded.len()],
        "the tabs kept are the first ones, in order"
    );
    assert!(loaded.len() < urls.len(), "the list was written whole");
}

/// The save's bytes are shared by every tab, so a URL that spends nearly all of them must lose only
/// its own restore: one page can navigate a tab to a URL of `nav::MAX_URL_BYTES` (2 MiB), and before
/// the per-URL cap it pushed every later tab out of the file, which the next save then overwrote.
#[test]
fn a_long_url_loses_only_its_own_tab() {
    let home = home("url-cap");
    let session = Session::for_data_home(&home);
    // Ten bytes under the whole budget: not even one short line fits beside it.
    let hostile = format!(
        "https://hostile.example/{}",
        "x".repeat(SESSION_MAX_BYTES - 34)
    );
    let urls = vec![
        hostile,
        "https://a.example/".to_owned(),
        "https://b.example/".to_owned(),
        "https://c.example/".to_owned(),
    ];
    session.save(&urls);
    assert_eq!(
        session.load(),
        vec![
            "https://a.example/".to_owned(),
            "https://b.example/".to_owned(),
            "https://c.example/".to_owned(),
        ],
        "a long URL took the other tabs' restore with it"
    );
}

/// A hand-edited or foreign file larger than the cap is not read whole at startup: only the whole
/// lines inside the first `SESSION_MAX_BYTES` are restored, so neither the rest of the file nor a URL
/// the cut made up reaches the window.
#[test]
fn a_session_file_over_the_cap_is_not_read_whole() {
    let home = home("cap-load");
    let session = Session::for_data_home(&home);
    std::fs::create_dir_all(home.join("meowrust")).unwrap();
    let line = "https://early.example/\n";
    let mut text = line.repeat(SESSION_MAX_BYTES / line.len() + 1);
    text.push_str("https://late.example/\n");
    std::fs::write(session.path().expect("a data home"), &text).unwrap();

    let loaded = session.load();
    assert!(
        loaded.iter().all(|url| url == "https://early.example/"),
        "a URL past the cap or cut by it was restored: {loaded:?}"
    );
    assert!(loaded.len() <= SESSION_MAX_BYTES / line.len());
}

#[test]
fn a_corrupt_file_is_no_session() {
    let home = home("corrupt");
    let session = Session::for_data_home(&home);
    std::fs::create_dir_all(home.join("meowrust")).unwrap();

    // Not text at all: unreadable, so there is nothing to reopen.
    std::fs::write(session.path().expect("a data home"), b"\xff\xfe\x00garbage").unwrap();
    assert!(session.load().is_empty());

    // Text, but not a session: every line that is not an http(s) URL is dropped, and a NUL or a
    // local path is never handed to the window.
    std::fs::write(
        session.path().expect("a data home"),
        "not a url\nfile:///etc/passwd\nmeow://start\njavascript:alert(1)\nhttps://ok.example/\n\x00\n",
    )
    .unwrap();
    assert_eq!(session.load(), vec!["https://ok.example/".to_owned()]);
}

#[test]
fn a_restored_text_body_stays_text_and_the_markup_in_it_stays_inert() {
    // batch-6 T3: the tab showed this body as text when it was saved. Reopening it must show the same
    // escaped text, not a document in that site's origin where `<script>` in it runs.
    let url = serve(
        "text/plain; charset=utf-8",
        "200 OK",
        "<script>alert(1)</script>\nhello",
    );
    let fetched = fetch_page(&url).expect("the tab loads");
    assert!(!fetched.page, "a text/plain body is not a page");
    assert!(fetched.html.contains("<pre"), "{}", fetched.html);
    assert!(
        !fetched.html.contains("<script>"),
        "the body's markup must not become markup: {}",
        fetched.html
    );
    assert!(fetched.html.contains("&lt;script&gt;"), "{}", fetched.html);
}

#[test]
fn a_restored_image_is_shown_as_an_image_not_parsed() {
    let url = serve("image/png", "200 OK", "not really a png");
    let fetched = fetch_page(&url).expect("the tab loads");
    assert!(!fetched.page, "an image is not a page");
    assert!(fetched.html.contains("<img src="), "{}", fetched.html);
    assert!(
        !fetched.html.contains("not really a png"),
        "the image bytes must not be parsed as text or markup: {}",
        fetched.html
    );
}

#[test]
fn a_restored_page_is_a_page_and_an_error_bodys_kind_is_what_decides() {
    let page = serve("text/html", "200 OK", "<title>ok</title><p>hi</p>");
    let fetched = fetch_page(&page).expect("the tab loads");
    assert!(fetched.page, "text/html is a page");
    assert_eq!(fetched.status, 200);
    assert!(fetched.html.contains("<p>hi</p>"), "{}", fetched.html);

    // F011/3: a 4xx/5xx body is shown only when it is a page, and the caller decides that from this
    // flag. A `text/plain` error body is not one, so the startup exits 1 and the restore drops the tab
    // rather than rendering its bytes as a document.
    let text = serve("text/plain", "404 Not Found", "<b>gone</b>");
    let fetched = fetch_page(&text).expect("the tab loads");
    assert!(!fetched.page, "a text/plain error body is not a page");
    assert_eq!(fetched.status, 404);
    assert!(!fetched.html.contains("<b>gone</b>"), "{}", fetched.html);
}

#[test]
fn a_saved_tab_whose_fetch_failed_stays_in_the_queue_and_in_the_next_save() {
    let dir = home("offline");
    let session = Session::for_data_home(&dir);
    let saved = vec![
        "http://127.0.0.1:1/a".to_owned(),
        "http://127.0.0.1:1/b".to_owned(),
    ];
    session.save(&saved);
    let mut pending = session.load();
    // The first page opened; the second could not be fetched.
    meow_shell::session::landed(&mut pending, &saved[0], true);
    meow_shell::session::landed(&mut pending, &saved[1], false);
    assert_eq!(pending, vec![saved[1].clone()]);
    session.save(&pending);
    assert_eq!(session.load(), vec![saved[1].clone()]);
}

#[test]
fn a_lock_that_cannot_be_taken_says_why_and_the_session_is_read_only() {
    let dir = home("lockfail");
    std::fs::create_dir_all(&dir).unwrap();
    // `meowrust` is a file, so the session directory cannot be created under it.
    std::fs::write(dir.join("meowrust"), "x").unwrap();
    let mut session = Session::for_data_home(&dir);
    assert!(session.try_own().is_none());
    let reason = session.lock_error().expect("a failure has a reason");
    assert!(reason.contains("cannot create"), "{reason}");
    session.save(&["http://example.com/".to_owned()]);
    assert!(
        session.load().is_empty(),
        "a read-only session saves nothing"
    );
}

#[test]
fn a_lock_another_instance_holds_is_not_an_error() {
    let dir = home("lockheld");
    let mut first = Session::for_data_home(&dir);
    let _lock = first.try_own().expect("the first instance owns it");
    let mut second = Session::for_data_home(&dir);
    assert!(second.try_own().is_none());
    assert!(second.lock_error().is_none());
}

/// Serialises the tests that change the process environment: they are the only readers of these two
/// variables in this binary, and `set_var` is `unsafe` in edition 2024 for exactly this reason.
static ENV: Mutex<()> = Mutex::new(());

/// Run `body` in `cwd` with `XDG_DATA_HOME`, `XDG_STATE_HOME` and `HOME` set to the given values (or
/// removed when `None`), then put the working directory and all three variables back. A panicking body
/// fails the test anyway; the restore keeps the other tests unaffected until then.
fn with_environment(
    cwd: &Path,
    xdg: Option<&OsStr>,
    state: Option<&OsStr>,
    home_value: Option<&OsStr>,
    body: impl FnOnce(),
) {
    let previous_cwd = std::env::current_dir().expect("a working directory");
    let previous_xdg = std::env::var_os("XDG_DATA_HOME");
    let previous_state = std::env::var_os("XDG_STATE_HOME");
    let previous_home = std::env::var_os("HOME");
    std::fs::create_dir_all(cwd).unwrap();
    std::env::set_current_dir(cwd).unwrap();
    // SAFETY: setting the environment is `unsafe` in edition 2024 because a concurrent reader is a data
    // race. The tests that read `XDG_DATA_HOME`/`XDG_STATE_HOME`/`HOME` in this binary take [`ENV`], and
    // no other test here resolves them; the same reasoning as `main.rs`'s `remove_var`.
    unsafe {
        match xdg {
            Some(value) => std::env::set_var("XDG_DATA_HOME", value),
            None => std::env::remove_var("XDG_DATA_HOME"),
        }
        match state {
            Some(value) => std::env::set_var("XDG_STATE_HOME", value),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
        match home_value {
            Some(value) => std::env::set_var("HOME", value),
            None => std::env::remove_var("HOME"),
        }
    }
    body();
    let _ = std::env::set_current_dir(previous_cwd);
    unsafe {
        match previous_xdg {
            Some(value) => std::env::set_var("XDG_DATA_HOME", value),
            None => std::env::remove_var("XDG_DATA_HOME"),
        }
        match previous_state {
            Some(value) => std::env::set_var("XDG_STATE_HOME", value),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
        match previous_home {
            Some(value) => std::env::set_var("HOME", value),
            None => std::env::remove_var("HOME"),
        }
    }
}

/// The names directly under `dir`, sorted, so a test can say what appeared there.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// With no absolute home there is nowhere to persist the profile: the session and the store become
/// inert, and nothing appears under the directory the browser was started in (the old `.` fallback
/// wrote `./meowrust` here).
#[test]
fn with_no_home_nothing_is_written_under_the_working_directory() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cwd = home("no-home-cwd");
    with_environment(&cwd, None, None, None, || {
        let mut session = Session::new();
        assert!(
            session.try_own().is_none(),
            "with no data home there is no session to own"
        );
        assert!(
            session.lock_error().is_none(),
            "an absent data home is not an error to report"
        );
        session.save(&["https://a.example/".to_owned()]);
        assert!(
            session.load().is_empty(),
            "a disabled session saves nothing"
        );

        let store = Store::new();
        store.record_visit("https://a.example/", "a");
        store.bookmark("https://a.example/", "a");
        assert!(store.history().is_empty());
        assert!(store.bookmarks().is_empty());

        assert_eq!(
            entries(Path::new(".")),
            Vec::<String>::new(),
            "nothing lands in the working directory"
        );
    });
}

/// A relative `XDG_DATA_HOME` is ignored as the XDG spec says: with no `HOME` either, there is no data
/// home, so the same inert profile and the same clean working directory.
#[test]
fn a_relative_xdg_data_home_is_ignored() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cwd = home("relative-xdg");
    with_environment(&cwd, Some(OsStr::new("relative/data")), None, None, || {
        let mut session = Session::new();
        assert!(session.try_own().is_none());
        assert!(session.lock_error().is_none());
        session.save(&["https://a.example/".to_owned()]);
        assert!(session.load().is_empty());

        let store = Store::new();
        store.record_visit("https://a.example/", "a");
        store.bookmark("https://a.example/", "a");
        assert!(store.history().is_empty());
        assert!(store.bookmarks().is_empty());
        assert_eq!(
            entries(Path::new(".")),
            Vec::<String>::new(),
            "a relative XDG_DATA_HOME must not move the profile into the working directory"
        );
    });
}

/// A relative `HOME` counts as unset, for the same reason.
#[test]
fn a_relative_home_counts_as_unset() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cwd = home("relative-home");
    with_environment(&cwd, None, None, Some(OsStr::new("relative-home")), || {
        let mut session = Session::new();
        assert!(session.try_own().is_none());
        assert!(session.lock_error().is_none());
        session.save(&["https://a.example/".to_owned()]);
        assert!(session.load().is_empty());

        let store = Store::new();
        store.record_visit("https://a.example/", "a");
        store.bookmark("https://a.example/", "a");
        assert!(store.history().is_empty());
        assert!(store.bookmarks().is_empty());
        assert_eq!(
            entries(Path::new(".")),
            Vec::<String>::new(),
            "a relative HOME must not move the profile into the working directory"
        );
    });
}

/// An absolute `HOME` is still the data home: the session, history and bookmarks land under
/// `~/.local/share/meowrust` exactly as before.
#[test]
fn an_absolute_home_still_gets_the_history_bookmarks_and_session() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = home("absolute-home");
    let cwd = root.join("cwd");
    with_environment(&cwd, None, None, Some(root.as_os_str()), || {
        let session = Session::new();
        session.save(&["https://a.example/".to_owned()]);
        let data = root.join(".local/share/meowrust");
        assert_eq!(
            std::fs::read_to_string(data.join("session")).unwrap(),
            "https://a.example/\n"
        );

        let store = Store::new();
        store.record_visit("https://a.example/", "a");
        store.bookmark("https://a.example/", "b");
        assert!(data.join("history.tsv").is_file());
        assert!(data.join("bookmarks.tsv").is_file());
        assert_eq!(
            entries(&cwd),
            Vec::<String>::new(),
            "the working directory stays empty when there is a real data home"
        );
    });
}

/// A navigator for a tab that will only be given a URL, with no downloads directory to resolve.
fn tab_nav(cwd: &TmpDir) -> Navigator {
    Navigator::without_downloads(cwd.path().to_path_buf())
}

/// Open a restored URL the way the shell does: the live tab cap refuses it.
fn open_restored(tabs: &mut Tabs<()>, url: &str, cwd: &TmpDir) -> bool {
    if tabs.is_full() {
        return false;
    }
    let mut nav = tab_nav(cwd);
    nav.start(url);
    tabs.open(nav, (), url.to_owned());
    true
}

/// 5262006 after-promotion 3: a restore refused at the live tab cap had already taken its URL out of the
/// saved queue, so the next save wrote a session without that tab and the address was gone for good. The
/// shell's `poll_restore` lives in the binary, so this holds the rule it must keep — a URL leaves the
/// queue only once its tab is really open (`Tabs::is_full` decides, and `landed` is passed that result)
/// — against the primitives it uses: `Tabs`, `landed`, and `Session`.
#[test]
fn a_restored_tab_refused_at_the_cap_keeps_its_url_for_the_next_save() {
    let dir = home("restore-cap");
    let session = Session::for_data_home(&dir);
    let one = "https://one.example/".to_owned();
    let two = "https://two.example/".to_owned();
    session.save(&[one.clone(), two.clone()]);
    let mut pending = session.load();
    assert_eq!(pending, vec![one.clone(), two.clone()]);

    // A window already at MAX_OPEN_TABS: the restore's open is refused.
    let mut tabs: Tabs<()> = Tabs::new(tab_nav(&dir), "start".into());
    while tabs.len() < MAX_OPEN_TABS {
        let mut nav = tab_nav(&dir);
        nav.start(&format!("https://t{}.example/", tabs.len()));
        tabs.open(nav, (), format!("T{}", tabs.len()));
    }
    assert!(tabs.is_full());
    let opened = open_restored(&mut tabs, &one, &dir);
    landed(&mut pending, &one, opened);
    assert!(!opened, "the tab cap refuses the restored tab");
    assert_eq!(
        pending,
        vec![one.clone(), two.clone()],
        "a refused restore keeps its URL in the queue"
    );
    assert_eq!(tabs.len(), MAX_OPEN_TABS, "no tab was added");

    // The next save still lists it, after the tabs' own URLs.
    let mut urls = tabs.restore_urls();
    urls.extend(pending.clone());
    session.save(&urls);
    assert!(
        session.load().ends_with(&[one.clone(), two.clone()]),
        "{:?}",
        session.load()
    );

    // Once the tabs are closed (the cap frees), the queue is written as it stands and a fresh window
    // restores everything in order, the refused URL included.
    while tabs.len() > 1 {
        assert!(tabs.close(|_| ()));
    }
    let left: Vec<String> = tabs
        .restore_urls()
        .into_iter()
        .chain(pending.clone())
        .collect();
    session.save(&left);
    let saved_again = session.load();
    assert!(
        saved_again.ends_with(&[one.clone(), two.clone()]),
        "{saved_again:?}"
    );

    let mut fresh: Tabs<()> = Tabs::new(tab_nav(&dir), "start".into());
    let mut queue = saved_again;
    while let Some(url) = queue.first().cloned() {
        let opened = open_restored(&mut fresh, &url, &dir);
        landed(&mut queue, &url, opened);
        assert!(opened, "{url} opens into the freed window");
    }
    assert!(queue.is_empty());
    assert!(fresh.restore_urls().ends_with(&[one, two]));
}

/// 891f99e review 3: `landed` removed every copy of the URL from the queue, so a session saved with the
/// same address twice (two tabs on one page) lost its second tab the moment the first one opened, and the
/// next save wrote a session without it — the tab was gone after the restart. One open tab claims one
/// saved URL.
#[test]
fn a_session_with_the_same_url_twice_keeps_its_second_tab_when_the_first_opens() {
    let dir = home("restore-dup");
    let session = Session::for_data_home(&dir);
    let url = "https://same.example/".to_owned();
    let other = "https://other.example/".to_owned();
    session.save(&[url.clone(), other.clone(), url.clone()]);
    let mut pending = session.load();
    assert_eq!(pending, vec![url.clone(), other.clone(), url.clone()]);

    let mut tabs: Tabs<()> = Tabs::new(tab_nav(&dir), "start".into());
    let opened = open_restored(&mut tabs, &url, &dir);
    assert!(opened);
    landed(&mut pending, &url, opened);
    assert_eq!(
        pending,
        vec![other.clone(), url.clone()],
        "one open tab took both copies of its address out of the queue"
    );

    // The next save still lists two tabs for that address, so a restart restores both.
    let mut urls = tabs.restore_urls();
    urls.extend(pending.clone());
    session.save(&urls);
    let saved = session.load();
    assert_eq!(
        saved.iter().filter(|saved| **saved == url).count(),
        2,
        "{saved:?}"
    );
}

/// S1's rule for every writer of profile data (5778ae3 follow-up): with no absolute `HOME` and no
/// absolute `XDG_DATA_HOME`/`XDG_STATE_HOME` there is no crash directory, no screenshot directory and
/// no storage directory, so a panic report, a screenshot path and a `localStorage` write all leave the
/// working directory — and every other directory they could fall back to — untouched.
fn assert_the_profile_stays_out_of(cwd: &Path) {
    let (crashes, pictures, data) = (
        meow_shell::crash::crashes_dir(),
        meow_shell::screenshot::pictures_dir(),
        meow_shell::store::data_home(),
    );
    let report = meow_shell::crash::record("a test panic", None);
    // The shell points `localStorage` at the profile's storage directory on the window thread at
    // startup; with no absolute data home that is `None`, which must leave storage a no-op.
    meow_shell::store::use_profile_storage();
    let _doc = meow_shell::build_document(
        "<script>localStorage.setItem('k','v')</script>",
        "https://a.test/",
        None,
    );
    let landed = entries(cwd);
    eprintln!(
        "crashes={crashes:?} pictures={pictures:?} data={data:?} report={report:?} cwd={landed:?}"
    );
    assert_eq!(crashes, None, "a crash directory without an absolute home");
    assert_eq!(
        pictures, None,
        "a screenshot directory without an absolute home"
    );
    assert_eq!(data, None, "a data home without an absolute home");
    assert_eq!(report, None, "a report written with nowhere to put it");
    assert_eq!(
        landed,
        Vec::<String>::new(),
        "the working directory stays empty"
    );
}

/// A relative `HOME` counts as unset for the crash report, the screenshot and storage alike (5778ae3
/// follow-up): the crash report used to take it, and the screenshot took any `HOME` at all.
#[test]
fn a_relative_home_leaves_the_crash_report_screenshot_and_storage_in_no_directory() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = home("profile-dirs-relative-home");
    let cwd = root.join("cwd");
    with_environment(&cwd, None, None, Some(OsStr::new("relative-home")), || {
        assert_the_profile_stays_out_of(&cwd);
    });
}

/// A relative `XDG_DATA_HOME` is ignored for storage too: meow-js used to take a non-empty one and put
/// the origin files under the working directory.
#[test]
fn a_relative_xdg_data_home_leaves_storage_in_no_directory() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = home("profile-dirs-relative-xdg");
    let cwd = root.join("cwd");
    with_environment(&cwd, Some(OsStr::new("relative/data")), None, None, || {
        assert_the_profile_stays_out_of(&cwd);
    });
}

/// An empty `HOME` is no home: `PathBuf::from("").join("Pictures")` is the relative `Pictures`, which
/// is the working directory.
#[test]
fn an_empty_home_is_no_home() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = home("profile-dirs-empty-home");
    let cwd = root.join("cwd");
    with_environment(&cwd, None, None, Some(OsStr::new("")), || {
        assert_the_profile_stays_out_of(&cwd);
    });
}

/// The regression the rule must not cost: an absolute `HOME` still lands each writer where it lands
/// today — reports and pictures under `HOME`, storage under `~/.local/share/meowrust/storage`.
#[test]
fn an_absolute_home_still_lands_the_crash_report_screenshot_and_storage_where_they_do_today() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = home("profile-dirs-absolute");
    let data = root.join("home");
    let cwd = root.join("cwd");
    with_environment(&cwd, None, None, Some(data.as_os_str()), || {
        let share = data.join(".local/share");
        let state = data.join(".local/state");
        assert_eq!(meow_shell::store::data_home(), Some(share.clone()));
        assert_eq!(
            meow_shell::crash::crashes_dir(),
            Some(state.join("meowrust/crashes"))
        );
        assert_eq!(
            meow_shell::screenshot::pictures_dir(),
            Some(data.join("Pictures"))
        );
        let report =
            meow_shell::crash::record("a test panic", None).expect("a report under the state home");
        assert!(
            report.starts_with(state.join("meowrust/crashes")),
            "{report:?}"
        );
        meow_shell::store::use_profile_storage();
        let _doc = meow_shell::build_document(
            "<script>localStorage.setItem('k','v')</script>",
            "https://a.test/",
            None,
        );
        assert_eq!(
            entries(&share.join("meowrust/storage")).len(),
            1,
            "one origin's storage file, in the data home"
        );
        assert_eq!(
            entries(&cwd),
            Vec::<String>::new(),
            "the working directory stays empty"
        );
    });
}

/// The permission bits of `path`, with the file-type bits masked off.
#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .permissions()
        .mode()
        & 0o777
}

/// Every part of the profile is private: the directories this shell creates are 0700 and every file it
/// writes is 0600, whatever the process umask is. History and bookmarks hold every URL and title
/// visited, the session holds every open tab, and a crash report holds the panic message, its location
/// and the tab list — the default umask of 022 left all of them readable by every local user.
#[cfg(unix)]
#[test]
fn the_profile_files_and_directories_are_private() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = home("profile-perms");
    let data = root.join("home");
    let cwd = root.join("cwd");
    with_environment(&cwd, None, None, Some(data.as_os_str()), || {
        let session = Session::new();
        session.save(&["https://a.example/".to_owned()]);
        let store = Store::new();
        store.record_visit("https://a.example/", "a");
        store.bookmark("https://a.example/", "b");
        let report =
            meow_shell::crash::record("a test panic", None).expect("a report under the state home");

        let share = data.join(".local/share/meowrust");
        let state = data.join(".local/state/meowrust");
        assert_eq!(mode(&share), 0o700, "the data directory is 0700");
        assert_eq!(mode(&state), 0o700, "the state directory is 0700");
        assert_eq!(
            mode(&state.join("crashes")),
            0o700,
            "the crash directory is 0700"
        );
        for path in [
            share.join("history.tsv"),
            share.join("bookmarks.tsv"),
            share.join("session"),
            report,
        ] {
            assert_eq!(
                mode(&path) & 0o077,
                0,
                "{} is readable by another local user",
                path.display()
            );
        }
    });
}

/// 167ec67's after-promotion 2, through the entry point the shell calls at startup: a profile written
/// before the 0600/0700 rule is tightened — history is append-only, so nothing else would ever fix it —
/// and a file in the same directory that the profile does not own is left alone.
#[cfg(unix)]
#[test]
fn starting_up_tightens_a_profile_written_before_the_private_modes() {
    use std::os::unix::fs::PermissionsExt as _;
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = TmpDir::new("tighten");
    let data = root.join("data");
    let state = root.join("state");
    let profile = data.join("meowrust");
    let storage = profile.join("storage");
    let crashes = state.join("meowrust/crashes");
    let mode = |path: &Path| {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    };
    for dir in [&profile, &storage, &crashes] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let history = profile.join("history.tsv");
    let store = storage.join("https%3A%2F%2Fa.example.json");
    let report = crashes.join("2026-12-12T00-00-00Z.txt");
    let foreign = profile.join("notes.txt");
    for file in [&history, &store, &report, &foreign] {
        std::fs::write(file, "x").unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    with_environment(
        &root,
        Some(data.as_os_str()),
        Some(state.as_os_str()),
        Some(root.as_os_str()),
        meow_shell::store::use_profile_storage,
    );

    assert_eq!(mode(&history), 0o600, "the history stayed readable");
    assert_eq!(
        mode(&store),
        0o600,
        "the localStorage store stayed readable"
    );
    assert_eq!(mode(&report), 0o600, "the crash report stayed readable");
    assert_eq!(mode(&profile), 0o700, "the data directory stayed listable");
    assert_eq!(
        mode(&storage),
        0o700,
        "the storage directory stayed listable"
    );
    assert_eq!(mode(&crashes), 0o700, "the crash directory stayed listable");
    assert_eq!(mode(&foreign), 0o644, "a file the profile does not own");
}

/// The credentials in an address reach the server as ureq's `Authorization: Basic` header (D158), so
/// they must never reach a file or a title: the URL a document records is the URL without userinfo.
/// The same address without credentials is recorded just as before, and a redirect that carries
/// userinfo is cleaned at the same point.
#[test]
fn credentials_in_a_url_are_never_recorded_or_shown() {
    let _serial = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = home("userinfo");
    let data = root.join("home");
    let cwd = root.join("cwd");
    with_environment(
        &cwd,
        Some(data.join(".local/share").as_os_str()),
        Some(data.join(".local/state").as_os_str()),
        Some(data.as_os_str()),
        || {
            let store = Store::new();
            let session = Session::new();
            let state = data.join(".local/state/meowrust");

            // The startup target, recorded the way the shell records its first page.
            let mut nav = tab_nav(&root);
            nav.start("https://user:pass@host.test/p");
            let clean = nav.current().unwrap().as_str().to_owned();
            let tabs: Tabs<()> = Tabs::new(nav, clean.clone());
            store.record_visit(&clean, "a page");
            store.bookmark(&clean, "a page");
            session.save(&tabs.restore_urls());
            meow_shell::crash::remember(&tabs.urls());
            let report = meow_shell::crash::record("a test panic", None).expect("a report");
            assert!(report.starts_with(state.join("crashes")));

            // A redirect whose Location carries userinfo: what lands is what gets recorded.
            let landed = serve("text/html", "200 OK", "<title>ok</title><p>hi</p>");
            let asked = redirect(landed.replacen("http://", "http://user:pass@", 1));
            let mut nav = tab_nav(&root);
            let page = nav.enter(&asked);
            assert!(!page.failed, "{}", page.html);
            assert!(!page.url.contains("pass@"), "{}", page.url);
            store.record_visit(&page.url, "redirected");

            // The same address without credentials is recorded exactly as today.
            let mut plain = tab_nav(&root);
            plain.start("https://host.test/p");
            store.record_visit(plain.current().unwrap().as_str(), "plain");
            assert_eq!(store.history()[0].url, "https://host.test/p");

            let share = data.join(".local/share/meowrust");
            for path in [
                share.join("history.tsv"),
                share.join("bookmarks.tsv"),
                share.join("session"),
                report,
            ] {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains("pass@"), "{}: {text}", path.display());
            }
            assert!(!tabs.title().contains("pass@"), "{}", tabs.title());
            assert_eq!(session.load(), vec!["https://host.test/p".to_owned()]);
        },
    );
}

/// Give `path` an explicit modification time, so the comparison under test does not depend on how
/// fast two writes landed.
fn set_time(path: &Path, at: SystemTime) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_times(std::fs::FileTimes::new().set_modified(at))
        .unwrap();
}

fn two_tabs() -> Vec<String> {
    vec![
        "https://one.example/".to_owned(),
        "https://two.example/".to_owned(),
    ]
}

/// ALPHA item 6: whether a launch reopens the last run's tabs was `main.rs`'s own inline code. It is
/// one decision now ([`Session::launch_restore`]), and these hold it to the branches `main` had.
#[test]
fn a_clean_session_reopens_its_tabs_in_order() {
    let dir = home("launch-clean");
    let session = Session::for_data_home(&dir);
    let urls = two_tabs();
    session.save(&urls);
    let launch = session.launch_restore(true, false, false);
    assert_eq!(
        launch.tabs, urls,
        "every saved tab reopens, in the order it was saved"
    );
    assert!(!launch.warn, "a clean session has nothing to warn about");
}

/// A crash report written after the session was saved is the run that died on one of those tabs:
/// reopening them would repeat it, so none reopens and the title says why.
#[test]
fn a_newer_crash_report_reopens_none_and_says_so() {
    let dir = home("launch-crash");
    let session = Session::for_data_home(&dir);
    let crashes = dir.path().join("crashes");
    std::fs::create_dir_all(&crashes).unwrap();
    session.save(&two_tabs());
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let report = crashes.join("2026-12-10T19-34-12Z.txt");
    std::fs::write(&report, "a report").unwrap();
    set_time(session.path().expect("a data home"), base);
    set_time(&report, base + Duration::from_secs(20));
    assert!(
        session.after_crash_in(&crashes),
        "the report is newer than the save"
    );

    let launch = session.launch_restore(true, true, false);
    assert!(
        launch.tabs.is_empty(),
        "none of the dead run's tabs reopens"
    );
    assert!(launch.warn, "the title says the tabs stayed closed");
}

/// F6: another instance holds the lock and owns the session, so this launch reopens nothing of it.
#[test]
fn a_non_owner_reopens_none() {
    let dir = home("launch-owner");
    let session = Session::for_data_home(&dir);
    session.save(&two_tabs());
    let launch = session.launch_restore(false, false, false);
    assert!(launch.tabs.is_empty(), "the owner's tabs are the owner's");
    assert!(!launch.warn, "a second window has nothing to report");
}

/// A saved list longer than a window could ever hold is trimmed to the live cap: a hand-edited or
/// older file cannot make a launch queue more tabs than [`MAX_OPEN_TABS`].
#[test]
fn a_saved_list_past_the_tab_cap_is_trimmed() {
    let dir = home("launch-cap");
    let session = Session::for_data_home(&dir);
    let urls: Vec<String> = (0..MAX_OPEN_TABS + 16)
        .map(|n| format!("https://t{n}.example/"))
        .collect();
    session.save(&urls);
    let launch = session.launch_restore(true, false, false);
    assert_eq!(
        launch.tabs,
        urls[..MAX_OPEN_TABS].to_vec(),
        "the live cap is where the list stops"
    );
}
