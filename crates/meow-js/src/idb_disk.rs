//! `indexedDB` on disk: each site's databases, as the prelude serialises them, in one file of its own
//! under `<storage dir>/indexeddb/`, named and checked like a `localStorage` file (the first line is the
//! origin, so a collision or a planted file is not another site's data). A save past the site's quota
//! or the total is refused, and the transaction that asked for it aborts. The file is written at most
//! once a second from [`crate::Js::tick`] and when the engine is dropped.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// One site's databases, as serialised text.
pub(crate) const IDB_QUOTA: usize = 16 << 20;
/// Every site's database files together, each counted as at least the storage file floor.
const IDB_TOTAL_QUOTA: u64 = 64 << 20;

/// The database file beside a site's `localStorage` file.
pub(crate) fn idb_path(store: &Path) -> Option<PathBuf> {
    Some(store.parent()?.join("indexeddb").join(store.file_name()?))
}

/// The saved databases of `origin`, or `None` when there are none or the file is another origin's.
pub(crate) fn load(path: &Path, origin: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let (stored, body) = text.split_once('\n')?;
    (stored == origin).then(|| body.to_owned())
}

/// Whether `text` may replace what `path` holds: under the site's quota, and with every other site's
/// file under the total.
pub(crate) fn admit(path: &Path, origin: &str, text: &str) -> Result<(), String> {
    if text.len() > IDB_QUOTA {
        return Err(format!(
            "the site's databases are over the {} MiB quota",
            IDB_QUOTA >> 20
        ));
    }
    let floor = crate::STORAGE_FILE_FLOOR;
    let others: u64 = path
        .parent()
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path() != path && e.path().extension().is_some_and(|x| x == "json"))
                .map(|e| e.metadata().map_or(0, |m| m.len()).max(floor))
                .sum()
        })
        .unwrap_or(0);
    let mine = (origin.len() + 1 + text.len()) as u64;
    if others + mine.max(floor) > IDB_TOTAL_QUOTA {
        return Err("the saved databases of every site are over their total quota".to_owned());
    }
    Ok(())
}

/// The save waiting to be written: the file, its origin and the text.
#[derive(Default)]
pub(crate) struct IdbDisk {
    pending: Option<(PathBuf, String, String)>,
    last: Option<Instant>,
}

impl IdbDisk {
    pub(crate) fn stage(&mut self, path: PathBuf, origin: String, text: String) {
        self.pending = Some((path, origin, text));
    }

    /// Writes the staged save when one is waiting and a second has passed since the last write (or
    /// `force`). A site with no databases left has its file removed.
    pub(crate) fn flush(&mut self, force: bool, now: Instant) -> std::io::Result<()> {
        if !force
            && self
                .last
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1))
        {
            return Ok(());
        }
        let Some((path, origin, text)) = self.pending.take() else {
            return Ok(());
        };
        self.last = Some(now);
        let result = if text.is_empty() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            crate::write_atomic(&path, &format!("{origin}\n{text}"))
        };
        if result.is_err() {
            self.pending = Some((path, origin, text));
        }
        result
    }
}
