//! The settings file: `$XDG_CONFIG_HOME/meowrust/settings` (else `~/.config/meowrust/settings`), read once
//! at start; with neither variable an absolute path there is no settings file (S1). One `key = value` per line, `#` starts a comment line. A bad line or value is reported on
//! stderr and ignored, never an error: the browser starts with the default for that key.
//!
//! Keys: `search` (an https URL that takes a `q` query; S3: http would send every search in the clear), `home` (an http(s) URL for Alt+Home when the
//! window opened without a target), `zoom` (0.25 to 5.0, the zoom new tabs open at and Ctrl+0 returns to)
//! and `scheme` (`light`, `dark` or `auto`, the last meaning "ask the desktop").

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use meow_nav::Url;

/// What the file set; `None` is "not set, or not usable".
#[derive(Debug, Default, PartialEq)]
pub struct Settings {
    pub search: Option<Url>,
    pub home: Option<Url>,
    pub zoom: Option<f32>,
    /// `Some(true)` for `scheme = dark`, `Some(false)` for `light`.
    pub dark: Option<bool>,
}

/// The most of the file that is read (S2): a settings file is a few lines.
pub const MAX_BYTES: u64 = 64 * 1024;

/// The file's path, from the environment; see [`path_from`].
pub fn path() -> Option<PathBuf> {
    path_from(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

/// The file's path from the values of `XDG_CONFIG_HOME` and `HOME`, or `None` when neither is an absolute
/// path. A relative or empty value is ignored, as the XDG spec says. S1: never the current directory, which
/// may be a downloads folder that anyone can put a `meowrust/settings` into.
pub fn path_from(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |v: OsString| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    let config = match xdg.and_then(absolute) {
        Some(dir) => dir,
        None => home.and_then(absolute)?.join(".config"),
    };
    Some(config.join("meowrust").join("settings"))
}

/// The file's text, or `None` when there is no file. S2: only a regular file is read (a FIFO would block
/// the start, a device might never end), and at most [`MAX_BYTES`] of it; a bigger file is an error.
pub fn read(path: &Path) -> std::io::Result<Option<String>> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !meta.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    let mut text = String::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_BYTES {
        return Err(std::io::Error::other(format!(
            "larger than {MAX_BYTES} bytes"
        )));
    }
    Ok(Some(text))
}

/// Read the file; a missing file is the defaults, silently. Every complaint goes to stderr.
pub fn load() -> Settings {
    let Some(path) = path() else {
        return Settings::default();
    };
    let text = match read(&path) {
        Ok(Some(text)) => text,
        Ok(None) => return Settings::default(),
        Err(error) => {
            eprintln!(
                "meow-shell: settings: cannot read {}: {error}",
                path.display()
            );
            return Settings::default();
        }
    };
    let (settings, complaints) = parse(&text);
    for complaint in complaints {
        eprintln!("meow-shell: settings: {complaint}");
    }
    settings
}

fn web_url(value: &str) -> Result<Url, String> {
    match Url::parse(value) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => Ok(url),
        _ => Err(format!("{value:?} is not an http(s) URL")),
    }
}

/// S3: a search engine must be https, or every search typed goes out in the clear.
fn https_url(value: &str) -> Result<Url, String> {
    match web_url(value)? {
        url if url.scheme() == "https" => Ok(url),
        _ => Err(format!("{value:?} is not an https URL")),
    }
}

/// The settings in `text`, and one message per line that was ignored.
pub fn parse(text: &str) -> (Settings, Vec<String>) {
    let mut settings = Settings::default();
    let mut complaints = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            complaints.push(format!("line {}: expected key = value", number + 1));
            continue;
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        let outcome = match key.as_str() {
            "search" => https_url(value).map(|url| settings.search = Some(url)),
            "home" => web_url(value).map(|url| settings.home = Some(url)),
            "zoom" => match value.parse::<f32>() {
                Ok(zoom) if (0.25..=5.0).contains(&zoom) => {
                    settings.zoom = Some(zoom);
                    Ok(())
                }
                _ => Err(format!("{value:?} is not a zoom between 0.25 and 5")),
            },
            "scheme" => match value.to_ascii_lowercase().as_str() {
                "dark" | "light" | "auto" => {
                    settings.dark = match value.to_ascii_lowercase().as_str() {
                        "dark" => Some(true),
                        "light" => Some(false),
                        _ => None,
                    };
                    Ok(())
                }
                _ => Err(format!("{value:?} is not light, dark or auto")),
            },
            _ => Err(format!("unknown key {key:?}")),
        };
        if let Err(message) = outcome {
            complaints.push(format!("line {}: {message}", number + 1));
        }
    }
    (settings, complaints)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn good_values_are_read() {
        let text = "# mine\nsearch = https://s.test/find\nhome=https://h.test/\n\
                    zoom = 1.5\nscheme = Dark\n";
        let (settings, complaints) = parse(text);
        assert!(complaints.is_empty(), "{complaints:?}");
        assert_eq!(settings.search.unwrap().as_str(), "https://s.test/find");
        assert_eq!(settings.home.unwrap().as_str(), "https://h.test/");
        assert_eq!(settings.zoom, Some(1.5));
        assert_eq!(settings.dark, Some(true));
    }

    #[test]
    fn bad_values_are_ignored_with_a_message_each() {
        let text = "search = javascript:1\nhome = nope\nzoom = 99\nzoom = nan\n\
                    scheme = blue\ncolour = 1\njunk\n";
        let (settings, complaints) = parse(text);
        assert_eq!(settings, super::Settings::default());
        assert_eq!(complaints.len(), 7, "{complaints:?}");
        assert!(complaints[0].starts_with("line 1:"), "{complaints:?}");
    }

    #[test]
    fn a_bad_line_does_not_stop_the_good_ones_after_it() {
        let (settings, complaints) = parse("zoom = 0\nzoom = 2\nscheme = auto\n");
        assert_eq!(settings.zoom, Some(2.0));
        assert_eq!(settings.dark, None);
        assert_eq!(complaints.len(), 1);
    }
}
