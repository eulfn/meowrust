//! Saved cookies outlive the run: the shared jar's persistent cookies live in one file in the profile,
//! loaded when the shell names the folder and written back, debounced and atomically, when they change.
//! Session cookies and the accepted-certificate jar are never written (a certificate failure is the one
//! error page the user may overrule, and only for this run).
//!
//! The file is text: a header line, then one cookie per line as `domain \t path \t Set-Cookie string`,
//! the domain and path being the jar's key for it and the string the one that files it again, with an
//! absolute `Expires`. Every string the jar holds has one, or is a session cookie: a `Max-Age` is made
//! absolute when it is filed ([`absolute_expiry`]), since the jar keeps the string it was given and a
//! relative age read back next week would mean a later expiry.

use super::{
    CookieKey, MAX_COOKIE_BYTES, MAX_COOKIES, SHARED_COOKIE_ORDER, agent, restore_uri, site,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

/// The cookie file's name in the folder [`set_cookie_dir`] names.
pub const COOKIE_FILE: &str = "cookies.tsv";

/// The first line written to a cookie file.
const HEADER: &str = "# meowrust cookies 2";
const LEGACY_HEADER: &str = "# meowrust cookies 1";
/// What every version of the cookie file's header line starts with.
const HEADER_PREFIX: &str = "# meowrust cookies ";

/// The largest cookie file that is read at all. The jar's per-site caps bound what one site can save
/// (180 cookies, 32 KiB), and this bounds how many sites a file can hand the jar at start-up; a bigger
/// file is treated as corrupt rather than read in part.
const MAX_COOKIE_FILE_BYTES: u64 = 8 << 20;

/// How many other-version cookie files are kept beside the live one: `cookies.tsv.bak` first, then
/// `cookies.tsv.bak.1` and `cookies.tsv.bak.2` up to this many copies. Past it another file is only
/// logged, so a run of them cannot grow the data home without bound.
const KEPT_BACKUPS: u32 = 3;

/// A free backup slot for `path`'s cookie file, oldest generation first: `cookies.tsv.bak`, then
/// `cookies.tsv.bak.1`, `.bak.2` … so a second other-version file never replaces the first backup.
/// A `cookies.tsv.bak-<n>` an older build wrote counts as the same slot, so backups from both builds
/// together stay within [`KEPT_BACKUPS`]. `None` when all [`KEPT_BACKUPS`] slots are taken.
fn free_backup(path: &Path) -> Option<PathBuf> {
    for generation in 0..KEPT_BACKUPS {
        let (slot, older) = if generation == 0 {
            let slot = path.with_file_name(format!("{COOKIE_FILE}.bak"));
            (slot.clone(), slot)
        } else {
            (
                path.with_file_name(format!("{COOKIE_FILE}.bak.{generation}")),
                path.with_file_name(format!("{COOKIE_FILE}.bak-{generation}")),
            )
        };
        if !slot.exists() && !older.exists() {
            return Some(slot);
        }
    }
    None
}

/// How long a change waits before it is written, so a page that sets twenty cookies in a burst costs one
/// write, not twenty.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// The longest a `Max-Age` is trusted for when it is made absolute: RFC 6265bis caps every cookie's
/// lifetime at 400 days, and a larger age would also overflow the date.
const MAX_AGE_CAP: Duration = Duration::from_secs(400 * 24 * 60 * 60);

/// Where the file goes and whether the jar changed since it was written.
struct Persist {
    dir: Option<PathBuf>,
    dirty: bool,
    /// Another version's cookie file is still in place because every backup slot was taken, so this
    /// run must not write over it: skipping the save keeps that build's cookies for recovery.
    refused: bool,
}

static PERSIST: Mutex<Persist> = Mutex::new(Persist {
    dir: None,
    dirty: false,
    refused: false,
});
static CHANGED: Condvar = Condvar::new();
static SAVER: OnceLock<()> = OnceLock::new();

/// Keep the shared jar's persistent cookies in `dir` (the profile's folder), or stop keeping them with
/// `None`. The shell calls this once at startup, before any request: the file there is loaded into the
/// jar now, expired cookies dropped and each site held to the jar's cap, and from then on a change is
/// written back. A missing file is an empty jar; an unreadable or corrupt one is logged and the jar
/// starts empty, and the next save replaces it. A file from another version of the cookie format that
/// finds every backup slot taken is left in place and this run saves nothing over it.
pub fn set_cookie_dir(dir: Option<PathBuf>) {
    let mut refused = false;
    if let Some(dir) = &dir {
        refused = load_cookies(agent(), &SHARED_COOKIE_ORDER, &dir.join(COOKIE_FILE));
        SAVER.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("meow-cookie-save".into())
                .spawn(save_loop);
        });
    }
    let mut persist = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
    persist.dir = dir;
    persist.dirty = false;
    persist.refused = refused;
}

/// Write the jar's persistent cookies now, if a folder is set: the shell's exit path, so a change in
/// the last half second is not lost. Nothing is written while [`Persist::refused`] holds, so the
/// other version's file the load left in place is not replaced.
pub fn save_cookies_now() {
    let dir = {
        let mut persist = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
        persist.dirty = false;
        if persist.refused {
            None
        } else {
            persist.dir.clone()
        }
    };
    if let Some(dir) = dir {
        save_cookies(agent(), &SHARED_COOKIE_ORDER, &dir);
    }
}

/// The shared jar took a `Set-Cookie`: have the writer save it once the burst is over. Nothing happens
/// while no folder is set.
pub(crate) fn cookies_changed() {
    let mut persist = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
    if persist.dir.is_some() && !persist.dirty {
        persist.dirty = true;
        CHANGED.notify_one();
    }
}

/// The writer thread: wait for a change, let the burst settle, write once.
fn save_loop() {
    loop {
        {
            let mut persist = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
            while !persist.dirty {
                persist = CHANGED.wait(persist).unwrap_or_else(|e| e.into_inner());
            }
        }
        std::thread::sleep(SAVE_DEBOUNCE);
        save_cookies_now();
    }
}

/// `set_cookie` with any `Max-Age` turned into the absolute `Expires` it stands for from now (capped at
/// [`MAX_AGE_CAP`]), so the string the jar keeps means the same thing when it is read back after a
/// restart. `Max-Age` wins over `Expires` (RFC 6265 5.3), so both go and the one computed date stays. A
/// string without `Max-Age`, or one the cookie parser cannot read, is returned as it is.
pub(crate) fn absolute_expiry(set_cookie: &str) -> String {
    let Ok(mut parsed) = cookie::Cookie::parse(set_cookie.to_owned()) else {
        return set_cookie.to_owned();
    };
    let Some(age) = parsed.max_age() else {
        return set_cookie.to_owned();
    };
    let cap = cookie::time::Duration::try_from(MAX_AGE_CAP).unwrap_or(cookie::time::Duration::ZERO);
    let age = age.min(cap);
    let now = cookie::time::OffsetDateTime::now_utc();
    let at = now.checked_add(age).unwrap_or(now);
    parsed.set_max_age(None);
    parsed.set_expires(at);
    parsed.to_string()
}

/// Write the newest live persistent cookies that fit, in acceptance order, to `dir`'s cookie file: a
/// temporary file written in full and renamed over the old one, owner-only, so a crash mid-write leaves
/// the last good file. A failure costs one stderr line, never the browser.
fn save_cookies(agent: &ureq::Agent, order: &Mutex<VecDeque<CookieKey>>, dir: &Path) {
    // The exit flush and the debounced writer share one temporary file.
    static SAVE: Mutex<()> = Mutex::new(());
    let _save = SAVE.lock().unwrap_or_else(|e| e.into_inner());
    let mut text = format!("{HEADER}\n");
    let mut remaining = MAX_COOKIE_FILE_BYTES as usize - text.len();
    let mut lines = Vec::new();
    {
        // The order before the jar, as everywhere else that holds both.
        let order = order.lock().unwrap_or_else(|e| e.into_inner());
        let jar = agent.cookie_jar_lock();
        let mut seen: HashSet<(&str, &str, &str)> = HashSet::new();
        for key in order.iter().rev() {
            if !seen.insert((key.1.as_str(), key.2.as_str(), key.3.as_str())) {
                continue;
            }
            let Some(cookie) = jar.get(&key.2, &key.3, &key.1) else {
                continue;
            };
            let raw = cookie.to_string();
            let Ok(parsed) = cookie::Cookie::parse(raw.as_str()) else {
                continue;
            };
            // A session cookie ends with the run; a string that would break the line format is not
            // one this file can hold.
            if parsed.expires_datetime().is_none()
                || [&key.2, &key.3, &raw]
                    .iter()
                    .any(|part| part.contains(['\t', '\n', '\r']))
            {
                continue;
            }
            let line = format!("{}\t{}\t{raw}\n", key.2, key.3);
            if line.len() > remaining {
                break;
            }
            remaining -= line.len();
            lines.push(line);
        }
    }
    text.extend(lines.into_iter().rev());
    if let Err(err) = write_private(dir, &text) {
        eprintln!(
            "meow-net: could not save cookies in {}: {err}",
            dir.display()
        );
    }
}

/// `text` into `dir`'s cookie file through a temporary file and a rename, the folder 0700 and the file
/// 0600 on unix.
fn write_private(dir: &Path, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let temp = dir.join(format!("{COOKIE_FILE}.tmp"));
    if let Err(err) = std::fs::remove_file(&temp)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        return Err(err);
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temp, dir.join(COOKIE_FILE))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Load `path` into `agent`'s jar and `order`: each live persistent cookie is filed under its own key,
/// a site past the jar's count or byte cap gets no more, and an expired or session line is skipped. A
/// missing file is nothing to load; one that is over [`MAX_COOKIE_FILE_BYTES`], not UTF-8 or has an
/// unknown header is logged and nothing is loaded. A file whose header is another version of the
/// cookie format (`# meowrust cookies <n>`) is first renamed to the next free slot beside it —
/// [`COOKIE_FILE`]`.bak`, `.bak.1`, `.bak.2` — so a later build's cookies survive for recovery; an
/// empty or non-cookie file is left to be replaced, and an existing backup is never overwritten.
/// Returns whether another version's file was left in place because every backup slot was taken.
fn load_cookies(agent: &ureq::Agent, order: &Mutex<VecDeque<CookieKey>>, path: &Path) -> bool {
    let text = match read_limited(path) {
        Ok(Some(text)) => text,
        Ok(None) => return false,
        Err(why) => {
            eprintln!(
                "meow-net: cookie file {} {why}; starting with no saved cookies",
                path.display()
            );
            return false;
        }
    };
    let mut lines = text.lines();
    let legacy = match lines.next() {
        Some(HEADER) => false,
        Some(LEGACY_HEADER) => true,
        _ => {
            // A file from another version of the cookie format is set aside before it is replaced,
            // so its cookies survive for recovery. An empty, truncated or non-cookie file is not
            // worth a backup slot; an occupied slot is never overwritten.
            let other_version = text
                .lines()
                .next()
                .is_some_and(|line| line.starts_with(HEADER_PREFIX));
            let mut left = false;
            if other_version {
                match free_backup(path) {
                    Some(backup) => {
                        if let Err(err) = std::fs::rename(path, &backup) {
                            eprintln!(
                                "meow-net: could not set cookie file {} aside as {}: {err}",
                                path.display(),
                                backup.display()
                            );
                        }
                    }
                    None => {
                        left = true;
                        eprintln!(
                            "meow-net: cookie file {} is from another version, and {KEPT_BACKUPS} backups are already kept",
                            path.display()
                        );
                    }
                }
            }
            eprintln!(
                "meow-net: cookie file {} is not a cookie file; starting with no saved cookies",
                path.display()
            );
            return left;
        }
    };
    let now = cookie::time::OffsetDateTime::now_utc();
    // Per site: how many cookies and how many bytes of names and values this load filed.
    let mut used: HashMap<String, (usize, usize)> = HashMap::new();
    let mut order = order.lock().unwrap_or_else(|e| e.into_inner());
    let mut jar = agent.cookie_jar_lock();
    for line in lines {
        let mut parts = line.splitn(3, '\t');
        let (Some(domain), Some(path), Some(raw)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(parsed) = cookie::Cookie::parse(raw) else {
            continue;
        };
        if parsed.name().is_empty() || !parsed.expires_datetime().is_some_and(|at| at > now) {
            continue;
        }
        let site = site::site_of(&format!("http://{domain}/"));
        if site.is_empty() {
            continue;
        }
        let size = parsed.name().len() + parsed.value().len();
        let slot = used.entry(site.clone()).or_default();
        if slot.0 >= MAX_COOKIES || slot.1 + size > MAX_COOKIE_BYTES {
            continue;
        }
        let Some(target) = restore_uri(domain, path) else {
            continue;
        };
        // Legacy cookies load as HttpOnly: a v1 line can be missing its original flag.
        let raw = if legacy && parsed.http_only() != Some(true) {
            format!("{raw}; HttpOnly")
        } else {
            raw.to_owned()
        };
        let Ok(cookie) = ureq::Cookie::parse(raw, &target) else {
            continue;
        };
        if jar.insert(cookie, &target).is_err() {
            continue;
        }
        *slot = (slot.0 + 1, slot.1 + size);
        let key = (
            site,
            parsed.name().to_owned(),
            domain.to_owned(),
            path.to_owned(),
        );
        order.retain(|seen| seen.1 != key.1 || seen.2 != key.2 || seen.3 != key.3);
        order.push_back(key);
    }
    false
}

/// The file at `path` as text: `None` when it does not exist, an error string when it cannot be read,
/// is over [`MAX_COOKIE_FILE_BYTES`] or is not UTF-8.
fn read_limited(path: &Path) -> Result<Option<String>, String> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("cannot be read ({err})")),
    };
    if meta.len() > MAX_COOKIE_FILE_BYTES {
        return Err(format!("is {} bytes, over the limit", meta.len()));
    }
    let bytes = std::fs::read(path).map_err(|err| format!("cannot be read ({err})"))?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "is not text".to_owned())
}

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CONNECT_TIMEOUT, TOTAL_TIMEOUT, build_agent};

    #[test]
    fn legacy_cookies_become_http_only_and_resave_as_v2() {
        let dir = common::TmpDir::new("cookie-upgrade");
        let file = dir.join(COOKIE_FILE);
        let expiry = "Expires=Thu, 01 Jan 2099 00:00:00 GMT";
        let line = format!("example.com\t/\ta=b; {expiry}");
        let agent = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let order = Mutex::new(VecDeque::new());

        std::fs::write(&file, format!("# meowrust cookies 1\n{line}\n")).unwrap();
        load_cookies(&agent, &order, &file);
        {
            let jar = agent.cookie_jar_lock();
            let raw = jar.get("example.com", "/", "a").unwrap().to_string();
            let cookie = cookie::Cookie::parse(raw).unwrap();
            assert_eq!(cookie.value(), "b");
            assert_eq!(cookie.http_only(), Some(true));
        }
        save_cookies(&agent, &order, &dir);
        let upgraded = std::fs::read_to_string(&file).unwrap();
        assert!(upgraded.starts_with("# meowrust cookies 2\n"));
        assert!(upgraded.contains(&format!("example.com\t/\ta=b; HttpOnly; {expiry}\n")));

        let current = format!("# meowrust cookies 2\n{line}\n");
        std::fs::write(&file, &current).unwrap();
        let restored = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let order = Mutex::new(VecDeque::new());
        load_cookies(&restored, &order, &file);
        {
            let jar = restored.cookie_jar_lock();
            let raw = jar.get("example.com", "/", "a").unwrap().to_string();
            assert_eq!(cookie::Cookie::parse(raw).unwrap().http_only(), None);
        }
        save_cookies(&restored, &order, &dir);
        assert_eq!(std::fs::read_to_string(file).unwrap(), current);
    }

    #[test]
    fn oversized_jar_keeps_the_newest_cookies_across_restart() {
        let dir = common::TmpDir::new("cookie-limit");
        let agent = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let mut order = VecDeque::new();
        let value = "x".repeat(4000);
        {
            let mut jar = agent.cookie_jar_lock();
            for i in 0..270 {
                let domain = format!("site{i}.com");
                let target = restore_uri(&domain, "/").unwrap();
                for j in 0..8 {
                    let name = format!("c{j}");
                    let raw = absolute_expiry(&format!("{name}={value}; Max-Age=3600"));
                    jar.insert(ureq::Cookie::parse(raw, &target).unwrap(), &target)
                        .unwrap();
                    order.push_back((domain.clone(), name, domain.clone(), "/".into()));
                }
            }
        }
        save_cookies(&agent, &Mutex::new(order), &dir);
        let file = dir.join(COOKIE_FILE);
        assert!(file.metadata().unwrap().len() <= MAX_COOKIE_FILE_BYTES);
        let restored = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let order = Mutex::new(VecDeque::new());
        load_cookies(&restored, &order, &file);
        assert_eq!(order.lock().unwrap().back().unwrap().1, "c7");
        let jar = restored.cookie_jar_lock();
        assert!(jar.get("site0.com", "/", "c0").is_none());
        assert_eq!(jar.get("site269.com", "/", "c7").unwrap().value(), value);
    }

    #[cfg(unix)]
    #[test]
    fn saving_replaces_a_temp_symlink_without_writing_through_it() {
        let dir = common::TmpDir::new("cookie-link");
        let target = dir.join("target");
        std::fs::write(&target, "untouched").unwrap();
        std::os::unix::fs::symlink(&target, dir.join(format!("{COOKIE_FILE}.tmp"))).unwrap();
        write_private(&dir, "saved").unwrap();
        assert_eq!(std::fs::read_to_string(target).unwrap(), "untouched");
        assert_eq!(
            std::fs::read_to_string(dir.join(COOKIE_FILE)).unwrap(),
            "saved"
        );
    }

    #[test]
    fn a_max_age_becomes_an_absolute_expiry_and_nothing_else_changes() {
        let out = absolute_expiry("a=1; Path=/x; Max-Age=3600; HttpOnly");
        assert!(out.contains("Expires="), "{out}");
        assert!(!out.contains("Max-Age"), "{out}");
        assert!(out.contains("HttpOnly") && out.contains("Path=/x"), "{out}");
        assert_eq!(absolute_expiry("b=2; Path=/"), "b=2; Path=/");
        // An age past any date the clock can hold is capped rather than overflowing.
        let huge = absolute_expiry("c=3; Max-Age=999999999999999");
        assert!(huge.contains("Expires="), "{huge}");
    }

    /// A script's `document.cookie` write is saved the way a response's cookie is: the `Max-Age` it named
    /// is the absolute `Expires` the file needs, so a fresh jar loads the line back, and the write itself
    /// asks the debounced writer, so a crash before exit does not lose it.
    #[test]
    fn a_script_write_is_saved_through_the_debounced_writer_and_loads_back() {
        let dir = common::TmpDir::new("cookie-script");
        let url = "http://script-persist.test/script/page.html";
        set_cookie_dir(Some(dir.to_path_buf()));
        crate::set_document_cookie(url, "sp_x=1; Max-Age=3600; Path=/script");
        let file = dir.join(COOKIE_FILE);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !std::fs::read_to_string(&file)
            .unwrap_or_default()
            .contains("sp_x=1")
        {
            assert!(
                std::time::Instant::now() < deadline,
                "the debounced writer never saved the script's cookie"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        set_cookie_dir(None);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            !text.contains("Max-Age"),
            "the saved line keeps a relative age: {text:?}"
        );
        let fresh = build_agent(CONNECT_TIMEOUT, TOTAL_TIMEOUT);
        let order = Mutex::new(VecDeque::new());
        load_cookies(&fresh, &order, &file);
        let jar = fresh.cookie_jar_lock();
        let loaded = jar.get("script-persist.test", "/script", "sp_x");
        assert_eq!(
            loaded.map(|cookie| cookie.value().to_owned()),
            Some("1".to_owned()),
            "a fresh jar did not load the script's cookie back: {text:?}"
        );
    }
}
