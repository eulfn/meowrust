//! The HTTP cache's second level (The page cache outlives the run): each response the in-memory cache keeps is also one
//! file under the user's cache folder, so the next run asks the network only for what changed. It decides nothing of its
//! own: what may be stored, for how long and for whom is [`cache`](crate::cache)'s, and a file read back goes through the
//! same freshness, site and cookie rules as an entry that never left memory.
//!
//! A file is named by hashes of its key, so the folder names no site; the key is inside, and one that does not match is
//! not used. Files are written whole beside their place and renamed there, owner-only. Everything here is best effort: a
//! file that cannot be read or written is a request to the server, never an error.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::ReferrerPolicy;
use crate::cache::{Hit, Key, MAX_ENTRY_BYTES};

/// Most bytes the folder may hold; past it the files longest unused go, down to nine tenths of it.
const DISK_BYTES: u64 = 256 << 20;
/// Most files it may hold, whatever their size, so listing it stays short.
const DISK_FILES: usize = 16_384;
/// The first line of every file. Another version's files are not read, and age out.
const MAGIC: &str = "meowrust http cache 2";
/// The strings of one file: a server writes most of them, at up to 64 KiB a header.
const MAX_HEAD_BYTES: usize = 1 << 20;

/// A response as a file holds it.
pub(crate) struct Saved {
    pub hit: Hit,
    pub etag: Option<String>,
    /// When it was stored or last confirmed, and how long from then it is fresh.
    pub stored: SystemTime,
    pub lifetime: Duration,
}

struct Disk {
    dir: PathBuf,
    /// Every file: its size and when it was last used.
    files: HashMap<String, (u64, SystemTime)>,
    total: u64,
}

static DISK: Mutex<Option<Disk>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Disk) -> R) -> Option<R> {
    let mut disk = DISK.lock().unwrap_or_else(|e| e.into_inner());
    disk.as_mut().map(f)
}

/// Keep cached responses in `dir` across runs, or in memory alone with `None`. The shell calls this once at startup,
/// before any request. The folder is made here, and what it holds is listed on a thread: a lookup needs no list.
pub fn set_cache_dir(dir: Option<PathBuf>) {
    let made = dir.filter(|dir| {
        let made = fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir);
        made.is_ok()
    });
    *DISK.lock().unwrap_or_else(|e| e.into_inner()) = made.clone().map(|dir| Disk {
        dir,
        files: HashMap::new(),
        total: 0,
    });
    if let Some(dir) = made {
        let _ = std::thread::Builder::new()
            .name("meow-cache-list".into())
            .spawn(move || list(&dir));
    }
}

fn list(dir: &PathBuf) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let found: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some((
                entry.file_name().into_string().ok()?,
                meta.len(),
                meta.modified().ok()?,
            ))
        })
        .collect();
    with(|disk| {
        if disk.dir != *dir {
            return;
        }
        for (name, size, used) in found {
            // A file this run already wrote is listed as it is now.
            if let Entry::Vacant(place) = disk.files.entry(name) {
                place.insert((size, used));
                disk.total += size;
            }
        }
        disk.evict();
    });
}

impl Disk {
    fn forget(&mut self, name: &str) {
        if let Some((size, _)) = self.files.remove(name) {
            self.total = self.total.saturating_sub(size);
        }
        let _ = fs::remove_file(self.dir.join(name));
    }

    fn evict(&mut self) {
        if self.total <= DISK_BYTES && self.files.len() <= DISK_FILES {
            return;
        }
        let mut oldest: Vec<_> = self
            .files
            .iter()
            .map(|(name, &(_, used))| (used, name.clone()))
            .collect();
        oldest.sort_unstable();
        for (_, name) in oldest {
            if self.total <= DISK_BYTES / 10 * 9 && self.files.len() <= DISK_FILES / 10 * 9 {
                break;
            }
            self.forget(&name);
        }
    }
}

fn hash(parts: &[&str]) -> String {
    let mut context = aws_lc_rs::digest::Context::new(&aws_lc_rs::digest::SHA256);
    for part in parts {
        context.update(&(part.len() as u64).to_le_bytes());
        context.update(part.as_bytes());
    }
    let digest = context.finish();
    digest.as_ref()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The file of `key`: its URL's hash first, so every site's copy of one URL is found by it.
fn name(key: &Key) -> String {
    let jar = if key.first_party { "own" } else { "third" };
    format!("{}-{}", hash(&[&key.url]), hash(&[&key.site, jar]))
}

fn secs(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The file's text before the body: one string a line, a present one marked `+`. `None` when a string holds a line
/// break, which no URL or header does.
fn head(key: &Key, saved: &Saved) -> Option<String> {
    let hit = &saved.hit;
    let (stored, lifetime) = (
        secs(saved.stored).to_string(),
        saved.lifetime.as_secs().to_string(),
    );
    let length = hit.bytes.len().to_string();
    let first_party = if key.first_party { "own" } else { "third" };
    let fields = [
        Some(key.site.as_str()),
        Some(key.url.as_str()),
        Some(first_party),
        Some(stored.as_str()),
        Some(lifetime.as_str()),
        Some(length.as_str()),
        Some(hit.final_url.as_str()),
        hit.charset.as_deref(),
        hit.content_type.as_deref(),
        hit.content_disposition.as_deref(),
        hit.csp.as_deref(),
        hit.last_modified.as_deref(),
        saved.etag.as_deref(),
        Some(hit.referrer_policy.as_str()),
    ];
    let mut out = format!("{MAGIC}\n");
    for field in fields {
        if field.is_some_and(|text| text.contains('\n')) {
            return None;
        }
        out.push_str(field.map_or("-", |_| "+"));
        out.push_str(field.unwrap_or_default());
        out.push('\n');
    }
    (out.len() <= MAX_HEAD_BYTES).then_some(out)
}

fn parse(key: &Key, raw: &[u8]) -> Option<Saved> {
    let mut rest = raw;
    let mut line = || {
        let end = rest.iter().take(MAX_HEAD_BYTES).position(|&b| b == b'\n')?;
        let text = std::str::from_utf8(&rest[..end]).ok()?.to_owned();
        rest = &rest[end + 1..];
        Some(text)
    };
    if line()? != MAGIC {
        return None;
    }
    let mut field = || line().map(|text| text.strip_prefix('+').map(str::to_owned));
    let same = field()?? == key.site && field()?? == key.url;
    if !same || (field()?? == "own") != key.first_party {
        return None;
    }
    let stored = UNIX_EPOCH.checked_add(Duration::from_secs(field()??.parse().ok()?))?;
    let lifetime = Duration::from_secs(field()??.parse().ok()?);
    let length: usize = field()??.parse().ok()?;
    let final_url = field()??;
    let (charset, content_type, content_disposition) = (field()?, field()?, field()?);
    let (csp, last_modified, etag) = (field()?, field()?, field()?);
    let referrer_policy = ReferrerPolicy::parse(field()?.as_deref());
    // A length that does not match is a file cut short or put there by something else.
    (rest.len() == length).then(|| Saved {
        hit: Hit {
            bytes: Arc::new(rest.to_vec()),
            charset,
            final_url,
            content_type,
            content_disposition,
            csp,
            referrer_policy,
            last_modified,
        },
        etag,
        stored,
        lifetime,
    })
}

/// The saved response of `key`, if there is one. Reading it marks it used.
pub(crate) fn load(key: &Key) -> Option<Saved> {
    let name = name(key);
    let path = with(|disk| disk.dir.join(&name))?;
    let file = fs::File::open(&path).ok()?;
    let cap = (MAX_ENTRY_BYTES + MAX_HEAD_BYTES) as u64;
    let mut raw = Vec::new();
    (&file).take(cap + 1).read_to_end(&mut raw).ok()?;
    let saved = (raw.len() as u64 <= cap)
        .then(|| parse(key, &raw))
        .flatten();
    if saved.is_none() {
        with(|disk| disk.forget(&name));
        return None;
    }
    let now = SystemTime::now();
    let _ = file.set_modified(now);
    with(|disk| {
        if let Some((_, used)) = disk.files.get_mut(&name) {
            *used = now;
        }
    });
    saved
}

/// Save `key`'s response in place of any older one.
pub(crate) fn save(key: &Key, saved: &Saved) {
    static UNIQUE: AtomicU64 = AtomicU64::new(0);
    let name = name(key);
    let Some(dir) = with(|disk| disk.dir.clone()) else {
        return;
    };
    let Some(head) = head(key, saved) else {
        return remove(key);
    };
    let part = dir.join(format!(
        "part-{}-{}",
        std::process::id(),
        UNIQUE.fetch_add(1, Ordering::Relaxed)
    ));
    let write = || -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)?;
        file.write_all(head.as_bytes())?;
        file.write_all(&saved.hit.bytes)?;
        fs::rename(&part, dir.join(&name))
    };
    if write().is_err() {
        let _ = fs::remove_file(&part);
        return remove(key);
    }
    let size = (head.len() + saved.hit.bytes.len()) as u64;
    with(|disk| {
        if let Some((old, _)) = disk.files.insert(name, (size, SystemTime::now())) {
            disk.total = disk.total.saturating_sub(old);
        }
        disk.total += size;
        disk.evict();
    });
}

pub(crate) fn remove(key: &Key) {
    let name = name(key);
    with(|disk| disk.forget(&name));
}

/// Drop every site's copy of `url`. The folder is asked, not the list, which may still be being made.
pub(crate) fn remove_url(url: &str) {
    let prefix = format!("{}-", hash(&[url]));
    with(|disk| {
        let names: Vec<String> = fs::read_dir(&disk.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with(&prefix))
            .collect();
        for name in names {
            disk.forget(&name);
        }
    });
}
