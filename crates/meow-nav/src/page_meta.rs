//! What a page says about itself: the title to show for it and a `<meta http-equiv="refresh">`
//! redirect. Both are pure functions over strings the shell pulls out of the document.

use std::time::Duration;
use url::Url;

/// Longest title shown, in characters, ellipsis included.
pub const TITLE_MAX: usize = 80;
/// Longest refresh delay honoured: an hour. Larger values are clamped, not ignored.
pub const REFRESH_MAX_SECS: u64 = 3600;

/// The title to show for a page: `raw` (the `<title>` text) with every run of whitespace and
/// control characters collapsed to one space, trimmed, cut to [`TITLE_MAX`] characters with `…`.
/// Empty after that: the site of `url` — its host, or the file name of a `file:` page — else `url`
/// itself, cut the same way. It is text, never markup: a title of `<b>x</b>` stays those literal
/// characters.
pub fn display_title(raw: &str, url: &str) -> String {
    let clean = collapse(raw);
    if !clean.is_empty() {
        return cut(clean);
    }
    cut(collapse(&site_of(url).unwrap_or_else(|| url.to_owned())))
}

/// The site a URL is filed under: its host, the last path segment for a `file:` URL (a local page
/// has no host), and `None` when the URL has neither.
pub fn site_of(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    if let Some(host) = url.host_str() {
        return Some(host.to_owned());
    }
    if url.scheme() == "file" {
        return url
            .path_segments()
            .and_then(|mut segments| segments.next_back())
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
    }
    None
}

fn collapse(s: &str) -> String {
    let mut out = String::new();
    for word in s.split(|c: char| c.is_whitespace() || c.is_control()) {
        let word: String = word.chars().filter(|c| !is_title_control(*c)).collect();
        if !word.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&word);
        }
    }
    out
}

/// Strip U+200B, direction controls and the other invisible separators, keeping U+200C (the
/// zero-width non-joiner spells a letter in Persian and the Indic scripts) and U+200D for joined
/// emoji.
fn is_title_control(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}' | '\u{061C}' | '\u{200B}' | '\u{200E}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
    )
}

fn cut(s: String) -> String {
    if s.chars().count() <= TITLE_MAX {
        return s;
    }
    let mut t: String = s.chars().take(TITLE_MAX - 1).collect();
    t.push('…');
    t
}

/// A parsed `<meta http-equiv="refresh">`: go to `url` after `delay`.
#[derive(Debug, PartialEq, Eq)]
pub struct Refresh {
    pub delay: Duration,
    pub url: Url,
}

/// Parse the `content` of a refresh meta against the page's `base`: `N`, then `;` or `,`, then either
/// `url=TARGET` (case-insensitive, spaces around the `=` allowed, optional quotes) or a bare `TARGET`
/// — the form an HTTP `Refresh` header uses. `N` is seconds and may be fractional, clamped to
/// [`REFRESH_MAX_SECS`]. `None` for a bare `N` (a reload loop is not offered), a missing or
/// non-numeric `N`, or a target that does not resolve to a URL. The scheme rules are the
/// navigator's, not checked here.
pub fn parse_refresh(content: &str, base: &Url) -> Option<Refresh> {
    let (secs, rest) = content.split_once([';', ','])?;
    let secs = secs.trim();
    if secs.is_empty() {
        return None;
    }
    let secs: f64 = secs
        .parse::<f64>()
        .ok()
        .filter(|secs| secs.is_finite() && *secs >= 0.0)?;
    let rest = rest.trim();
    // `url=TARGET` and a bare `TARGET` are both the meta form and the old header form; the name is
    // case-insensitive and may have spaces around the `=` (audit 04 finding 3).
    let target = match rest.split_once('=') {
        Some((name, value)) if name.trim().eq_ignore_ascii_case("url") => value.trim(),
        _ => rest,
    };
    let target = target.trim_matches(['"', '\'']).trim();
    if target.is_empty() {
        return None;
    }
    let url = base.join(target).ok()?;
    Some(Refresh {
        delay: Duration::from_secs_f64(secs.min(REFRESH_MAX_SECS as f64)),
        url,
    })
}
