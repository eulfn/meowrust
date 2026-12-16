//! Test support shared by this crate's integration tests and its unit tests.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A directory of this test's own under the checkout's `target/tmp`, removed when the guard drops —
/// which a failed assertion's unwind still runs. Tests used to build `std::env::temp_dir()` paths and
/// delete them by hand; a panic skipped that line, and `/tmp` (RAM on the laptop) collected them.
#[derive(Debug)]
pub struct TmpDir(PathBuf);

impl TmpDir {
    pub fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = root().join(format!("{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test temp dir");
        Self(dir)
    }

    /// The directory, for the call sites that name it rather than deref to it. A test binary that
    /// only ever derefs leaves this unused, which is not an error in a shared support file.
    #[allow(dead_code)]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Deref for TmpDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TmpDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `target/tmp` of the checkout: every cargo test binary runs from `target/<profile>/deps`.
fn root() -> PathBuf {
    let exe = std::env::current_exe().expect("test binary path");
    exe.parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("the target directory")
        .join("tmp")
}
