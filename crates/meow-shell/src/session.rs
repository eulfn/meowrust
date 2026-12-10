//! The URLs of the last run's open tabs, one per line, so a restart or a crash reopens them (D84).
//! The caller decides what goes in ([`Navigator::restore_url`](crate::nav::Navigator::restore_url)):
//! only an `http`/`https` URL reached by GET, never a form POST's result and never a local file. The
//! file holds URLs, never page content.

use std::path::{Path, PathBuf};

use meow_nav::Url;

/// Most tabs a launch restores. A bound on the startup fetches a crash could leave behind; every tab
/// is still saved, so nothing is lost from the file.
pub const MAX_TABS: usize = 16;

const SESSION_FILE: &str = "session";

/// `$XDG_DATA_HOME/meowrust/session` (or the data home a test gives it).
pub struct Session {
    path: PathBuf,
}

impl Session {
    pub fn new() -> Self {
        Self::for_data_home(crate::store::data_home())
    }

    pub fn for_data_home(home: impl AsRef<Path>) -> Self {
        Self {
            path: home.as_ref().join("meowrust").join(SESSION_FILE),
        }
    }

    /// The saved path, for a test that checks what was written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Write `urls` atomically: a temp file beside the target, renamed over it, so a crash while
    /// writing leaves the previous session whole instead of a truncated one. An empty list removes
    /// the file, so a launch with no session opens the start page. A write failure is reported and
    /// ignored: losing the session must never take the window down.
    pub fn save(&self, urls: &[String]) {
        if urls.is_empty() {
            let _ = std::fs::remove_file(&self.path);
            return;
        }
        let Some(dir) = self.path.parent() else {
            return;
        };
        let mut text = String::new();
        for url in urls {
            text.push_str(url);
            text.push('\n');
        }
        let tmp = self.path.with_extension("tmp");
        let result = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, &self.path));
        if let Err(error) = result {
            eprintln!("meow-shell: cannot save the session: {error}");
        }
    }

    /// The saved URLs, in order. A missing, empty, unreadable or corrupt file is no session (`[]`):
    /// a bad file must never stop the window opening. Every line is re-checked as an `http`/`https`
    /// URL, so a hand-edited file cannot make the shell open a local path or an internal page.
    pub fn load(&self) -> Vec<String> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return vec![];
        };
        text.lines()
            .map(str::trim)
            .filter(|line| is_web_url(line))
            .take(MAX_TABS)
            .map(str::to_owned)
            .collect()
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

fn is_web_url(line: &str) -> bool {
    Url::parse(line).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|h| !h.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("meow-session-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn only_web_urls_are_kept_from_a_hand_edited_file() {
        let home = home("filter");
        let session = Session::for_data_home(&home);
        std::fs::create_dir_all(home.join("meowrust")).unwrap();
        std::fs::write(
            session.path(),
            "file:///etc/passwd\nmeow://start\njavascript:alert(1)\nhttps://ok.example/\n",
        )
        .unwrap();
        assert_eq!(session.load(), vec!["https://ok.example/".to_owned()]);
        let _ = std::fs::remove_dir_all(&home);
    }
}
