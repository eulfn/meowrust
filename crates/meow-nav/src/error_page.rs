//! The built-in page for a failed load (D44): one renderer for every [`LoadError`], so the pages share
//! a layout and wording and nothing page-controlled reaches the HTML unescaped.

use std::path::Path;

use crate::{LoadError, Url, view::BUILT_IN_STYLE};

/// `s` safe in an HTML text node and in a single- or double-quoted attribute value.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The error page is itself a page, under the shell's 2 MiB text cap. An over-long URL or detail would
/// otherwise be clipped away by that cap and the user would see "too much text" instead of the reason
/// (f0dc329 review 2). A few hundred characters are enough to recognise the address; say when we stop.
const MAX_SHOWN_CHARS: usize = 256;

fn clipped(s: &str) -> String {
    let mut chars = s.chars();
    let mut out: String = chars.by_ref().take(MAX_SHOWN_CHARS).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

/// A short phrase for the status codes a user is likely to meet; empty for the rest.
fn status_phrase(code: u16) -> &'static str {
    match code {
        400 => " (bad request)",
        401 => " (sign-in required)",
        403 => " (forbidden)",
        404 => " (not found)",
        410 => " (gone)",
        429 => " (too many requests)",
        500 => " (server error)",
        502 => " (bad gateway)",
        503 => " (service unavailable)",
        504 => " (gateway timeout)",
        _ => "",
    }
}

/// `url` as a link target only when it is an address the browser opens (never `javascript:` and the
/// like), so "Try again" cannot be turned into anything else.
fn retry_target(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    ["http://", "https://", "file://"]
        .iter()
        .any(|p| lower.starts_with(p))
        .then(|| url.to_owned())
}

/// The two controls a certificate page carries, as links the shell acts on rather than loads (D81).
/// They are absolute URLs in this browser's own scheme, so a click on one reaches the shell down the
/// normal link path; the shell acts on one only while its certificate page is the page on screen.
pub const CERT_CONTINUE: &str = "meow:cert-continue";
pub const CERT_BACK: &str = "meow:cert-back";

/// Which certificate-page control `url` is, if any. `None` for every other address, including the
/// pages' own links to the site: only these two are the shell's own actions.
pub fn cert_control(url: &Url) -> Option<CertControl> {
    if url.scheme() != "meow" {
        return None;
    }
    match url.path() {
        "cert-continue" => Some(CertControl::Continue),
        "cert-back" => Some(CertControl::Back),
        _ => None,
    }
}

/// What a click on a certificate page asks the shell to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertControl {
    /// "Continue anyway": accept this host's certificate for the run and load the page again.
    Continue,
    /// "Go back": the history step the page took the user away from.
    Back,
}

/// The error page for `error`: a title, one plain sentence saying what happened, the address, the
/// technical detail when there is one, a hint when one helps (a typo check for DNS and bad
/// addresses), and "Try again" (a link to the same address, which loads it afresh) when there is an
/// address to retry. All text is escaped.
pub fn error_page_html(error: &LoadError) -> String {
    // (sentence, address shown, detail, hint, address to retry)
    let (sentence, shown, detail, hint, retry): (
        String,
        &str,
        Option<&str>,
        Option<&str>,
        Option<String>,
    ) = match error {
        LoadError::Dns { url } => (
            "The server for this address could not be found.".to_owned(),
            url,
            None,
            Some("Check the address for typos."),
            retry_target(url),
        ),
        LoadError::Connect { url, detail } => (
            "The server did not accept the connection.".to_owned(),
            url,
            Some(detail),
            None,
            retry_target(url),
        ),
        LoadError::Timeout { url } => (
            "The server took too long to answer.".to_owned(),
            url,
            None,
            None,
            retry_target(url),
        ),
        LoadError::Status { url, code } => (
            format!(
                "The server answered with HTTP status {code}{}.",
                status_phrase(*code)
            ),
            url,
            None,
            None,
            retry_target(url),
        ),
        LoadError::TooLarge { url, limit } => (
            format!("This page is larger than the {limit} byte limit, so it was not loaded."),
            url,
            None,
            None,
            retry_target(url),
        ),
        LoadError::Download { path, detail } => (
            "The download could not be saved.".to_owned(),
            path,
            Some(detail),
            None,
            None,
        ),
        LoadError::FileUnreadable { path, detail } => (
            "The file could not be read.".to_owned(),
            path,
            Some(detail),
            None,
            Url::from_file_path(Path::new(path)).ok().map(String::from),
        ),
        LoadError::BadUrl { input } => (
            "That is not an address meowrust can open.".to_owned(),
            input,
            None,
            Some("Check it for typos, or type search words instead."),
            None,
        ),
        LoadError::Refused { url, reason } => (
            "meowrust did not open this link.".to_owned(),
            url,
            Some(reason),
            None,
            None,
        ),
        // D81: the one failure the user may overrule — except for an HSTS host, where RFC 6797 12.1
        // withholds the recourse; the page then carries only "Go back".
        LoadError::Certificate {
            host,
            reason,
            overridable,
            ..
        } => (
            "The certificate for this site could not be verified.".to_owned(),
            host,
            Some(reason),
            (!*overridable).then_some(
                "This site asked to be reached over https only, so its certificate cannot be overridden.",
            ),
            None,
        ),
    };
    let shown = clipped(shown);
    let detail = detail.map(clipped);
    let mut body = format!("<p>{}</p>", esc(&sentence));
    if !shown.is_empty() {
        body.push_str(&format!("<p><code>{}</code></p>", esc(&shown)));
    }
    if let Some(detail) = &detail {
        body.push_str(&format!("<p><small>Details: {}</small></p>", esc(detail)));
    }
    if let Some(hint) = hint {
        body.push_str(&format!("<p>{}</p>", esc(hint)));
    }
    if let Some(retry) = retry {
        body.push_str(&format!("<p><a href=\"{}\">Try again</a></p>", esc(&retry)));
    }
    if let LoadError::Certificate { overridable, .. } = error {
        // The controls the shell acts on (D81), each a plain link so a keyboard Enter works, and no form
        // or script: the exception is granted by a click on this page and by nothing else. An HSTS host
        // gets only "Go back" — RFC 6797 12.1 gives the user no way to override its certificate error.
        if *overridable {
            body.push_str(&format!(
                "<p><a href=\"{CERT_CONTINUE}\">Continue anyway</a> · \
                 <a href=\"{CERT_BACK}\">Go back</a></p>\
                 <p><small>Continuing stops meowrust checking this site's certificate until it exits. \
                 Nothing is remembered after that.</small></p>"
            ));
        } else {
            body.push_str(&format!("<p><a href=\"{CERT_BACK}\">Go back</a></p>"));
        }
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Cannot load page</title>{BUILT_IN_STYLE}</head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Cannot load this page</h1>{body}\
         <p><small>Ctrl+L enter another address, Alt+Left back, F5 reload.</small></p></body></html>"
    )
}
