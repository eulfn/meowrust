//! Cookies kept across restarts (Saved cookies outlive the run): the shell points the network crate at
//! the profile's cookie file once, the persistent cookies in it are loaded (expired ones dropped), and the
//! jar's persistent cookies are written back atomically when they change, never its session cookies. A
//! corrupt file means starting with an empty jar, never a crash.
//!
//! The jar and the cookie directory are process-wide, so this file is a binary of its own and its tests
//! take one lock: each points the directory at a folder of its own and names its own cookies.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

mod common;
use common::TmpDir;

type Seen = Arc<Mutex<Vec<String>>>;

/// The file `set_cookie_dir`'s folder holds.
const FILE: &str = "cookies.tsv";

fn serialized() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Serves every request on `ip` with `respond(path)` and records each request head.
fn serve_on(ip: &str, respond: impl Fn(&str) -> String + Send + 'static) -> (String, Seen) {
    let listener = TcpListener::bind((ip, 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let response = respond(&path);
            log.lock().unwrap().push(head);
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, seen)
}

fn ok(extra_headers: &str) -> String {
    format!("HTTP/1.1 200 OK\r\n{extra_headers}Content-Length: 2\r\nConnection: close\r\n\r\nok")
}

/// The `Cookie` header of the last request whose path starts with `path`, or `""`.
fn cookie_sent(seen: &Seen, path: &str) -> String {
    let seen = seen.lock().unwrap();
    let head = seen
        .iter()
        .rev()
        .find(|head| {
            head.split_whitespace()
                .nth(1)
                .is_some_and(|p| p.starts_with(path))
        })
        .unwrap_or_else(|| panic!("{path} was not requested"));
    head.lines()
        .find(|line| line.to_ascii_lowercase().starts_with("cookie:"))
        .map(|line| line["cookie:".len()..].trim().to_owned())
        .unwrap_or_default()
}

/// The cookie file as text, or `""` when there is none yet.
fn saved(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join(FILE)).unwrap_or_default()
}

/// A persistent cookie in the file is sent after a restart; one whose expiry has passed is dropped on
/// load, and a session cookie that found its way into the file is not loaded either.
#[test]
fn a_saved_cookie_is_sent_after_a_restart_and_an_expired_one_is_not() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-load");
    let (base, seen) = serve_on("127.0.0.1", |_| ok(""));
    std::fs::write(
        dir.join(FILE),
        "# meowrust cookies 1\n\
         127.0.0.1\t/load-case\tcl_keep=1; Path=/load-case; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n\
         127.0.0.1\t/load-case\tcl_stale=1; Path=/load-case; Expires=Sat, 01 Jan 2000 00:00:00 GMT\n\
         127.0.0.1\t/load-case\tcl_session=1; Path=/load-case\n",
    )
    .unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::fetch(&format!("{base}/load-case/me")).unwrap();
    meow_net::set_cookie_dir(None);
    let sent = cookie_sent(&seen, "/load-case/me");
    assert!(
        sent.contains("cl_keep=1"),
        "the saved cookie was not loaded: {sent:?}"
    );
    assert!(
        !sent.contains("cl_stale"),
        "an expired cookie was loaded: {sent:?}"
    );
    assert!(
        !sent.contains("cl_session"),
        "a session cookie was loaded: {sent:?}"
    );
}

/// A persistent cookie a server sets is written to the file, with its `Max-Age` turned into the absolute
/// expiry it stands for, while a session cookie never is; the write goes through a temporary file that
/// does not stay behind. Without an explicit save, the debounced writer still gets there.
#[test]
fn only_persistent_cookies_are_saved_and_the_save_is_debounced() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-save");
    let (base, _) = serve_on("127.0.0.1", |path| {
        if path.starts_with("/save-case/login") {
            ok("Set-Cookie: cs_keep=1; Path=/save-case; Max-Age=3600\r\n\
                Set-Cookie: cs_session=1; Path=/save-case\r\n\
                Set-Cookie: cs_flags=1; Path=/save-case; Max-Age=3600; HttpOnly; Secure\r\n")
        } else {
            ok("")
        }
    });
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::fetch(&format!("{base}/save-case/login")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !saved(&dir).contains("cs_keep=1") {
        assert!(
            Instant::now() < deadline,
            "the debounced save never wrote the cookie"
        );
        thread::sleep(Duration::from_millis(50));
    }
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    let file = saved(&dir);
    assert!(file.starts_with("# meowrust cookies 2\n"), "{file}");
    let keep = file
        .lines()
        .find(|line| line.contains("cs_keep=1"))
        .expect("the persistent cookie");
    assert!(
        keep.contains("Expires="),
        "the expiry was not made absolute: {keep}"
    );
    assert!(
        !keep.contains("Max-Age"),
        "a relative Max-Age was saved: {keep}"
    );
    let flags = file
        .lines()
        .find(|line| line.contains("cs_flags=1"))
        .expect("the flagged cookie");
    assert!(
        flags.contains("HttpOnly") && flags.contains("Secure"),
        "{flags}"
    );
    assert!(
        !file.contains("cs_session"),
        "a session cookie was saved: {file}"
    );
    let left: Vec<_> = std::fs::read_dir(&*dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        left,
        vec![FILE.to_owned()],
        "a temporary file stayed behind"
    );
}

/// A file that is not text is logged and set aside: the jar starts empty, the browser keeps working, the
/// next save writes a good file, and the damaged one is still there for a person to recover.
#[test]
fn a_corrupt_file_starts_an_empty_jar_and_is_set_aside() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-corrupt");
    let damaged = b"\xff\xfe not a cookie file\n\0\0\0";
    std::fs::write(dir.join(FILE), damaged).unwrap();
    let (base, seen) = serve_on("127.0.0.1", |path| {
        if path.starts_with("/corrupt-case/login") {
            ok("Set-Cookie: cc_keep=1; Path=/corrupt-case; Max-Age=3600\r\n")
        } else {
            ok("")
        }
    });
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::fetch(&format!("{base}/corrupt-case/login")).unwrap();
    meow_net::fetch(&format!("{base}/corrupt-case/me")).unwrap();
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert_eq!(cookie_sent(&seen, "/corrupt-case/me"), "cc_keep=1");
    let file = saved(&dir);
    assert!(file.starts_with("# meowrust cookies 2\n"), "{file:?}");
    assert!(file.contains("cc_keep=1"), "{file:?}");
    assert_eq!(
        std::fs::read(dir.join(format!("{FILE}.bak"))).unwrap_or_default(),
        damaged,
        "the damaged file was not kept"
    );
}

/// One damaged letter in the header, or a file over the size limit, is not a reason to destroy the
/// cookies in it: both are set aside like a file from another version.
#[test]
fn a_file_with_a_damaged_header_or_over_the_limit_is_set_aside() {
    let _one = serialized();
    let line = "127.0.0.1\t/\tkept=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let over_the_limit = format!(
        "# meowrust cookies 2\n{}",
        line.repeat((8 << 20) / line.len() + 1)
    );
    for original in [format!("# meowrvst cookies 2\n{line}"), over_the_limit] {
        let dir = TmpDir::new("cookie-damaged");
        std::fs::write(dir.join(FILE), &original).unwrap();
        meow_net::set_cookie_dir(Some(dir.to_path_buf()));
        meow_net::save_cookies_now();
        meow_net::set_cookie_dir(None);
        assert!(
            std::fs::read_to_string(dir.join(format!("{FILE}.bak")))
                .is_ok_and(|kept| kept == original),
            "a file of {} bytes was not kept",
            original.len()
        );
        assert!(saved(&dir).starts_with("# meowrust cookies 2\n"));
    }
}

/// A file whose header this build does not know is set aside as `cookies.tsv.bak` before the next save
/// can replace it, so cookies written by an older or newer build survive the first save.
#[test]
fn a_file_with_an_unknown_header_is_set_aside_before_the_save_replaces_it() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-unknown-header");
    let original = "# meowrust cookies 9\n\
                    127.0.0.1\t/\tunknown_header=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    std::fs::write(dir.join(FILE), original).unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert_eq!(
        std::fs::read_to_string(dir.join(format!("{FILE}.bak"))).unwrap(),
        original,
        "the original file was not kept"
    );
    assert!(saved(&dir).starts_with("# meowrust cookies 2\n"));
}

/// An empty (truncated) cookie file is not another build's cookies, so it is logged and replaced on
/// the next save without taking the `.bak` that holds another build's real cookies with it.
#[test]
fn an_empty_cookie_file_does_not_replace_an_existing_backup() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-empty-keeps-backup");
    let backup = "# meowrust cookies 9\n\
                  127.0.0.1\t/\tkept=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let bak = dir.join(format!("{FILE}.bak"));
    std::fs::write(&bak, backup).unwrap();
    std::fs::write(dir.join(FILE), "").unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert_eq!(
        std::fs::read_to_string(&bak).unwrap(),
        backup,
        "an empty cookie file overwrote the backup"
    );
    assert!(saved(&dir).starts_with("# meowrust cookies 2\n"));
}

/// A second file with an unknown header never replaces the first backup: that slot holds real saved
/// cookies, and on a full disk nothing is gained by losing them.
#[test]
fn a_second_unknown_header_file_keeps_the_first_backup() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-second-backup");
    let first = "# meowrust cookies 8\n\
                 127.0.0.1\t/\tfirst=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let second = "# meowrust cookies 9\n\
                  127.0.0.1\t/\tsecond=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let bak = dir.join(format!("{FILE}.bak"));
    std::fs::write(&bak, first).unwrap();
    std::fs::write(dir.join(FILE), second).unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert_eq!(
        std::fs::read_to_string(&bak).unwrap(),
        first,
        "a second unknown-header file overwrote the backup"
    );
}

/// `.bak` already holds one other-version file; the next one goes to a slot of its own, so neither
/// file's cookies are destroyed by the save that follows.
#[test]
fn a_second_other_version_file_is_set_aside_beside_the_first_backup() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-second-backup-slot");
    let first = "# meowrust cookies 8\n\
                 127.0.0.1\t/\tfirst=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let second = "# meowrust cookies 9\n\
                  127.0.0.1\t/\tsecond=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let bak = dir.join(format!("{FILE}.bak"));
    std::fs::write(&bak, first).unwrap();
    std::fs::write(dir.join(FILE), second).unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert_eq!(
        std::fs::read_to_string(&bak).unwrap(),
        first,
        "the second file replaced the first backup"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(format!("{FILE}.bak.1"))).unwrap_or_default(),
        second,
        "the second other-version file was destroyed by the next save"
    );
    assert!(saved(&dir).starts_with("# meowrust cookies 2\n"));
}

/// A third other-version file takes the next numbered slot, `.bak.2`, keeping both earlier backups
/// intact.
#[test]
fn a_third_other_version_file_is_set_aside_as_bak_2() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-third-backup-slot");
    let first = "# meowrust cookies 7\n\
                 127.0.0.1\t/\tfirst=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let second = "# meowrust cookies 8\n\
                  127.0.0.1\t/\tsecond=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let third = "# meowrust cookies 9\n\
                 127.0.0.1\t/\tthird=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let bak = dir.join(format!("{FILE}.bak"));
    let bak1 = dir.join(format!("{FILE}.bak.1"));
    let bak2 = dir.join(format!("{FILE}.bak.2"));
    std::fs::write(&bak, first).unwrap();
    std::fs::write(&bak1, second).unwrap();
    std::fs::write(dir.join(FILE), third).unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert_eq!(std::fs::read_to_string(&bak).unwrap(), first);
    assert_eq!(std::fs::read_to_string(&bak1).unwrap(), second);
    assert_eq!(
        std::fs::read_to_string(&bak2).unwrap_or_default(),
        third,
        "the third other-version file was destroyed by the next save"
    );
    assert!(saved(&dir).starts_with("# meowrust cookies 2\n"));
}

/// Past the backup cap no existing backup is replaced or deleted, the live file is left where it
/// is — even an explicit save does not overwrite it this run — and a line is logged on stderr. The
/// load runs in a child process so its stderr can be read.
#[test]
fn past_the_backup_cap_no_backup_is_replaced_or_removed_and_a_line_is_logged() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-backup-cap");
    let first = "# meowrust cookies 7\n\
                 127.0.0.1\t/\tfirst=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let second = "# meowrust cookies 8\n\
                  127.0.0.1\t/\tsecond=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let third = "# meowrust cookies 9\n\
                 127.0.0.1\t/\tthird=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let latest = "# meowrust cookies 10\n\
                  127.0.0.1\t/\tlatest=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let bak = dir.join(format!("{FILE}.bak"));
    let bak1 = dir.join(format!("{FILE}.bak.1"));
    let bak2 = dir.join(format!("{FILE}.bak.2"));
    std::fs::write(&bak, first).unwrap();
    std::fs::write(&bak1, second).unwrap();
    std::fs::write(&bak2, third).unwrap();
    std::fs::write(dir.join(FILE), latest).unwrap();
    if let Some(path) = std::env::var_os("MEOW_COOKIE_BACKUP_CAP_DIR") {
        meow_net::set_cookie_dir(Some(std::path::PathBuf::from(path)));
        meow_net::save_cookies_now();
        meow_net::set_cookie_dir(None);
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "past_the_backup_cap_no_backup_is_replaced_or_removed_and_a_line_is_logged",
            "--nocapture",
        ])
        .env("MEOW_COOKIE_BACKUP_CAP_DIR", dir.as_os_str())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert!(child.status.success(), "the child load failed: {child:?}");
    let log = String::from_utf8_lossy(&child.stderr);
    assert!(
        log.contains("backups are already kept"),
        "nothing was logged past the cap: {log:?}"
    );
    assert_eq!(std::fs::read_to_string(&bak).unwrap(), first);
    assert_eq!(std::fs::read_to_string(&bak1).unwrap(), second);
    assert_eq!(std::fs::read_to_string(&bak2).unwrap(), third);
    assert_eq!(
        std::fs::read_to_string(dir.join(FILE)).unwrap(),
        latest,
        "the live file was moved or replaced past the cap"
    );
    let names: Vec<_> = std::fs::read_dir(&*dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 4, "an extra file was left behind: {names:?}");
}

/// A `.bak-1` an older build left counts as the second slot: the next other-version file takes
/// `.bak.2`, so a profile holding backups from both builds stays within the three kept.
#[test]
fn a_backup_named_by_an_older_build_counts_as_a_slot() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-legacy-backup-slot");
    let first = "# meowrust cookies 7\n\
                 127.0.0.1\t/\tfirst=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let second = "# meowrust cookies 8\n\
                  127.0.0.1\t/\tsecond=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let third = "# meowrust cookies 9\n\
                 127.0.0.1\t/\tthird=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    let bak = dir.join(format!("{FILE}.bak"));
    let old_bak1 = dir.join(format!("{FILE}.bak-1"));
    let bak2 = dir.join(format!("{FILE}.bak.2"));
    std::fs::write(&bak, first).unwrap();
    std::fs::write(&old_bak1, second).unwrap();
    std::fs::write(dir.join(FILE), third).unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert_eq!(std::fs::read_to_string(&bak).unwrap(), first);
    assert_eq!(std::fs::read_to_string(&old_bak1).unwrap(), second);
    assert_eq!(
        std::fs::read_to_string(&bak2).unwrap_or_default(),
        third,
        "the other-version file did not take the free slot beside the old build's backup"
    );
    assert!(
        !dir.join(format!("{FILE}.bak.1")).exists(),
        "a fourth backup was written beside the old build's"
    );
}

/// A file with this build's header is read normally and no backup appears beside it.
#[test]
fn a_current_header_load_creates_no_backup() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-current-header");
    let current = "# meowrust cookies 2\n\
                   current.test\t/current-header-case\tcurrent=1; Path=/current-header-case; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n";
    std::fs::write(dir.join(FILE), current).unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    let jar = meow_net::document_cookie("http://current.test/current-header-case/page");
    meow_net::save_cookies_now();
    meow_net::set_cookie_dir(None);
    assert!(
        jar.contains("current=1"),
        "the current-header cookie was not loaded: {jar:?}"
    );
    let names: Vec<_> = std::fs::read_dir(&*dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec![FILE.to_owned()],
        "a current-header load wrote a backup"
    );
    assert!(saved(&dir).starts_with("# meowrust cookies 2\n"));
}

/// A `document.cookie` write with a `Max-Age` is saved the way a response's is — made absolute by the
/// write and marked dirty by the write itself, never by the exit save — so a restart keeps it. The
/// debounced writer is the only save here: nothing calls `save_cookies_now`.
#[test]
fn a_script_cookie_write_with_a_max_age_is_saved_for_the_next_run() {
    let _one = serialized();
    let dir = TmpDir::new("script-cookie-save");
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::set_document_cookie(
        "http://127.0.0.1/sc-save/page",
        "sc_keep=1; Path=/sc-save; Max-Age=3600",
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !saved(&dir).contains("sc_keep=1") {
        assert!(
            Instant::now() < deadline,
            "a script write was never saved: {:?}",
            saved(&dir)
        );
        thread::sleep(Duration::from_millis(50));
    }
    meow_net::set_cookie_dir(None);
    let file = saved(&dir);
    let line = file
        .lines()
        .find(|line| line.contains("sc_keep=1"))
        .expect("the script cookie's line");
    assert!(
        line.starts_with("127.0.0.1\t/sc-save\tsc_keep=1"),
        "the line is not the jar's key and string: {line:?}"
    );
    assert!(
        line.contains("Expires="),
        "the Max-Age was saved relative, and the load skips a line with no expiry: {line:?}"
    );
    assert!(!line.contains("Max-Age"), "{line:?}");
}

/// A script may only mark a cookie `Secure` from a secure origin (6265bis 5.6): an http document's
/// `Secure` write never reaches the jar, while an https document's does. The jar is read over https so
/// a filed cookie would show, not be hidden by the read's own `Secure` rule.
#[test]
fn a_script_cannot_mark_a_cookie_secure_from_an_insecure_origin() {
    let _one = serialized();
    meow_net::set_cookie_dir(None);
    meow_net::set_document_cookie(
        "http://example.invalid/sc-secure/page",
        "sc_plain_origin=1; Path=/sc-secure; Secure",
    );
    meow_net::set_document_cookie(
        "https://example.invalid/sc-secure/page",
        "sc_secure_origin=1; Path=/sc-secure; Secure",
    );
    let jar = meow_net::document_cookie("https://example.invalid/sc-secure/page");
    assert!(
        !jar.contains("sc_plain_origin"),
        "an http document filed a Secure cookie: {jar:?}"
    );
    assert!(
        jar.contains("sc_secure_origin"),
        "an https document's Secure write was dropped: {jar:?}"
    );
}

/// A file holding more cookies for one site than the jar keeps loads only the jar's cap of them, so a
/// file cannot grow the jar past what a server could.
#[test]
fn a_file_cannot_load_more_than_the_jars_cap_for_one_site() {
    let _one = serialized();
    let dir = TmpDir::new("cookie-cap");
    let (base, seen) = serve_on("127.0.0.3", |_| ok(""));
    let mut text = String::from("# meowrust cookies 1\n");
    for i in 0..400 {
        text.push_str(&format!(
            "127.0.0.3\t/\tcap{i}=1; Path=/; Expires=Thu, 01 Jan 2099 00:00:00 GMT\n"
        ));
    }
    std::fs::write(dir.join(FILE), text).unwrap();
    meow_net::set_cookie_dir(Some(dir.to_path_buf()));
    meow_net::fetch(&format!("{base}/cap-case")).unwrap();
    meow_net::set_cookie_dir(None);
    let sent = cookie_sent(&seen, "/cap-case");
    let count = sent
        .split("; ")
        .filter(|pair| pair.starts_with("cap"))
        .count();
    assert!(
        count > 0 && count <= 180,
        "{count} cookies loaded for one site"
    );
}
