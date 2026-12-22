//! The HTTP cache: GET responses, keyed by top-level site and URL, bounded in memory at [`CACHE_BYTES`] with
//! least-recently-used eviction, and kept across runs by [`disk_cache`] when the shell gives it a folder.
//!
//! What is stored and for how long follows RFC 9111 for a private cache, minus what an alpha does not
//! need: `Cache-Control: max-age` (else `Expires` minus `Date`) gives the freshness lifetime; `no-store`
//! is never stored; `no-cache` is stored but always revalidated; a stale entry with an `ETag` or
//! `Last-Modified` is revalidated with `If-None-Match` / `If-Modified-Since`, and a `304` serves the
//! stored body again. A response with neither a lifetime nor a validator is not stored.
// shortcut: no heuristic freshness from `Last-Modified` (such an entry is revalidated every time), no
// `stale-while-revalidate`/`stale-if-error`, `s-maxage` and `Pragma` are ignored, and a `Vary` on a header that
// changes between our requests means "do not store" instead of a per-variant entry. Add them when a page needs them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::disk_cache::{self, Saved};

/// Total accounted bytes (bodies, and every stored string: the URLs, the site, the headers the cache
/// copies); past it the least recently used entries go.
pub(crate) const CACHE_BYTES: usize = 64 << 20;
/// One response bigger than this is not stored (it would flush a quarter of the cache for one page).
pub(crate) const MAX_ENTRY_BYTES: usize = CACHE_BYTES / 4;
/// Most entries the cache may hold, whatever their size: server-controlled strings (an ETag or
/// Content-Disposition up to ureq's 64 KiB response-header cap) make a tiny body cost far more than its
/// bytes, and a page can load thousands of small sub-resources, so the byte cap alone would still admit
/// hundreds of thousands of entries and a linear scan per store.
pub(crate) const MAX_ENTRIES: usize = 4096;

/// What identifies a cached response: the top-level site that asked, the request URL and whether the request
/// used the cookie jar. A cookie-less (third-party) request must never be answered with a response fetched
/// with cookies, or the other way round, because the server may have sent different bodies. The site
/// partitions the cache (P2-14): one copy of a CDN resource per top-level site, so a page cannot time a
/// shared copy to learn that the user visited another site.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub site: String,
    pub url: String,
    pub first_party: bool,
}

/// The response headers the cache looks at, copied out before the body is read.
#[derive(Debug, Default, Clone)]
pub(crate) struct Meta {
    pub cache_control: String,
    pub expires: Option<String>,
    pub date: Option<String>,
    pub age: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub vary: Option<String>,
}

/// A stored response, ready to be returned as if it came off the wire.
#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub bytes: Arc<Vec<u8>>,
    pub charset: Option<String>,
    pub final_url: String,
    /// The stored `Content-Type`/`Content-Disposition`: a cache hit must answer the same as the
    /// response it replaces, or a cached image would be parsed as HTML and a cached PDF would render
    /// instead of downloading (D40, D45, D46).
    pub content_type: Option<String>,
    pub content_disposition: Option<String>,
    /// The stored `Content-Security-Policy`, for the same reason: a page served from this copy must
    /// run under the policy its response carried, or a reload would be the way around it.
    pub csp: Option<String>,
    /// The stored `Referrer-Policy`, for the same reason.
    pub referrer_policy: crate::ReferrerPolicy,
    /// The stored `Last-Modified`, for the same reason: a page served from this copy reports the date
    /// its response carried, and revalidation sends the same string. The cache keeps no other header.
    pub last_modified: Option<String>,
}

#[derive(Debug)]
struct Entry {
    hit: Hit,
    etag: Option<String>,
    stored_at: Instant,
    lifetime: Duration,
    last_used: u64,
}

impl Entry {
    /// What the entry really holds: the body, every stored string (the server writes all of these, so an
    /// ETag or Content-Disposition can be 64 KiB) and the key's site, not just the URL, plus 256 bytes of
    /// structures.
    fn size(&self, key: &Key) -> usize {
        let string = |s: &Option<String>| s.as_deref().map_or(0, str::len);
        self.hit.bytes.len()
            + key.site.len()
            + key.url.len()
            + self.hit.final_url.len()
            + self.hit.charset.as_deref().map_or(0, str::len)
            + string(&self.hit.content_type)
            + string(&self.hit.content_disposition)
            + string(&self.hit.csp)
            + string(&self.hit.last_modified)
            + string(&self.etag)
            + 256
    }

    fn fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.stored_at) < self.lifetime
    }
}

/// What a lookup found.
pub(crate) enum Lookup {
    Fresh(Hit),
    /// Stored but stale: ask the server with these validators and keep the body for a `304`.
    Stale {
        etag: Option<String>,
        last_modified: Option<String>,
    },
    Miss,
}

pub(crate) struct Cache {
    cap: usize,
    total: usize,
    tick: u64,
    map: HashMap<Key, Entry>,
}

impl Cache {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            cap,
            total: 0,
            tick: 0,
            map: HashMap::new(),
        }
    }

    pub(crate) fn lookup(&mut self, key: &Key, now: Instant) -> Lookup {
        self.tick += 1;
        let tick = self.tick;
        let Some(entry) = self.map.get_mut(key) else {
            return Lookup::Miss;
        };
        entry.last_used = tick;
        if entry.fresh(now) {
            Lookup::Fresh(entry.hit.clone())
        } else if entry.etag.is_some() || entry.hit.last_modified.is_some() {
            Lookup::Stale {
                etag: entry.etag.clone(),
                last_modified: entry.hit.last_modified.clone(),
            }
        } else {
            self.remove(key);
            Lookup::Miss
        }
    }

    pub(crate) fn remove(&mut self, key: &Key) {
        if let Some(old) = self.map.remove(key) {
            self.total -= old.size(key);
        }
    }

    /// Drop every copy of `url`, whichever site or jar it was stored for.
    pub(crate) fn remove_url(&mut self, url: &str) {
        let keys: Vec<Key> = self.map.keys().filter(|k| k.url == url).cloned().collect();
        for key in keys {
            self.remove(&key);
        }
    }

    /// Store a `200` response if its headers allow it (and drop any older copy either way).
    pub(crate) fn store(&mut self, key: Key, hit: Hit, meta: &Meta, now: Instant) {
        self.remove(&key);
        let Some(lifetime) = lifetime(meta, SystemTime::now()) else {
            return;
        };
        if hit.bytes.len() > MAX_ENTRY_BYTES.min(self.cap) {
            return;
        }
        let etag = meta.etag.clone();
        if lifetime.is_zero() && etag.is_none() && meta.last_modified.is_none() {
            return; // stale at once and nothing to revalidate with
        }
        self.tick += 1;
        let entry = Entry {
            hit,
            etag,
            stored_at: now,
            lifetime,
            last_used: self.tick,
        };
        self.total += entry.size(&key);
        self.map.insert(key, entry);
        self.evict();
    }

    /// The server answered `304` to a conditional request: the stored body is good again. Headers
    /// the `304` carries replace the stored ones; `no-store` drops the entry.
    pub(crate) fn revalidated(&mut self, key: &Key, meta: &Meta, now: Instant) -> Option<Hit> {
        if parse_cache_control(&meta.cache_control).no_store {
            self.remove(key);
            return None;
        }
        self.tick += 1;
        let tick = self.tick;
        let entry = self.map.get_mut(key)?;
        // The `304`'s ETag/Last-Modified replace the stored ones, and those are server-controlled: keep
        // `total` true, or a growing validator would slip past the byte cap.
        self.total -= entry.size(key);
        if let Some(fresh) = lifetime(meta, SystemTime::now()) {
            entry.lifetime = fresh;
        }
        if meta.etag.is_some() {
            entry.etag = meta.etag.clone();
        }
        if meta.last_modified.is_some() {
            entry.hit.last_modified = meta.last_modified.clone();
        }
        entry.stored_at = now;
        entry.last_used = tick;
        self.total += entry.size(key);
        let hit = entry.hit.clone();
        self.evict();
        Some(hit)
    }

    /// Take back a response an earlier run (or this one, before it was evicted) saved, as old as it is.
    fn restore(&mut self, key: &Key, saved: Saved, now: Instant) {
        // A clock set back since makes the age unknown: ask the server.
        let age = SystemTime::now().duration_since(saved.stored);
        let left = age.map_or(Duration::ZERO, |age| saved.lifetime.saturating_sub(age));
        self.remove(key);
        self.tick += 1;
        let entry = Entry {
            hit: saved.hit,
            etag: saved.etag,
            stored_at: now,
            lifetime: left,
            last_used: self.tick,
        };
        self.total += entry.size(key);
        self.map.insert(key.clone(), entry);
        self.evict();
    }

    /// `key`'s entry as it is saved: just stored or just confirmed by the server.
    fn saved(&self, key: &Key) -> Option<Saved> {
        self.map.get(key).map(|entry| Saved {
            hit: entry.hit.clone(),
            etag: entry.etag.clone(),
            stored: SystemTime::now(),
            lifetime: entry.lifetime,
        })
    }

    fn evict(&mut self) {
        // shortcut: a linear scan for the oldest entry; both bounds keep it short — the cache holds at
        // most MAX_ENTRIES (4 096) entries under CACHE_BYTES, so a scan is a few thousand comparisons, and
        // a heap or clock list would need a second index of the same entries to maintain.
        while self.total > self.cap || self.map.len() > MAX_ENTRIES {
            let Some(oldest) = self
                .map
                .iter()
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone())
            else {
                return;
            };
            self.remove(&oldest);
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    #[cfg(test)]
    pub(crate) fn total(&self) -> usize {
        self.total
    }
}

fn global() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::new(CACHE_BYTES)))
}

fn with<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    f(&mut global().lock().unwrap_or_else(|e| e.into_inner()))
}

pub(crate) fn lookup(key: &Key) -> Lookup {
    let found = with(|c| c.lookup(key, Instant::now()));
    if matches!(found, Lookup::Miss)
        && let Some(saved) = disk_cache::load(key)
    {
        return with(|c| {
            c.restore(key, saved, Instant::now());
            c.lookup(key, Instant::now())
        });
    }
    found
}

/// Bring the saved copy of `key` in line with the one in memory. Off the cache's lock: it writes a file.
fn save(key: &Key) {
    // An accepted certificate is for this run only: what its server sent must not outlive it, not even
    // when the exception was dropped while the body was still arriving. A redirected response is never
    // stored, so the key's own address is the server that answered.
    if crate::ever_accepted(&key.url) {
        return disk_cache::remove(key);
    }
    match with(|c| c.saved(key)) {
        Some(saved) => disk_cache::save(key, &saved),
        None => disk_cache::remove(key),
    }
}

pub(crate) fn store(key: Key, hit: Hit, meta: &Meta) {
    with(|c| c.store(key.clone(), hit, meta, Instant::now()));
    save(&key);
}

pub(crate) fn revalidated(key: &Key, meta: &Meta) -> Option<Hit> {
    let hit = with(|c| c.revalidated(key, meta, Instant::now()));
    save(key);
    hit
}

pub(crate) fn remove(key: &Key) {
    with(|c| c.remove(key));
    disk_cache::remove(key);
}

/// Drop every copy of `url`: each top-level site's, first-party and cookie-less.
pub(crate) fn invalidate(url: &str) {
    with(|c| c.remove_url(url));
    disk_cache::remove_url(url);
}

/// Whether a `200` with these headers and this body size would be stored, so the caller only copies
/// the body when the cache will keep it.
pub(crate) fn storable(meta: &Meta, len: usize) -> bool {
    len <= MAX_ENTRY_BYTES
        && lifetime(meta, SystemTime::now())
            .is_some_and(|l| !l.is_zero() || meta.etag.is_some() || meta.last_modified.is_some())
}

#[derive(Debug, Default, PartialEq, Eq)]
struct CacheControl {
    no_store: bool,
    no_cache: bool,
    max_age: Option<u64>,
}

fn parse_cache_control(value: &str) -> CacheControl {
    let mut cc = CacheControl::default();
    for directive in value.split(',') {
        let directive = directive.trim();
        let (name, arg) = directive.split_once('=').map_or((directive, ""), |(n, a)| {
            (n.trim(), a.trim().trim_matches('"'))
        });
        match name.to_ascii_lowercase().as_str() {
            "no-store" => cc.no_store = true,
            "no-cache" => cc.no_cache = true,
            "max-age" => cc.max_age = arg.parse().ok(),
            _ => {}
        }
    }
    cc
}

/// How long a response may be reused without asking, or `None` if it must not be stored at all.
fn lifetime(meta: &Meta, now: SystemTime) -> Option<Duration> {
    let cc = parse_cache_control(&meta.cache_control);
    if cc.no_store {
        return None;
    }
    // `Vary` names the request headers the answer depends on. Every request here sends the same
    // `Accept-Encoding`, `Accept-Language` and `User-Agent`, and none sends an `Origin`, an `Authorization`
    // or most of what else a server lists, so a copy answers for all of them. Three do change between two
    // requests for one address, and `*` may name anything.
    let names = |name: &str| {
        let vary = meta.vary.as_deref().unwrap_or_default();
        vary.split(',').any(|v| v.trim().eq_ignore_ascii_case(name))
    };
    if names("*") || names("accept") || names("referer") {
        return None;
    }
    // The cookies may have changed since: the server is asked each time, and its `ETag` says whether these
    // cookies still get this body. A date cannot tell two bodies apart.
    if names("cookie") && meta.etag.is_none() {
        return None;
    }
    if cc.no_cache || names("cookie") {
        return Some(Duration::ZERO);
    }
    let age = meta
        .age
        .as_deref()
        .and_then(|a| a.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let secs = if let Some(max_age) = cc.max_age {
        max_age
    } else if let Some(expires) = &meta.expires {
        // An unparseable `Expires` ("0", "-1") means already expired.
        let expires = parse_http_date(expires);
        let date = meta
            .date
            .as_deref()
            .and_then(parse_http_date)
            .or_else(|| now.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs()));
        match (expires, date) {
            (Some(e), Some(d)) => e.saturating_sub(d),
            _ => 0,
        }
    } else {
        return Some(Duration::ZERO); // no lifetime: stored only to be revalidated
    };
    Some(Duration::from_secs(secs.saturating_sub(age)))
}

/// Seconds since the Unix epoch for an IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`), the only
/// format HTTP/1.1 servers must send.
fn parse_http_date(text: &str) -> Option<u64> {
    let (_, rest) = text.trim().split_once(", ")?;
    let mut parts = rest.split(' ');
    let day: i64 = parts.next()?.parse().ok()?;
    let name = parts.next()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| *m == name)? as i64
        + 1;
    let year: i64 = parts.next()?.parse().ok()?;
    let mut hms = parts.next()?.split(':');
    let (h, m, s): (i64, i64, i64) = (
        hms.next()?.parse().ok()?,
        hms.next()?.parse().ok()?,
        hms.next()?.parse().ok()?,
    );
    // P2-2: every field is range-checked before any arithmetic. An unbounded year multiplied into days and
    // seconds overflowed `i64` (a panic in a debug build, and the shell exits on a panic on any thread).
    // Nothing before 1970 is representable in the `u64` result anyway.
    if parts.next()? != "GMT"
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&h)
        || !(0..=59).contains(&m)
        || !(0..=60).contains(&s)
        || !(1970..=9999).contains(&year)
    {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + m * 60 + s).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forgotten_certificate_exception_still_keeps_its_response_off_the_disk() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("meow-ever-accepted-{}", std::process::id()));
        crate::set_cache_dir(Some(dir.clone()));
        let saved = |url: &str| {
            crate::seed_stale_copy(url, url, "\"e\"", b"body");
            let key = Key {
                site: crate::site::partition_of(url),
                url: url.into(),
                first_party: true,
            };
            disk_cache::load(&key).is_some()
        };
        let verified = saved("https://verified-disk.test/a.js");
        crate::accept_certificate("www.forgotten-disk.test", 443, &[7; 32]);
        crate::forget_certificates_under("forgotten-disk.test", true);
        let forgotten = saved("https://www.forgotten-disk.test/a.js");
        crate::set_cache_dir(None);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            verified,
            "the folder was not in use, so the test proves nothing"
        );
        assert!(
            !forgotten,
            "a response from a server accepted earlier in this run was written"
        );
    }

    fn key(url: &str) -> Key {
        Key {
            site: "a.test".into(),
            url: url.to_owned(),
            first_party: true,
        }
    }

    fn hit(len: usize) -> Hit {
        Hit {
            bytes: Arc::new(vec![0; len]),
            charset: None,
            final_url: String::new(),
            content_type: None,
            content_disposition: None,
            csp: None,
            referrer_policy: Default::default(),
            last_modified: None,
        }
    }

    fn cc(value: &str) -> Meta {
        Meta {
            cache_control: value.to_owned(),
            ..Meta::default()
        }
    }

    #[test]
    fn http_dates() {
        assert_eq!(parse_http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(
            parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT"),
            Some(784_111_777)
        );
        assert_eq!(
            parse_http_date("Fri, 29 Feb 2008 12:00:00 GMT"),
            Some(1_204_286_400)
        );
        assert_eq!(parse_http_date("0"), None);
        // P2-2: a year that would overflow the arithmetic is no date, in a debug build too.
        for year in ["300000000000", "9223372036854775807", "10000", "1969", "-5"] {
            let date = format!("Thu, 01 Jan {year} 00:00:00 GMT");
            assert_eq!(parse_http_date(&date), None, "{date}");
        }
        assert_eq!(
            parse_http_date("Fri, 31 Dec 9999 23:59:59 GMT"),
            Some(253_402_300_799)
        );
        assert_eq!(parse_http_date("Thu, 01 Jan 1970 -1:00:00 GMT"), None);
        assert_eq!(parse_http_date("Sunday, 06-Nov-94 08:49:37 GMT"), None);
    }

    #[test]
    fn lifetimes_follow_the_headers() {
        let now = SystemTime::now();
        let secs = |m: &Meta| lifetime(m, now).map(|d| d.as_secs());
        assert_eq!(secs(&cc("max-age=60")), Some(60));
        assert_eq!(secs(&cc("public, MAX-AGE=\"30\"")), Some(30));
        assert_eq!(secs(&cc("no-store")), None);
        assert_eq!(secs(&cc("max-age=60, no-store")), None);
        assert_eq!(secs(&cc("no-cache")), Some(0));
        assert_eq!(secs(&cc("max-age=60, no-cache")), Some(0));
        assert_eq!(secs(&Meta::default()), Some(0));
        let mut m = cc("max-age=60");
        m.age = Some("45".into());
        assert_eq!(secs(&m), Some(15));
        // Expires minus Date; an invalid or past Expires is already stale.
        let mut m = Meta {
            date: Some("Sun, 06 Nov 1994 08:49:37 GMT".into()),
            expires: Some("Sun, 06 Nov 1994 08:51:37 GMT".into()),
            ..Meta::default()
        };
        assert_eq!(secs(&m), Some(120));
        m.expires = Some("0".into());
        assert_eq!(secs(&m), Some(0));
        // max-age wins over Expires.
        let mut m = cc("max-age=5");
        m.expires = Some("Sun, 06 Nov 2094 08:51:37 GMT".into());
        assert_eq!(secs(&m), Some(5));
        // Vary: headers every request sends alike, or not at all, name one copy.
        let mut m = cc("max-age=60");
        m.vary = Some("Accept-Encoding, User-Agent,Origin, authorization".into());
        assert_eq!(secs(&m), Some(60));
        // Those that change between requests do not; cookies are the server's to compare, by ETag alone.
        for vary in ["Accept", "Referer", "Accept-Encoding, Cookie"] {
            m.vary = Some(vary.into());
            m.last_modified = Some("Sun, 06 Nov 1994 08:49:37 GMT".into());
            assert_eq!(secs(&m), None, "{vary}");
        }
        m.etag = Some("\"v1\"".into());
        assert_eq!(secs(&m), Some(0));
        m.vary = Some("Accept".into());
        assert_eq!(secs(&m), None);
        let mut m = cc("max-age=60");
        m.vary = Some("Accept-Encoding".into());
        assert_eq!(secs(&m), Some(60));
        m.vary = Some("Accept-Encoding, Cookie".into());
        assert_eq!(secs(&m), None);
        m.vary = Some("*".into());
        assert_eq!(secs(&m), None);
    }

    #[test]
    fn fresh_stale_and_unvalidatable_entries() {
        let mut c = Cache::new(1 << 20);
        let t0 = Instant::now();
        let mut m = cc("max-age=10");
        m.etag = Some("\"v1\"".into());
        c.store(key("a"), hit(10), &m, t0);
        assert!(matches!(
            c.lookup(&key("a"), t0 + Duration::from_secs(9)),
            Lookup::Fresh(_)
        ));
        match c.lookup(&key("a"), t0 + Duration::from_secs(11)) {
            Lookup::Stale {
                etag,
                last_modified,
            } => {
                assert_eq!(etag.as_deref(), Some("\"v1\""));
                assert_eq!(last_modified, None);
            }
            _ => panic!("stale entry with an ETag must revalidate"),
        }
        // No validator and stale: dropped on lookup.
        c.store(key("b"), hit(10), &cc("max-age=1"), t0);
        assert!(matches!(
            c.lookup(&key("b"), t0 + Duration::from_secs(2)),
            Lookup::Miss
        ));
        assert_eq!(c.len(), 1);
        // Nothing to reuse and nothing to revalidate with: not stored.
        c.store(key("c"), hit(10), &Meta::default(), t0);
        c.store(key("d"), hit(10), &cc("no-store"), t0);
        c.store(key("e"), hit(10), &cc("max-age=0"), t0);
        assert_eq!(c.len(), 1);
        // A 304 makes the entry fresh again for its (possibly updated) lifetime.
        let hit = c.revalidated(&key("a"), &cc("max-age=100"), t0 + Duration::from_secs(20));
        assert!(hit.is_some());
        assert!(matches!(
            c.lookup(&key("a"), t0 + Duration::from_secs(60)),
            Lookup::Fresh(_)
        ));
        // A 304 saying no-store drops it.
        assert!(c.revalidated(&key("a"), &cc("no-store"), t0).is_none());
        assert!(matches!(c.lookup(&key("a"), t0), Lookup::Miss));
    }

    #[test]
    fn entry_size_counts_server_strings_and_the_entry_count_is_capped() {
        // A tiny body with 60 KiB ETag and Content-Disposition strings: the old `Entry::size` counted the
        // body, the URLs and 256 bytes, so a 64 MiB byte cap admitted about 262 000 such entries and the
        // process-global cache grew toward gigabytes. Every stored string must be charged.
        let t0 = Instant::now();
        let big = "x".repeat(60 * 1024);
        let mut m = cc("max-age=60");
        m.etag = Some(big.clone());

        let mut c = Cache::new(CACHE_BYTES);
        let mut one = hit(64);
        one.charset = Some("utf-8".into());
        one.content_type = Some("text/html".into());
        one.content_disposition = Some(big.clone());
        c.store(key("one"), one, &m, t0);
        assert_eq!(c.len(), 1);
        assert!(
            c.total() > 2 * big.len(),
            "the 60 KiB strings are not charged: {} bytes",
            c.total()
        );

        // A `304` can replace the stored ETag with a bigger one; that must be charged too, or `total`
        // drifts under the cap while the entry really grows.
        let mut bigger = cc("max-age=60");
        bigger.etag = Some("y".repeat(120 * 1024));
        assert!(c.revalidated(&key("one"), &bigger, t0).is_some());
        assert!(
            c.total() > 180 * 1024,
            "the revalidated ETag is not charged: {}",
            c.total()
        );

        // The byte cap still holds for these entries, with the count under MAX_ENTRIES.
        let mut c = Cache::new(4 << 20);
        for n in 0..200 {
            let mut h = hit(64);
            h.content_disposition = Some(big.clone());
            c.store(key(&format!("u{n}")), h, &m, t0);
        }
        assert!(c.total() <= 4 << 20, "{}", c.total());
        assert!(c.len() < 200, "the strings are not charged: {}", c.len());

        // The count cap itself: many small entries are evicted past it even with room in the byte cap.
        let mut c = Cache::new(CACHE_BYTES);
        let small = cc("max-age=60");
        for n in 0..(MAX_ENTRIES + 100) {
            c.store(key(&format!("s{n}")), hit(1), &small, t0);
        }
        assert!(c.len() <= MAX_ENTRIES, "{}", c.len());
        assert!(c.total() <= CACHE_BYTES, "{}", c.total());
        assert_eq!(MAX_ENTRIES, 4_096);
    }

    #[test]
    fn the_cache_is_bounded_and_evicts_least_recently_used_first() {
        let size = hit(1000).bytes.len() + "a.test".len() + 1 + 256; // one entry's accounted size with a 1-char url
        let mut c = Cache::new(size * 3 + 10);
        let t0 = Instant::now();
        let m = cc("max-age=600");
        for k in ["a", "b", "c"] {
            c.store(key(k), hit(1000), &m, t0);
        }
        assert_eq!(c.len(), 3);
        // Touch "a" so "b" is now the least recently used.
        assert!(matches!(c.lookup(&key("a"), t0), Lookup::Fresh(_)));
        c.store(key("d"), hit(1000), &m, t0);
        assert_eq!(c.len(), 3);
        assert!(
            matches!(c.lookup(&key("b"), t0), Lookup::Miss),
            "b was evicted"
        );
        for k in ["a", "c", "d"] {
            assert!(matches!(c.lookup(&key(k), t0), Lookup::Fresh(_)), "{k}");
        }
        assert!(c.total() <= size * 3 + 10);
    }

    #[test]
    fn an_oversized_response_is_not_stored_and_the_real_cap_is_64_mib() {
        assert_eq!(CACHE_BYTES, 64 << 20);
        let mut c = Cache::new(1000);
        c.store(key("big"), hit(2000), &cc("max-age=60"), Instant::now());
        assert_eq!(c.len(), 0);
        // The first-party and cookie-less copies of one URL are different entries.
        let mut c = Cache::new(1 << 20);
        let m = cc("max-age=60");
        c.store(key("u"), hit(1), &m, Instant::now());
        let third = Key {
            site: "a.test".into(),
            url: "u".into(),
            first_party: false,
        };
        assert!(matches!(c.lookup(&third, Instant::now()), Lookup::Miss));
        // P2-14: another top-level site gets its own copy, and a POST's invalidation drops all of them.
        let other = Key {
            site: "b.test".into(),
            ..key("u")
        };
        assert!(matches!(c.lookup(&other, Instant::now()), Lookup::Miss));
        c.store(other.clone(), hit(1), &m, Instant::now());
        assert!(matches!(c.lookup(&other, Instant::now()), Lookup::Fresh(_)));
        c.remove_url("u");
        assert_eq!(c.len(), 0);
    }
}
