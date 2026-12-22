//! What the browser keeps for its user, as files: bookmarks and history, the last run's tabs, and the settings.
//! No window and no engine in here, so both browsers of this repository read and write the same profile.

use std::path::PathBuf;

pub mod session;
pub mod settings;
pub mod store;

/// The temp-dir guard the tests use: one file, shared with the shell's tests.
#[cfg(test)]
#[path = "../../meow-shell/tests/common/mod.rs"]
mod test_tmp;

/// Where crash reports go: `$XDG_STATE_HOME/meowrust/crashes`, or the spec's `~/.local/state` fallback.
/// `None` when neither names an absolute directory (S1): a relative `XDG_STATE_HOME` is ignored like
/// any other, and a crash report must not land in the working directory.
pub fn crashes_dir() -> Option<PathBuf> {
    let state = store::dir_from_env("XDG_STATE_HOME", ".local/state")?;
    Some(state.join("meowrust").join("crashes"))
}
