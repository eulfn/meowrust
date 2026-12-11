//! The settings file: `$XDG_CONFIG_HOME/meowrust/settings` (else `~/.config/meowrust/settings`), read once
//! at start. One `key = value` per line, `#` starts a comment line. A bad line or value is reported on
//! stderr and ignored, never an error: the browser starts with the default for that key.
//!
//! Keys: `search` (an http(s) URL that takes a `q` query), `home` (an http(s) URL for Alt+Home when the
//! window opened without a target), `zoom` (0.25 to 5.0, the zoom new tabs open at and Ctrl+0 returns to)
//! and `scheme` (`light`, `dark` or `auto`, the last meaning "ask the desktop").

use std::path::PathBuf;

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

/// The file's path.
pub fn path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("meowrust")
        .join("settings")
}

/// Read the file; a missing file is the defaults, silently. Every complaint goes to stderr.
pub fn load() -> Settings {
    let text = match std::fs::read_to_string(path()) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
        Err(error) => {
            let path = path();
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
            "search" => web_url(value).map(|url| settings.search = Some(url)),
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
