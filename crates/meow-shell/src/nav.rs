//! The window-free half of navigation: what a typed entry, back, forward and reload load, and what
//! the window shows when a load fails. `main.rs` only maps keys to these calls and swaps documents.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use meow_nav::download;
use meow_nav::view::{self, BUILT_IN_STYLE, Kind, escape};
use meow_nav::{History, LoadError, Reached, Url, parse_entry, without_userinfo};
use meow_net::ReferrerPolicy;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::session::MAX_OPEN_TABS;
use crate::store::{Known, Store, Suggestion, prefix_match};
use crate::{WindowName, new_window_name};

/// Longest URL that may become a navigation: Chrome's 2 MiB limit. A page that sets `location.href` to a
/// fresh URL of that size each time it loads (a 1 MiB `#fragment` plus a counter never reaches the
/// server) would otherwise queue one per navigation, and the tab would carry it in its history for ever.
/// Every navigation funnels through [`Navigator::go_from_next`], so the cap is enforced there;
/// `LinkNav` also drops an over-long request before it is queued at all.
pub const MAX_URL_BYTES: usize = 2 * 1024 * 1024;

/// The URL a response names, with any userinfo its `Location` carried removed. A redirect can put a
/// password on disk even when the address the user typed had none; a non-URL string is left alone.
fn clean_final_url(s: &str) -> String {
    Url::parse(s)
        .map(|url| without_userinfo(url).to_string())
        .unwrap_or_else(|_| s.to_owned())
}

/// The form a URL compares in as a history entry: userinfo and fragment removed. History drops
/// userinfo, and a fragment never reaches the server, so the same address with another fragment is
/// the same entry.
fn entry_url(url: &Url) -> Url {
    let mut url = without_userinfo(url.clone());
    url.set_fragment(None);
    url
}

/// The request keeps its userinfo (ureq turns it into `Authorization: Basic`; that is the only way to
/// reach a Basic-auth site here), but an error page and its "Try again" link are on screen and must
/// not carry the password. Errors meow-net builds name the request URL, so clean them at the boundary.
fn clean_error(error: LoadError) -> LoadError {
    match error {
        LoadError::Dns { url } => LoadError::Dns {
            url: clean_final_url(&url),
        },
        LoadError::Connect { url, detail } => LoadError::Connect {
            url: clean_final_url(&url),
            detail,
        },
        LoadError::Timeout { url } => LoadError::Timeout {
            url: clean_final_url(&url),
        },
        LoadError::Status { url, code } => LoadError::Status {
            url: clean_final_url(&url),
            code,
        },
        LoadError::TooLarge { url, limit } => LoadError::TooLarge {
            url: clean_final_url(&url),
            limit,
        },
        LoadError::Refused { url, reason } => LoadError::Refused {
            url: clean_final_url(&url),
            reason,
        },
        LoadError::Certificate {
            url,
            host,
            reason,
            overridable,
            fingerprint,
        } => LoadError::Certificate {
            url: clean_final_url(&url),
            host,
            reason,
            overridable,
            fingerprint,
        },
        other => other,
    }
}

/// What a top-level response becomes (N1): the one rule the window's own navigation ([`load_http`]) and
/// the fetch a startup target or restored tab goes through ([`fetch_page`]) must share. Written once so
/// the copies stop disagreeing: a restored 4xx tab keeps its status in the title, and an attachment is
/// never rendered as a page in that site's origin (S11). The kind only — the body is read by the caller,
/// so the rule can run while it is still on the wire (`meow_net::document_from`).
enum TopLevel {
    /// Shown as the document: the response body, or the page drawn for an image or text file. A
    /// 4xx/5xx page carries its status in the title (F011/3).
    Page,
    /// A 4xx/5xx body that is not a page (or is an attachment): the built-in error page naming the
    /// status, never the body. The window's own navigation reports it as `LoadError::Status`, which
    /// renders this same page as a failed document.
    StatusPage,
    /// A 2xx body that is not a page: an image or a text document, which [`page_html`] draws.
    NotAPage,
    /// An attachment: only the user's own navigation may save it (S11), and nothing renders it.
    Attachment,
}

/// The rule: a 4xx/5xx body is shown only when it is a page and not an attachment, with the status
/// added to its title; an attachment is a download; anything else that is not a page is drawn by
/// [`page_html`].
fn top_level_view(
    url: &Url,
    content_type: Option<&str>,
    attachment: bool,
    status: u16,
) -> TopLevel {
    let page = view::kind(url, content_type) == Kind::Page;
    if (400..=599).contains(&status) {
        return if page && !attachment {
            TopLevel::Page
        } else {
            TopLevel::StatusPage
        };
    }
    if attachment {
        TopLevel::Attachment
    } else if page {
        TopLevel::Page
    } else {
        TopLevel::NotAPage
    }
}

/// GET the top-level URL through meow-net and return what the page shows ([`LoadedHttp`]): the final
/// URL and the HTML — the body for a page, the page this browser generates for an image or a text
/// file, or, when the response is meant to be downloaded, a small status page naming the file it was
/// saved as; [`top_level_view`] is the one rule for that choice (N1). meow-net reports the final URL
/// after redirects, so the document base, history and title bar name the real page. `downloaded` says
/// the response was saved rather than rendered; `script_policy` is the response's
/// `Content-Security-Policy`, when it carried one (S13), which the document's scripts are held to;
/// `refresh` is its `Refresh` header, parsed (B2), which the window queues like a meta refresh.
struct LoadedHttp {
    final_url: String,
    html: String,
    downloaded: bool,
    script_policy: Option<meow_net::ScriptPolicy>,
    refresh: Option<meow_nav::Refresh>,
    referrer_policy: ReferrerPolicy,
    /// The encoding the body was decoded with (`document.characterSet`) and the MIME type the shell
    /// decided (`document.contentType`).
    charset: &'static str,
    content_type: String,
    /// The response's `Last-Modified`, as sent: `document.lastModified` reports it verbatim.
    last_modified: Option<String>,
}
#[allow(clippy::too_many_arguments)]
fn load_http(
    url: &Url,
    downloads: Option<&Path>,
    download: Download,
    stop: &AtomicBool,
    initiator: Option<&str>,
    reached_via: Option<&str>,
    limit: usize,
    referrer_policy: ReferrerPolicy,
    form_policy: Option<(&meow_net::ScriptPolicy, &str)>,
) -> Result<LoadedHttp, LoadError> {
    // The full URL goes to meow-net: ureq reads its userinfo and sends `Authorization: Basic`, which
    // is the only way to reach a Basic-auth site in this browser (fbe57fd review blocker 1). The
    // response is fetched under the download cap, because whether it is a page (read with the page
    // cap) or a file (streamed) is the decision below; the request runs under the download budget
    // (no 30 s global, a 30 min body budget, D213), so a page read from this response is bounded by
    // its cap and that budget rather than the agent's global.
    let pending = match reached_via {
        // A load that revisits a history entry: the `SameSite=Strict` rule asks how that entry was
        // first reached, while `initiator` stays the load's own for `Referer` and the private-network
        // rule — a move or move-reload names none, as a typed load does not.
        Some(reached_via) => meow_net::document_download_revisiting(
            initiator,
            Some(reached_via),
            url.as_str(),
            referrer_policy,
            form_policy,
        ),
        None => meow_net::document_download_from_with_referrer_and_policy(
            initiator,
            url.as_str(),
            referrer_policy,
            form_policy,
        ),
    }
    .map_err(|e| clean_error(e.into()))?;
    let policy = pending.script_policy();
    let response_policy = pending.referrer_policy;
    let status = pending.status;
    let final_url = clean_final_url(&pending.final_url);
    let final_parsed = Url::parse(&final_url).unwrap_or_else(|_| without_userinfo(url.clone()));
    // B2/refresh: an HTTP `Refresh` header is the meta-refresh instruction, parsed against the URL
    // the body came from.
    let refresh = pending
        .refresh
        .as_deref()
        .and_then(|header| meow_nav::parse_refresh(header, &final_parsed));
    // N1: the rule reads only headers, so it runs before the body is read. An attachment then streams
    // into its file and a page is read whole, with the same `document_from` response either way.
    let attachment = download::should_download(
        pending.content_type.as_deref(),
        pending.content_disposition.as_deref(),
    );
    // `document.characterSet` and `document.contentType`: the encoding the body is decoded with and
    // the response's own type, kept whether the body is shown as a page or replaced by the download
    // or status page.
    let content_type = document_type(Some(&final_parsed), pending.content_type.as_deref());
    match top_level_view(
        &final_parsed,
        pending.content_type.as_deref(),
        attachment,
        status,
    ) {
        TopLevel::Page => {
            let loaded = pending
                .with_limit(limit)
                .read()
                .map_err(|e| clean_error(e.into()))?;
            let (page, charset) = page_html(&final_parsed, &loaded);
            // A 4xx/5xx body that is a page keeps its status in the title (F011/3).
            let html = if (400..=599).contains(&status) {
                status_title(&page, status)
            } else {
                page
            };
            Ok(LoadedHttp {
                final_url,
                html,
                downloaded: false,
                script_policy: policy,
                refresh,
                referrer_policy: response_policy,
                charset,
                content_type,
                last_modified: loaded.last_modified.clone(),
            })
        }
        // An image or a text file: `page_html` draws it on a page of this browser's own.
        TopLevel::NotAPage => {
            let loaded = pending
                .with_limit(limit)
                .read()
                .map_err(|e| clean_error(e.into()))?;
            let (html, charset) = page_html(&final_parsed, &loaded);
            Ok(LoadedHttp {
                final_url,
                html,
                downloaded: false,
                script_policy: policy,
                refresh,
                referrer_policy: response_policy,
                charset,
                content_type,
                last_modified: loaded.last_modified.clone(),
            })
        }
        TopLevel::StatusPage => Err(LoadError::Status {
            url: clean_final_url(url.as_str()),
            code: status,
        }),
        TopLevel::Attachment => {
            let name = download::file_name(pending.content_disposition.as_deref(), &final_parsed);
            // The body is written into a temporary file beside the target as it arrives, so a file
            // larger than the page cap saves without ever being held in memory whole.
            let html = attachment_html(&final_url, &name, downloads, download, stop, |dir| {
                download::save_stream(dir, &name, |file| pending.stream(file, stop).map(|_| ()))
                    .map_err(|err| err.to_string())
            })?;
            Ok(LoadedHttp {
                final_url,
                html,
                downloaded: true,
                script_policy: policy,
                refresh: None,
                referrer_policy: response_policy,
                charset: "UTF-8",
                content_type,
                last_modified: None,
            })
        }
    }
}

/// The page shown in place of an attachment, for a GET's answer and a form POST's alike: `save` writes
/// the file into the downloads directory when this navigation may, and the page names it. The caller
/// marks it `downloaded`, so it is not a history entry (B2): recorded under the attachment's URL, Back,
/// Forward and Reload would fetch the attachment again with `Download::Allow` and save it.
fn attachment_html(
    final_url: &str,
    name: &str,
    downloads: Option<&Path>,
    download: Download,
    stop: &AtomicBool,
    save: impl FnOnce(&Path) -> Result<PathBuf, String>,
) -> Result<String, LoadError> {
    // S11: a navigation the user did not start does not write a file. The page names what the
    // response is and offers the link, and a click on that link is the user's own navigation.
    if download == Download::Refuse {
        return Ok(script_download_page(final_url, name));
    }
    // S1: with no downloads directory (no `HOME`, or one that is not absolute) there is nowhere the
    // user chose to put this file, and the working directory is not a substitute. A named error page
    // says so; nothing is written anywhere.
    let Some(dir) = downloads else {
        return Err(LoadError::Download {
            path: "~/Downloads".to_owned(),
            detail:
                "HOME is not set or is not an absolute path, so there is no directory to save into"
                    .to_owned(),
        });
    };
    let failed = |detail: String| LoadError::Download {
        path: dir.to_string_lossy().into_owned(),
        detail,
    };
    // FR5: a download the user stopped with Esc is not written. The result is dropped either way; this
    // is what keeps the file out of `~/Downloads`.
    if stop.load(Ordering::Relaxed) {
        return Err(failed("stopped before it was saved".to_owned()));
    }
    save(dir).map(|path| downloaded_html(&path)).map_err(failed)
}

/// Whether a top-level response that is not a page may be saved (S11). Only the user's own
/// navigation may: a typed address, a clicked link, a form, a history move, Alt+Home. A page's
/// script may not — it can navigate, and it could otherwise put a file of up to 32 MiB into
/// `~/Downloads` without a click. A `<meta http-equiv="refresh">` is the page's navigation too
/// (B2), so a due refresh is followed with [`Download::Refuse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Download {
    Allow,
    Refuse,
}

/// The HTML for a loaded top-level response: the body itself for a page, an image on a grey page, or
/// text in a `<pre>` ([`meow_nav::view::kind`] decides which, from the `Content-Type` or the name),
/// with the encoding the body was decoded with. An image's bytes are not decoded, so it names UTF-8.
fn page_html(url: &Url, loaded: &meow_net::Loaded) -> (String, &'static str) {
    let text = || meow_net::decode(&loaded.bytes, loaded.charset.as_deref());
    match view::kind(url, loaded.content_type.as_deref()) {
        Kind::Page => text(),
        Kind::Text => {
            let (text, used) = text();
            (view::text_page(url, &text), used)
        }
        Kind::Image => (view::image_page(url), "UTF-8"),
    }
}

/// What [`fetch_page`] produced: the response status, the HTML to show, whether that body is a page
/// — the only kind of 4xx/5xx body that is ever shown (F011/3) — and the response's
/// `Content-Security-Policy`, when it had one (S13).
pub struct Fetched {
    pub status: u16,
    pub html: String,
    /// Whether the html is the body as a page. A 4xx/5xx body that is not a page is shown as the
    /// built-in status error instead, and says `false`.
    pub page: bool,
    /// The URL the body came from after redirects, or the file's own `file:///…` URL for a file. The
    /// page's base URL and origin are this, never the address that was asked for (F3).
    pub final_url: String,
    /// The encoding the body was decoded with and the MIME type the shell decided: what the
    /// document's scripts read as `document.characterSet` and `document.contentType`.
    pub charset: &'static str,
    pub content_type: String,
    /// The response's `Last-Modified`, as sent: `document.lastModified` reports it verbatim.
    pub last_modified: Option<String>,
    pub script_policy: Option<meow_net::ScriptPolicy>,
    /// The final response's `Referrer-Policy`: what the next navigation from this page may send.
    pub referrer_policy: ReferrerPolicy,
    /// The final response's `Refresh` header, parsed against `final_url` (B2).
    pub refresh: Option<meow_nav::Refresh>,
}

/// Why [`fetch_document`] failed: a certificate refusal carries what the certificate interstitial
/// needs, and every other failure is already worded as the startup's line.
enum StartupError {
    /// The certificate the target presented, and the address the page names. The error is boxed:
    /// `LoadError` is large, and this is the `Result` of the hot fetch path.
    Certificate {
        target: String,
        error: Box<LoadError>,
    },
    /// Every other failure, as the message the startup prints before exiting 1.
    Named(String),
}

impl StartupError {
    fn message(self) -> String {
        match self {
            StartupError::Certificate { error, .. } => error.to_string(),
            StartupError::Named(message) => message,
        }
    }
}

/// Fetch `target` as a top-level page (batch-6 T3). The startup target and every restored tab go
/// through this, so neither can show a `text/plain` body — or an image — as an HTML document in that
/// site's origin, with its scripts, storage and cookies: the view is [`page_html`]'s, the same choice
/// in-window navigation makes. A file read from disk has no `Content-Type`, so its name decides, as
/// for a `file://` page. The error is a message: startup names it, and the restore skips that tab.
pub fn fetch_page(target: &str) -> Result<Fetched, String> {
    fetch_document(target).map_err(StartupError::message)
}

/// [`fetch_page`] keeping the one failure that is not a dead end: a certificate refusal, which
/// [`startup_page`] turns into the same interstitial a typed address gets.
fn fetch_document(target: &str) -> Result<Fetched, StartupError> {
    // A `data:` target is a document of its own: decoded in-process under the page body cap, with the
    // media type choosing the view as an http response's Content-Type does. A failed decode is the
    // message the startup names, like any other unreadable target.
    if let Ok(url) = Url::parse(target)
        && url.scheme() == "data"
    {
        let page = load_data(&url, meow_net::MAX_BODY_BYTES)
            .map_err(|e| StartupError::Named(e.to_string()))?;
        let is_page = view::kind(&url, Some(page.content_type.as_str())) == Kind::Page;
        return Ok(Fetched {
            status: 200,
            html: page.html,
            page: is_page,
            final_url: page.final_url,
            charset: page.charset,
            content_type: page.content_type,
            last_modified: page.last_modified,
            script_policy: page.script_policy,
            referrer_policy: page.referrer_policy,
            refresh: page.refresh,
        });
    }
    // The startup target and a restored tab may carry userinfo: keep it on the request, because ureq
    // turns it into `Authorization: Basic`. The page and the error string name the cleaned URL.
    let response = meow_net::load_document(target).map_err(|e| {
        let error = clean_error(e.into());
        match error {
            error @ LoadError::Certificate { .. } => StartupError::Certificate {
                target: clean_final_url(target),
                error: Box::new(error),
            },
            error => StartupError::Named(error.to_string()),
        }
    })?;
    let loaded = &response.loaded;
    let final_url = clean_final_url(&response.final_url);
    let url = view_url(&clean_final_url(target), &final_url);
    let attachment = download::should_download(
        loaded.content_type.as_deref(),
        loaded.content_disposition.as_deref(),
    );
    let (html, page, charset) = match &url {
        Some(url) => {
            match top_level_view(
                url,
                loaded.content_type.as_deref(),
                attachment,
                response.status,
            ) {
                TopLevel::Page => {
                    let (page, charset) = page_html(url, loaded);
                    let html = if (400..=599).contains(&response.status) {
                        // F011/3: the startup run and a restored tab are the paths with no window yet to
                        // say it, so the status stays visible on stderr as well as in the title.
                        eprintln!(
                            "meow-shell: HTTP status {} for {target}, showing the response body",
                            response.status
                        );
                        status_title(&page, response.status)
                    } else {
                        page
                    };
                    (html, true, charset)
                }
                TopLevel::NotAPage => {
                    let (html, charset) = page_html(url, loaded);
                    (html, false, charset)
                }
                // Not the body: the status error page, so a 4xx tab lands on a page naming the status
                // rather than on the server's bytes (F011/3).
                TopLevel::StatusPage => {
                    let error = LoadError::Status {
                        url: final_url.clone(),
                        code: response.status,
                    };
                    (meow_nav::error_page_html(&error), false, "UTF-8")
                }
                // No `Download::Allow` caller: startup and restore have nowhere to save it, and the tab
                // that does is the one that will (S11).
                TopLevel::Attachment => {
                    return Err(StartupError::Named(format!(
                        "{final_url} is a download; open it in a tab to save it"
                    )));
                }
            }
        }
        // No URL, so no name and no `Content-Type`: there is nothing that says the body is text or an
        // image, and a body with nothing to say otherwise is a page (`view::kind`'s own default).
        None => {
            let (text, charset) = meow_net::decode(&loaded.bytes, loaded.charset.as_deref());
            (text, true, charset)
        }
    };
    let refresh = Url::parse(&final_url).ok().and_then(|base| {
        loaded
            .refresh
            .as_deref()
            .and_then(|header| meow_nav::parse_refresh(header, &base))
    });
    Ok(Fetched {
        status: response.status,
        html,
        page,
        final_url,
        charset,
        content_type: document_type(url.as_ref(), loaded.content_type.as_deref()),
        last_modified: loaded.last_modified.clone(),
        script_policy: response.loaded.script_policy(),
        referrer_policy: response.loaded.referrer_policy,
        refresh,
    })
}

/// The document the window opens with for `target`: [`fetch_page`]'s result as a [`Page`], so main
/// only has to build the document. A certificate failure is not one of the errors that exit: it is
/// the same interstitial a typed address gets, so the run renders it and "Continue anyway" accepts
/// the certificate it names. Every other failure is `Err` with the line the startup prints.
pub fn startup_page(target: &str) -> Result<Page, String> {
    match fetch_document(target) {
        Ok(fetched) => Ok(Page {
            target: fetched.final_url.clone(),
            url: fetched.final_url,
            html: fetched.html,
            failed: false,
            refused: false,
            downloaded: false,
            certificate: None,
            script_policy: fetched.script_policy,
            refresh: fetched.refresh,
            referrer: None,
            referrer_policy: fetched.referrer_policy,
            charset: fetched.charset,
            content_type: fetched.content_type,
            last_modified: fetched.last_modified,
        }),
        Err(StartupError::Certificate { target, error }) => Ok(error_page(&target, &error)),
        Err(StartupError::Named(message)) => Err(message),
    }
}

/// The type `document.contentType` reports: the response's `Content-Type` without its parameters,
/// lowercased, or — without one, as for a file — the type its name stands in for, the same choice
/// [`view::kind`] makes.
fn document_type(url: Option<&Url>, content_type: Option<&str>) -> String {
    if let Some(essence) = content_type {
        let essence = essence
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !essence.is_empty() {
            return essence;
        }
    }
    url.map_or("text/html", file_content_type).to_owned()
}

/// The MIME type a file's name stands in for: the response never named one. The extensions are the
/// ones [`view::kind`] decides the view with — an HTML page, text, or one of the four images.
fn file_content_type(url: &Url) -> &'static str {
    let name = url.path().rsplit('.').next().unwrap_or("");
    match name.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "text" | "md" => "text/plain",
        _ => "text/html",
    }
}

/// The one URL that names `target` for the view choice: the final URL after redirects, the target itself
/// when it is a URL, or the target as a file URL — a file read from disk has no `Content-Type`, so its
/// name's extension has to decide. `None` when none of the three parse.
fn view_url(target: &str, final_url: &str) -> Option<Url> {
    Url::parse(final_url)
        .or_else(|_| Url::parse(target))
        .ok()
        .or_else(|| {
            std::fs::canonicalize(target)
                .ok()
                .and_then(|path| Url::from_file_path(path).ok())
        })
}

/// Put an error response's status in the document's `<title>`, so the tab and window name it too.
/// The server's own title survives after the status; a body with no title gets one. The status is
/// a number we format here, so nothing from the response is interpolated into markup unescaped.
///
/// Only a whole element is rewritten: `<title` in a comment or script, or one whose `>` never
/// comes, leaves the body untouched and the status goes into a title of its own (N1).
pub fn status_title(html: &str, status: u16) -> String {
    let prefix = format!("HTTP {status} ");
    let lower = html.to_ascii_lowercase();
    // `<title` can be followed by attributes, so stop at the `>` that opens the element. Find a
    // whole element, not just the opening tag: a bare `<title` in a comment or script is not one.
    let mut from = 0;
    while let Some(rel) = lower[from..].find("<title") {
        let start = from + rel;
        let after = start + "<title".len();
        if !html[after..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_whitespace() || c == '>')
        {
            from = after;
            continue;
        }
        let Some(open) = lower[after..].find('>').map(|at| after + at + 1) else {
            break;
        };
        // The end tag has to be searched for from `open`, not from `<title`: a body can put
        // `</title` inside the opening tag, as in `<title </title>`, and between the two the
        // wrong way round the slice below runs backwards and panics (N1).
        let Some(close) = lower[open..].find("</title").map(|at| open + at) else {
            // No end tag after this element's `>`: not a whole element, so skip this `<title`.
            from = after;
            continue;
        };
        let mut out = String::with_capacity(html.len() + prefix.len());
        out.push_str(&html[..open]);
        out.push_str(&prefix);
        out.push_str(&html[open..close]);
        out.push_str(&html[close..]);
        return out;
    }
    let tag = format!("<title>HTTP {status}</title>");
    if let Some(head) = lower.find("</head") {
        let mut out = String::with_capacity(html.len() + tag.len());
        out.push_str(&html[..head]);
        out.push_str(&tag);
        out.push_str(&html[head..]);
        out
    } else {
        format!("{tag}{html}")
    }
}

/// A page ready for `build_document`: `target` is the URL/path the document's base is built from
/// (the final URL after redirects for http), `url` is what the user sees and history stores.
pub struct Page {
    pub target: String,
    pub url: String,
    pub html: String,
    pub failed: bool,
    /// A load that did not happen because the page's `form-action` refused a redirect hop: the
    /// document on screen stays, so this page is never shown or recorded.
    pub refused: bool,
    /// The document shown was not rendered from the response body but generated by this browser: the
    /// response was saved to disk, or it was refused because the navigation was not the user's (S11).
    /// Either is not a history entry: recording it would make Back, Forward and Reload fetch the
    /// attachment again (B2).
    pub downloaded: bool,
    /// Set only on a certificate-error page (D81): the host whose certificate "Continue anyway" may
    /// accept, and the address to load again. The shell keeps it only while that page is on screen.
    pub certificate: Option<CertPage>,
    /// The `Content-Security-Policy` the response carried, when it carried one (S13). The document
    /// built from this page's HTML runs its scripts under it; every page this browser generates
    /// itself (an error page, the help page, the start page) has none.
    pub script_policy: Option<meow_net::ScriptPolicy>,
    /// The final response's `Refresh` header, parsed against the page's URL (B2). The shell queues it
    /// through the meta-refresh route; a generated page has none.
    pub refresh: Option<meow_nav::Refresh>,
    /// The page whose link led here — the load's initiator — which the document's scripts read as
    /// `document.referrer`. `None` for a typed address, a bookmark, a history move or a restored tab,
    /// and for every page this browser generates itself.
    pub referrer: Option<String>,
    /// The response's `Referrer-Policy`: what the next navigation this page starts may send as
    /// `Referer`. A generated page, a file and a cache hit carry the browser default.
    pub referrer_policy: ReferrerPolicy,
    /// The encoding the document was decoded with (`document.characterSet`), and the MIME type the
    /// shell decided (`document.contentType`). A generated page is UTF-8; a file's is what its BOM
    /// or `<meta>` decided.
    pub charset: &'static str,
    pub content_type: String,
    /// The response's `Last-Modified`, as sent: `document.lastModified` reports it verbatim. A page
    /// this browser generated stands behind no response and has none.
    pub last_modified: Option<String>,
}

impl Page {
    /// A page this browser generated itself, at `url`: the help, start, bookmarks and history pages,
    /// and the blank page. No response answered, so nothing is downloaded, there is no certificate,
    /// no policy and no refresh, and any target a caller must depart from is a different page — pass
    /// it to the fields, not to this constructor.
    pub fn generated(url: &str, html: String) -> Page {
        Page {
            target: url.to_owned(),
            url: url.to_owned(),
            html,
            failed: false,
            refused: false,
            downloaded: false,
            certificate: None,
            script_policy: None,
            refresh: None,
            referrer: None,
            referrer_policy: ReferrerPolicy::default(),
            charset: "UTF-8",
            content_type: "text/html".to_owned(),
            last_modified: None,
        }
    }

    /// A generated page that stands for a load that did not happen: the form-resubmission stop.
    /// `failed` keeps it out of history — Back, Forward or a restart must not ask for it again.
    pub fn failed(url: &str, html: String) -> Page {
        Page {
            failed: true,
            ..Page::generated(url, html)
        }
    }

    /// A form POST whose next hop the submitting document's `form-action` refused: no request was
    /// sent to that hop and nothing landed, so the shell discards this page and keeps the document
    /// on screen. The queue path's no-request refusal, one hop later.
    pub fn refused(url: &str) -> Page {
        Page {
            refused: true,
            ..Page::failed(url, String::new())
        }
    }
}

/// The certificate page the window is showing (D81). A click on its "Continue anyway" accepts the
/// certificate the page showed — the one [`fingerprint`](Self::fingerprint) names — for the rest of
/// the run, and loads [`url`](Self::url) again; "Go back" is an ordinary history step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertPage {
    pub host: String,
    pub url: String,
    /// The address the load was asked for; `url` is the hop that failed after any redirect.
    /// "Continue anyway" matches the current history entry against this, with fragment and
    /// userinfo removed, so a startup target that redirects into the refused host takes its own
    /// entry instead of pushing a second one.
    pub target: String,
    /// TLS's account of the failure, so the page can be shown again unchanged.
    pub reason: String,
    /// False for a host with a live HSTS entry: RFC 6797 12.1 leaves no way to override, so
    /// "Continue anyway" is neither shown nor acted on.
    pub overridable: bool,
    /// The SHA-256 of the end-entity certificate this page is about (D170): what "Continue anyway"
    /// accepts, so a certificate the server presents later is not covered by this page's click. `None`
    /// only when the failure did not name one, and then there is nothing to accept.
    pub fingerprint: Option<[u8; 32]>,
}

/// What the shell must do for the next page (D94): show one that needed no network, or run a GET or
/// POST on its own thread so the window keeps painting while a server stalls.
#[allow(clippy::large_enum_variant)]
pub enum Next {
    Page(Page),
    Load(Load),
}

/// How a landed page enters history.
enum Step {
    /// A new page: recorded as a GET.
    Push,
    /// A form POST's result: recorded as a POST, so Back/Reload show the notice and do not re-send it.
    Post,
    /// A history move of this many entries (negative is back): the position changes when the page lands,
    /// so a move stopped with Esc leaves history where it was. More than one when a second Back or
    /// Forward was pressed while the first was still loading (U7).
    Move(isize),
    /// Reload: same entry, no move and no record.
    None,
    /// `location.replace`: the landing takes the current entry's place, so Back goes to what was
    /// before the page being replaced, not back to it.
    Replace,
}

/// A navigation ready to run off the UI thread (D94): [`run`](Self::run) performs it on the caller's
/// thread, and the result goes to [`Navigator::land`] on the UI thread.
pub struct Load {
    job: Job,
    step: Step,
}

enum Job {
    Get {
        url: Url,
        /// Where a saved response goes; `None` when there is no usable home, and then a download is a
        /// named error page instead of a file (S1).
        downloads: Option<PathBuf>,
        /// The page body cap for this load: [`meow_net::MAX_BODY_BYTES`], unless a test asked for a
        /// smaller one ([`Navigator::with_downloads_and_limit`]). A download streams under
        /// [`meow_net::MAX_DOWNLOAD_BYTES`] instead, since its body is never held in memory.
        limit: usize,
        download: Download,
        /// Set by `Loading::stop` (Esc); checked before a download is saved (FR5).
        stop: Arc<AtomicBool>,
        /// The page that started this navigation, if one did: what the hop's `Referer` and the
        /// private-network rule see. `None` for a typed URL, a bookmark or a move.
        initiator: Option<String>,
        /// How the history entry this load revisits was first reached, when it revisits one: the
        /// `SameSite=Strict` rule judges the request by it, while `initiator` stays what the hop's
        /// `Referer` and the private-network rule see. `None` when nothing is revisited, or when the
        /// entry recorded no initiator (a typed URL, a bookmark, a restored tab).
        reached_via: Option<String>,
        /// The `Referrer-Policy` the starting page named, applied to every hop's `Referer`.
        referrer_policy: ReferrerPolicy,
        /// A GET form's `form-action` and the submitting document's URL it is judged against on
        /// every redirect hop; `None` for a link or a typed load. The document URL is kept apart
        /// from `initiator`: a `data:` or `file:` page has no http(s) initiator, and its policy
        /// still judges the form's hops.
        form_policy: Option<(meow_net::ScriptPolicy, String)>,
    },
    Post {
        doc_url: String,
        url: Url,
        content_type: String,
        body: Vec<u8>,
        /// Where, whether and until when an attachment that answers the form is saved, as for a GET.
        downloads: Option<PathBuf>,
        download: Download,
        stop: Arc<AtomicBool>,
        /// The submitting document's `Referrer-Policy`, applied to the POST's `Referer`.
        referrer_policy: ReferrerPolicy,
        /// The submitting document's `form-action`, judged on every redirect hop; `None` when the
        /// page had no policy.
        policy: Option<meow_net::ScriptPolicy>,
    },
}

/// A request that has finished, waiting to be landed on the UI thread. Built by [`Load::run`].
pub struct Completed {
    page: Page,
    requested: Url,
    step: Step,
    /// The initiator of the load that finished (S-samesite), kept for the reload rule: a reload counts
    /// as same-site only if the reloaded page was itself reached by a same-site request (RFC 6265bis 5.2).
    initiator: Option<String>,
    /// The `Referrer-Policy` the load started under: what cut the `document.referrer` the landed page
    /// exposes, before `land` overwrites the navigator's policy with the new page's.
    referrer_policy: ReferrerPolicy,
}

impl Completed {
    /// Whether the load landed nothing because a policy refused it (a `form-action` redirect hop):
    /// the shell keeps the document on screen and its history, as the queue path's refusal does.
    pub fn refused(&self) -> bool {
        self.page.refused
    }
}

impl Load {
    /// Share `stop` with this load, so the flag a stop sets is the one a download checks before it saves.
    pub fn with_stop(mut self, stop: Arc<AtomicBool>) -> Self {
        let (Job::Get { stop: slot, .. } | Job::Post { stop: slot, .. }) = &mut self.job;
        *slot = stop;
        self
    }

    /// Carry the submitting page's `form-action` and its document URL on a GET form's load: every
    /// redirect hop is judged by it, as a POST's is. A load that is not a `Job::Get` keeps its own
    /// policy.
    fn with_form_policy(
        mut self,
        policy: Option<&meow_net::ScriptPolicy>,
        doc: Option<String>,
    ) -> Self {
        if let Job::Get {
            form_policy: slot, ..
        } = &mut self.job
        {
            *slot = policy.zip(doc).map(|(policy, doc)| (policy.clone(), doc));
        }
        self
    }

    /// The URL the user asked for, for the loading title.
    pub fn url(&self) -> &Url {
        match &self.job {
            Job::Get { url, .. } | Job::Post { url, .. } => url,
        }
    }

    /// Perform the request on this thread (the shell runs it on a worker). It touches no shared state:
    /// history is changed only by [`Navigator::land`], on the UI thread.
    pub fn run(self) -> Completed {
        let (requested, page, initiator, referrer_policy) = match self.job {
            Job::Get {
                url,
                downloads,
                limit,
                download,
                stop,
                initiator,
                reached_via,
                referrer_policy,
                form_policy,
            } => {
                let page = load(
                    &url,
                    downloads.as_deref(),
                    download,
                    &stop,
                    initiator.as_deref(),
                    reached_via.as_deref(),
                    limit,
                    referrer_policy,
                    form_policy
                        .as_ref()
                        .map(|(policy, doc)| (policy, doc.as_str())),
                );
                (url, page, initiator, referrer_policy)
            }
            Job::Post {
                doc_url,
                url,
                content_type,
                body,
                downloads,
                download,
                stop,
                referrer_policy,
                policy,
            } => {
                let page = post_http(
                    &doc_url,
                    &url,
                    &content_type,
                    &body,
                    downloads.as_deref(),
                    download,
                    &stop,
                    referrer_policy,
                    policy.as_ref(),
                );
                (url, page, None, referrer_policy)
            }
        };
        Completed {
            page,
            requested,
            step: self.step,
            initiator,
            referrer_policy,
        }
    }
}

pub struct Navigator {
    history: History,
    cwd: PathBuf,
    /// The page the window opened with (Alt+Home). `None` when it was not parseable, in which case
    /// Alt+Home does nothing.
    home: Option<Url>,
    /// Where a top-level response that is not a page is saved (D45, D62); `None` when there is no usable
    /// home, so a download is then a named error page rather than a file in the working directory (S1).
    downloads: Option<PathBuf>,
    /// The body cap a top-level page is read with: [`meow_net::MAX_BODY_BYTES`], or the smaller one a
    /// test asked for ([`Navigator::with_downloads_and_limit`]), so a body past it can be proven
    /// cheaply. A download streams under [`meow_net::MAX_DOWNLOAD_BYTES`] instead.
    limit: usize,
    /// Where the history move still loading is heading, in entries from the current position (U7); 0 when
    /// none is. A second Back or Forward steps from there, so two quick presses move two entries, and any
    /// other navigation or a landed page puts it back to 0, so Back then steps from the entry on screen.
    heading: Cell<isize>,
    /// The offset a landed back/forward/reload must scroll the new document to, once it is laid out
    /// (D143). Taken (cleared) by the shell when it shows the page, so it is never applied twice. A
    /// fresh page has none: a link navigation starts at the top or at its fragment.
    restore: Cell<Option<f64>>,
    /// The initiator that produced the page on screen (S-samesite), so a UI reload is judged the way the
    /// page was reached: a reload counts as same-site only if the reloaded page was itself reached by a
    /// same-site request (RFC 6265bis 5.2). Set by [`Navigator::land`]; `None` for a typed load or a move.
    reload_initiator: RefCell<Option<String>>,
    /// The `Referrer-Policy` of the page on screen: what the next navigation this tab starts sends as
    /// `Referer`. Set by [`Navigator::land`] from the landed page and by the shell's `show` for a page
    /// it loaded outside a `Load`.
    referrer_policy: ReferrerPolicy,
}

impl Navigator {
    pub fn new(cwd: PathBuf) -> Self {
        Self::with_downloads_dir(cwd, download::downloads_dir())
    }

    /// The same navigator with an explicit download directory, so tests can use a temp HOME.
    pub fn with_downloads(cwd: PathBuf, downloads: PathBuf) -> Self {
        Self::with_downloads_dir(cwd, Some(downloads))
    }

    /// [`with_downloads`](Self::with_downloads) with the page body cap, so a test can prove a size
    /// limit without a server sending [`meow_net::MAX_BODY_BYTES`]. A download is not held to it: its
    /// body streams straight to its file under [`meow_net::MAX_DOWNLOAD_BYTES`].
    pub fn with_downloads_and_limit(cwd: PathBuf, downloads: PathBuf, limit: usize) -> Self {
        Self {
            limit,
            ..Self::with_downloads_dir(cwd, Some(downloads))
        }
    }

    /// The same navigator with no downloads directory at all: a response that would be saved is a named
    /// error page instead (S1, and the test for it).
    pub fn without_downloads(cwd: PathBuf) -> Self {
        Self::with_downloads_dir(cwd, None)
    }

    fn with_downloads_dir(cwd: PathBuf, downloads: Option<PathBuf>) -> Self {
        Self {
            history: History::new(),
            cwd,
            home: None,
            downloads,
            limit: meow_net::MAX_BODY_BYTES,
            heading: Cell::new(0),
            restore: Cell::new(None),
            reload_initiator: RefCell::new(None),
            referrer_policy: ReferrerPolicy::default(),
        }
    }

    /// Record the page the window opened with, which the caller already loaded, and keep it as the
    /// start page for Alt+Home.
    /// shortcut: a start target `parse_entry` rejects is not in history; Back then has nowhere to go.
    pub fn start(&mut self, target: &str) {
        if let Ok(url) = parse_entry(target, &self.cwd) {
            self.home = Some(url.clone());
            self.history.push(url);
        }
    }

    /// A navigator with no history and the same working directory, downloads and Alt+Home target, for a
    /// new or restored tab.
    pub fn sibling(&self) -> Self {
        Self {
            home: self.home.clone(),
            limit: self.limit,
            ..Self::with_downloads_dir(self.cwd.clone(), self.downloads.clone())
        }
    }

    pub fn current(&self) -> Option<&Url> {
        self.history.current()
    }

    /// Record the policy of the page on screen. The shell calls this for a page it loaded outside a
    /// [`Navigator::land`] (the startup target), so the first link from it still follows its policy;
    /// `land` sets it from every page it lands. A moved page replaced by a generated one (an error
    /// page) sets the default, which is what a generated page carries.
    pub fn set_referrer_policy(&mut self, policy: ReferrerPolicy) {
        self.referrer_policy = policy;
    }

    /// Record the vertical scroll offset of the active page, on the entry being left (D143). The
    /// shell calls this just before a navigation that pushes or moves history, and when it switches a
    /// tab away; the offset is kept in memory only and never written to the session file or a request.
    pub fn set_scroll(&mut self, offset: f64) {
        self.history.set_scroll(offset);
    }

    /// The current entry's recorded scroll offset, `0.0` when there is no entry.
    pub fn scroll(&self) -> f64 {
        self.history.scroll()
    }

    /// The offset recorded `step` entries from the current one (negative is back), without moving.
    pub fn peek_scroll(&self, step: isize) -> f64 {
        self.history.peek_scroll(step)
    }

    /// The offset the page that just landed must scroll to once it is laid out; `None` for a fresh
    /// page, so a link navigation starts at the top or at its fragment. Taken, so it applies once: the
    /// shell reads it after [`land`](Self::land) and scrolls the new document with `interact::scroll_to`.
    pub fn take_restore(&self) -> Option<f64> {
        self.restore.take()
    }

    /// The URL to reopen after a restart or a crash (T3): the current page only when it was reached
    /// by GET and is an `http`/`https` URL. A form POST's result must not be reopened by a cold GET
    /// (it would show the request without the form), and a local file would put a path in the session
    /// file and re-read local contents, so both are `None`.
    pub fn restore_url(&self) -> Option<&Url> {
        let url = self.current()?;
        (self.history.reached() == Reached::Get && matches!(url.scheme(), "http" | "https"))
            .then_some(url)
    }

    /// Address-bar entry (D94): a bad entry gives an error page (no history); a good one gives a GET to
    /// run off the UI thread.
    pub fn enter_next(&mut self, input: &str) -> Next {
        match parse_entry(input, &self.cwd) {
            Err(e) => {
                // The error's own name, not the raw typed text: a refused view-source address has its
                // userinfo stripped before it gets here, and that cleaned name is what the page, its
                // retry link and the tab must show.
                let named = match &e {
                    meow_nav::EntryError::BadUrl(s) => s.clone(),
                    meow_nav::EntryError::Empty => input.trim().to_owned(),
                };
                Next::Page(error_page(&named, &e.into()))
            }
            Ok(url) => Next::Load(self.get(url, Download::Allow, Step::Push, None, None)),
        }
    }

    /// Record where the body actually came from: after a redirect that is the final URL, both in
    /// history and (through `page.url`) in the title bar. A failed load is not recorded.
    fn push_loaded(&mut self, requested: Url, page: &Page, initiator: Option<String>) {
        self.record(requested, page, initiator, |history, url, initiator| {
            history.push_reached(url, Reached::Get, initiator)
        });
    }

    /// Records the page a form POST produced, so Back/Forward/Reload find it marked
    /// [`Reached::Post`] and show the notice page instead of sending the form again.
    fn push_posted(&mut self, requested: Url, page: &Page, initiator: Option<String>) {
        self.record(requested, page, initiator, |history, url, initiator| {
            history.push_reached(url, Reached::Post, initiator)
        });
    }

    /// Records a `location.replace` in the current entry's place: the page it replaced is gone from
    /// history, so Back goes to whatever was before it.
    fn replace_loaded(&mut self, requested: Url, page: &Page, initiator: Option<String>) {
        self.record(requested, page, initiator, History::replace);
    }

    /// Record a landed page the way `write` says, with the initiator the load named: a reload of the
    /// entry is judged by how it was reached (RFC 6265bis 5.2). A failed load, and a download, are not
    /// history. Recording a download's URL would make Back, Forward and Reload fetch the file again (S11).
    fn record(
        &mut self,
        requested: Url,
        page: &Page,
        initiator: Option<String>,
        write: fn(&mut History, Url, Option<String>),
    ) {
        if page.failed || page.downloaded {
            return;
        }
        let url = Url::parse(&page.url).unwrap_or(requested);
        write(&mut self.history, url, initiator);
    }

    /// A clicked link or GET form (D94): already absolute, so it skips the typed-entry rules. Only
    /// http(s) and (from a file page) file load; any other scheme is refused with no request.
    /// `download` is whether this navigation is the user's own (S11); the caller knows, because the
    /// request that produced it carries the mark the page's script set when it asked to navigate
    /// ([`crate::interact::NavRequest::download`]).
    pub fn go_next(&mut self, url: Url, download: Download) -> Next {
        let from_file = self.current().is_some_and(|u| u.scheme() == "file");
        self.go_from_next(from_file, url, download, self.page_initiator(), Step::Push)
    }

    /// A GET form's navigation: the `form-action` its submitting document has travels on the load, so
    /// every redirect hop is judged by it before its request goes out, as a POST's is.
    pub fn form_get_next(
        &mut self,
        url: Url,
        download: Download,
        policy: Option<&meow_net::ScriptPolicy>,
    ) -> Next {
        let doc = self.current().map(ToString::to_string);
        match self.go_next(url, download) {
            Next::Load(load) => Next::Load(load.with_form_policy(policy, doc)),
            page => page,
        }
    }

    /// [`form_get_next`](Self::form_get_next) in the current history entry's place: a form GET that
    /// a script marked `location.replace`.
    pub fn form_get_replace_next(
        &mut self,
        url: Url,
        download: Download,
        policy: Option<&meow_net::ScriptPolicy>,
    ) -> Next {
        let doc = self.current().map(ToString::to_string);
        match self.replace_next(url, download) {
            Next::Load(load) => Next::Load(load.with_form_policy(policy, doc)),
            page => page,
        }
    }

    /// `location.replace`: a GET in the current history entry's place, so Back goes to what was there
    /// before the page being replaced. The URL cap and scheme rules are [`go_next`](Self::go_next)'s.
    pub fn replace_next(&mut self, url: Url, download: Download) -> Next {
        let from_file = self.current().is_some_and(|u| u.scheme() == "file");
        self.go_from_next(
            from_file,
            url,
            download,
            self.page_initiator(),
            Step::Replace,
        )
    }

    /// The page that started a navigation the page itself asked for (a link, a script, a form): its URL
    /// when it is a web page, so a cross-site hop can withhold its site's `SameSite=Strict` cookies
    /// (S-samesite). A generated page (`meow://…`, a `data:` URL) is no site and names none, and a typed
    /// URL, a bookmark and a history move pass `None` themselves.
    fn page_initiator(&self) -> Option<String> {
        self.current()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .map(ToString::to_string)
    }

    /// A `<meta http-equiv="refresh">` that has come due. The page asked for it, not the user, so
    /// what it lands on may not be saved (S11/B2) — the bypass was `<meta http-equiv=refresh
    /// content="0;url=/run.desktop">` writing a file with no click. Every other rule is a link's.
    pub fn follow_refresh_next(&mut self, url: Url) -> Next {
        self.go_next(url, Download::Refuse)
    }

    /// A link opened in a new tab (middle or Ctrl click): the same rules as [`go_next`](Self::go_next),
    /// judged against the page the click came from, since the new tab has no history of its own yet.
    pub fn open_link_next(&self, url: Url) -> (Navigator, Next) {
        let from_file = self.current().is_some_and(|u| u.scheme() == "file");
        let nav = self.sibling();
        let next = nav.go_from_next(
            from_file,
            url,
            Download::Allow,
            self.page_initiator(),
            Step::Push,
        );
        (nav, next)
    }

    /// A form with `target=_blank`: the same submit as [`submit_next`](Self::submit_next) or
    /// [`go_next`](Self::go_next), but on a sibling navigator so the submitting tab and its history
    /// are untouched. `post` is the body the shell already encoded; everything else — the URL cap,
    /// the scheme rules, the cross-site decision and the POST history mark — is the in-place rule.
    pub fn open_form_next(
        &self,
        url: Url,
        post: Option<(&str, &[u8])>,
        download: Download,
        policy: Option<&meow_net::ScriptPolicy>,
    ) -> (Navigator, Next) {
        let from_file = self.current().is_some_and(|u| u.scheme() == "file");
        let doc_url = self.current().map(ToString::to_string).unwrap_or_default();
        let nav = self.sibling();
        let next = match post {
            Some((content_type, body)) => {
                nav.submit_next(&doc_url, url, content_type, body, download, policy)
            }
            None => {
                // A GET form: its document's `form-action` travels on the load, as the POST's does.
                let doc = self.current().map(ToString::to_string);
                match nav.go_from_next(from_file, url, download, self.page_initiator(), Step::Push)
                {
                    Next::Load(load) => Next::Load(load.with_form_policy(policy, doc)),
                    page => page,
                }
            }
        };
        (nav, next)
    }

    /// "Continue anyway" on a certificate page (D81): accept the certificate that page showed — its
    /// fingerprint, not whatever the server presents next (D170) — for the rest of the run, and load
    /// the address again as an ordinary navigation — the user's own, clicked on that page, so it may
    /// download like any other (D74). The certificate page itself is not a history entry (`failed`),
    /// so this is what puts the site in history — once, now that it loads.
    ///
    /// When the current entry is the address the load was asked for (`target`, which is the startup
    /// target the shell records before the window exists), the load takes that entry's place instead
    /// of adding a second one for the same site — a push would leave the address and the page it
    /// redirects to, and Back would then re-run the redirect. The comparison drops fragment and
    /// userinfo, as history drops userinfo; a typed address has no entry for the replace to take.
    pub fn certificate_continue_next(&mut self, page: &CertPage) -> Next {
        // RFC 6797 12.1: a host that asked for https only gets no recourse to a certificate error. Its
        // page carries no "Continue anyway"; a forced one is a no-op that leaves the same page up.
        if !page.overridable {
            return Next::Page(error_page(
                &page.url,
                &LoadError::Certificate {
                    url: page.url.clone(),
                    host: page.host.clone(),
                    reason: page.reason.clone(),
                    overridable: false,
                    fingerprint: page.fingerprint,
                },
            ));
        }
        let parsed = Url::parse(&page.url);
        // The exception is for the server the page named: its port too (T5), the scheme's default when
        // none — and for the one certificate it showed. With no fingerprint there is nothing to
        // accept, and the load simply fails again.
        if let (Some(port), Some(fingerprint)) = (
            parsed.as_ref().ok().and_then(Url::port_or_known_default),
            page.fingerprint,
        ) {
            meow_net::accept_certificate(&page.host, port, &fingerprint);
        }
        match parsed {
            Ok(url) => {
                // The entry this refusal belongs to, when the shell already recorded it: a startup
                // target goes into history before the window exists, loaded or not, so continuing is
                // that address loading for real. The refused `url` can be a redirect hop, so the
                // entry is matched against the requested `target`. A push adds the site a second
                // time when it redirects — `[address, final]`, so Back re-runs the redirect — while
                // a typed address has no entry for a replace to take. The scheme rule the other
                // navigations use is the push's, so `from_file` is read the same way.
                let step = match (self.current(), Url::parse(&page.target)) {
                    (Some(current), Ok(target)) if entry_url(current) == entry_url(&target) => {
                        Step::Replace
                    }
                    _ => Step::Push,
                };
                let from_file = self.current().is_some_and(|u| u.scheme() == "file");
                self.go_from_next(from_file, url, Download::Allow, self.page_initiator(), step)
            }
            Err(_) => Next::Page(error_page(
                &page.url,
                &LoadError::BadUrl {
                    input: page.url.clone(),
                },
            )),
        }
    }

    fn go_from_next(
        &self,
        from_file: bool,
        url: Url,
        download: Download,
        initiator: Option<String>,
        step: Step,
    ) -> Next {
        // 192b4b8 review after-promotion 1: the 2 MiB cap is checked here, the one funnel every
        // navigation passes through — a link, a script, a form, the address entry, a `target=_blank`
        // open and a `<meta http-equiv=refresh>`, which `LinkNav`'s own check never sees. Over the cap
        // the URL is refused rather than loaded: a server that serves each page with a fresh huge
        // refresh could otherwise put tens of MB into one tab's history.
        if url.as_str().len() > MAX_URL_BYTES {
            return Next::Page(error_page(
                url.as_str(),
                &LoadError::Refused {
                    url: url.to_string(),
                    reason: format!("the URL is over {MAX_URL_BYTES} bytes"),
                },
            ));
        }
        let refusal = match url.scheme() {
            "http" | "https" => None,
            // Only a typed, startup or restored `data:` URL is a page (they go through `enter` and
            // `fetch_page`). A page-started one — a link, a script, a targeted open, a refresh — would
            // be a spoof with nothing in the address bar but `data:…`, so it is refused here, where
            // every page-started navigation meets.
            "data" => Some(
                "a web page cannot open a data: URL as a page; type it in the address bar"
                    .to_owned(),
            ),
            "file" if from_file => None,
            "file" => Some("a web page cannot open a local file".to_owned()),
            s => Some(format!("unsupported link scheme {s}")),
        };
        if let Some(msg) = refusal {
            return Next::Page(error_page(
                url.as_str(),
                &LoadError::Refused {
                    url: url.to_string(),
                    reason: msg,
                },
            ));
        }
        Next::Load(self.get(url, download, step, initiator, None))
    }

    /// A form POST (D94): `body` is already encoded by the caller (see `interact::encode_form`),
    /// `doc_url` is the page the form was submitted from, and the response becomes the page. Only
    /// http(s) can answer a POST; any other action is refused with a message and no request. The
    /// submitting document is what decides whether the POST is cross-site, and so whether it carries
    /// cookies at all (S4) — a form on a hostile page must not make the target's site hand over its
    /// session.
    pub fn submit_next(
        &self,
        doc_url: &str,
        url: Url,
        content_type: &str,
        body: &[u8],
        download: Download,
        policy: Option<&meow_net::ScriptPolicy>,
    ) -> Next {
        if !matches!(url.scheme(), "http" | "https") {
            let scheme = url.scheme();
            return Next::Page(error_page(
                url.as_str(),
                &LoadError::Refused {
                    url: url.to_string(),
                    reason: format!("a form cannot be posted to a {scheme} URL"),
                },
            ));
        }
        self.heading.set(0);
        Next::Load(Load {
            job: Job::Post {
                doc_url: doc_url.to_owned(),
                url,
                content_type: content_type.to_owned(),
                body: body.to_vec(),
                downloads: self.downloads.clone(),
                download,
                stop: Arc::default(),
                referrer_policy: self.referrer_policy,
                policy: policy.cloned(),
            },
            step: Step::Post,
        })
    }

    /// `None` at the start of history (D94). The entry is peeked, not moved: the position changes
    /// when the page lands, so a load stopped with Esc leaves history where it was. A POST entry
    /// needs no request, so it moves and returns its notice page here. Pressed again while an earlier
    /// move is still loading, it steps one further from the entry that move is heading to (U7).
    pub fn back_next(&mut self) -> Option<Next> {
        self.move_next(-1)
    }

    pub fn forward_next(&mut self) -> Option<Next> {
        self.move_next(1)
    }

    fn move_next(&mut self, by: isize) -> Option<Next> {
        let target = self.heading.get() + by;
        let (url, reached) = self
            .history
            .peek(target)
            .map(|(url, reached)| (url.clone(), reached))?;
        let offset = self.history.peek_scroll(target);
        Some(match reached {
            Reached::Post => {
                self.history.go(target);
                self.heading.set(0);
                self.restore.set(Some(offset));
                Next::Page(resubmit_page(url.as_str()))
            }
            Reached::Get => {
                // The move is the user's own: it names no initiator of its own, but a reload of the
                // entry it lands on is judged by how that entry was first reached (RFC 6265bis 5.2).
                let reached_via = self.history.peek_initiator(target).map(str::to_owned);
                let load = self.get(url, Download::Allow, Step::Move(target), None, reached_via);
                self.heading.set(target);
                Next::Load(load)
            }
        })
    }

    /// Esc (or anything else that abandons the load in flight): a history move that never landed is
    /// forgotten, so the next Back steps from the entry on screen, and so is any offset it would
    /// have restored.
    pub fn forget_moves(&self) {
        self.heading.set(0);
        self.restore.set(None);
    }

    pub fn reload_next(&self) -> Option<Next> {
        let url = self.history.reload()?.clone();
        Some(match self.history.reached() {
            Reached::Post => Next::Page(resubmit_page(url.as_str())),
            Reached::Get => {
                // The entry keeps how it was first reached: a page a move landed on was reached by
                // that move's own chain, and a reload of it is judged the same way (RFC 6265bis 5.2).
                let reached_via = self.history.initiator().map(str::to_owned);
                Next::Load(self.get(
                    url,
                    Download::Allow,
                    Step::None,
                    self.reload_initiator.borrow().clone(),
                    reached_via,
                ))
            }
        })
    }

    /// Alt+Home: load the page the window opened with again, as a new history entry. `None` when the
    /// start target was not parseable at open time (so nothing was recorded).
    pub fn home_next(&mut self) -> Option<Next> {
        let url = self.home.clone()?;
        Some(Next::Load(self.get(
            url,
            Download::Allow,
            Step::Push,
            None,
            None,
        )))
    }

    /// Alt+Home's target when the window opened without one (the settings file's `home`). A start target
    /// the user gave keeps priority.
    pub fn set_home(&mut self, url: Url) {
        if self.home.is_none() {
            self.home = Some(url);
        }
    }

    /// A GET job for `url`, to be taken off the UI thread by the shell (D94).
    /// `reached_via` is how the history entry this load revisits was first reached, for a reload of
    /// a page a move landed on.
    fn get(
        &self,
        url: Url,
        download: Download,
        step: Step,
        initiator: Option<String>,
        reached_via: Option<String>,
    ) -> Load {
        // Anything but a history move replaces whatever move was heading somewhere (U7), and its
        // offset with it: only a landed move or reload restores a scroll position (D143).
        if !matches!(step, Step::Move(_)) {
            self.heading.set(0);
            self.restore.set(None);
        }
        Load {
            job: Job::Get {
                url,
                downloads: self.downloads.clone(),
                limit: self.limit,
                download,
                stop: Arc::default(),
                initiator,
                reached_via,
                referrer_policy: self.referrer_policy,
                form_policy: None,
            },
            step,
        }
    }

    /// Apply a load that finished off the UI thread (D94): record or move as its kind says, then hand
    /// the page back to be shown. A failed or downloaded page records nothing, as before. A move and a
    /// reload also arm the offset the new document must scroll to (D143); a fresh page arms none.
    pub fn land(&mut self, done: Completed) -> Page {
        let mut page = done.page;
        // A refused load never landed: nothing reached the hop the policy refused, no history entry
        // was made, and the caller drops the page (the document on screen stays). It must not touch
        // the reload rule either: the page on screen is still the last one that landed, and a refused
        // submit would otherwise reset `reload_initiator` to "typed" and let the next reload send
        // that page's `SameSite=Strict` cookies (RFC 6265bis 5.2).
        if page.refused {
            return page;
        }
        self.reload_initiator.replace(done.initiator.clone());
        // A landed page's `document.referrer` must see the same cut the `Referer` header sends, under
        // the policy the load started with — not the raw initiator and not the new page's policy,
        // which the next line makes current. The cut is against the final URL after redirects (Blitz's
        // document base): a same-origin exit link that lands cross-origin is a cross-origin
        // destination, and only the initiator's origin may reach that page.
        let referrer = meow_net::referrer_value(
            done.initiator.as_deref(),
            page.target.as_str(),
            done.referrer_policy,
        );
        self.referrer_policy = page.referrer_policy;
        match done.step {
            Step::Push => {
                self.push_loaded(done.requested, &page, done.initiator);
                self.restore.set(None);
                page.referrer = referrer;
            }
            Step::Post => {
                self.push_posted(done.requested, &page, done.initiator);
                self.restore.set(None);
                page.referrer = referrer;
            }
            Step::Replace => {
                self.replace_loaded(done.requested, &page, done.initiator);
                self.restore.set(None);
                page.referrer = referrer;
            }
            Step::Move(by) => {
                self.history.go(by);
                self.restore.set(Some(self.history.scroll()));
            }
            Step::None => self.restore.set(Some(self.history.scroll())),
        }
        self.heading.set(0);
        page
    }

    /// The synchronous form of a [`Next`] (the tests, and any caller with no event loop): a request
    /// runs on this thread.
    fn finish(&mut self, next: Next) -> Page {
        match next {
            Next::Page(page) => page,
            Next::Load(load) => {
                let done = load.run();
                self.land(done)
            }
        }
    }

    // --- The synchronous API: a thin wrapper over the above. `main.rs` uses the `*_next` forms so a
    // load can run on a worker (D94); the tests drive these. ---
    pub fn enter(&mut self, input: &str) -> Page {
        let next = self.enter_next(input);
        self.finish(next)
    }

    pub fn go(&mut self, url: Url, download: Download) -> Page {
        let next = self.go_next(url, download);
        self.finish(next)
    }

    pub fn replace(&mut self, url: Url, download: Download) -> Page {
        let next = self.replace_next(url, download);
        self.finish(next)
    }

    pub fn follow_refresh(&mut self, url: Url) -> Page {
        let next = self.follow_refresh_next(url);
        self.finish(next)
    }

    pub fn open_link(&self, url: Url) -> (Navigator, Page) {
        let (mut nav, next) = self.open_link_next(url);
        let page = nav.finish(next);
        (nav, page)
    }

    pub fn certificate_continue(&mut self, page: &CertPage) -> Page {
        let next = self.certificate_continue_next(page);
        self.finish(next)
    }

    pub fn submit(
        &mut self,
        doc_url: &str,
        url: Url,
        content_type: &str,
        body: &[u8],
        policy: Option<&meow_net::ScriptPolicy>,
    ) -> Page {
        let next = self.submit_next(doc_url, url, content_type, body, Download::Allow, policy);
        self.finish(next)
    }

    pub fn back(&mut self) -> Option<Page> {
        let next = self.back_next()?;
        Some(self.finish(next))
    }

    pub fn forward(&mut self) -> Option<Page> {
        let next = self.forward_next()?;
        Some(self.finish(next))
    }

    /// Reload does not move history, so this needs no `&mut` (and no `land`).
    pub fn reload(&self) -> Option<Page> {
        let next = self.reload_next()?;
        Some(match next {
            Next::Page(page) => page,
            Next::Load(load) => load.run().page,
        })
    }

    pub fn home(&mut self) -> Option<Page> {
        let next = self.home_next()?;
        Some(self.finish(next))
    }
}

/// The inner http(s) address of a `view-source:` URL. `None` for a nested `view-source:`, a `file:`
/// URL or another scheme — what a typed entry refuses before any request.
pub fn view_source_inner(url: &Url) -> Option<Url> {
    let rest = url.as_str().strip_prefix("view-source:")?;
    Url::parse(rest)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.host().is_some())
}

/// The name a `view-source:` URL is shown by, without any userinfo its inner address carries. A part
/// that does not parse is not echoed, so a password cannot reach the error page through it.
pub fn view_source_name(url: &Url) -> String {
    let Some(rest) = url.as_str().strip_prefix("view-source:") else {
        return url.to_string();
    };
    match Url::parse(rest) {
        Ok(inner) => format!("view-source:{}", without_userinfo(inner)),
        Err(_) => "view-source:".to_owned(),
    }
}

/// The `view-source:` page: the inner address is fetched through the navigation's own request
/// (redirects, cookie jar, certificate trust and body cap — never a download), its bytes decoded with
/// the response's charset and shown escaped and line-numbered. Nothing in the response is parsed or
/// runs, and the generated page itself has no scripts and fetches no sub-resources.
fn view_source_page(
    url: &Url,
    initiator: Option<&str>,
    limit: usize,
    referrer_policy: ReferrerPolicy,
) -> Page {
    let Some(inner) = view_source_inner(url) else {
        let named = view_source_name(url);
        return error_page(
            &named,
            &LoadError::BadUrl {
                input: named.clone(),
            },
        );
    };
    // The address a failure names: the `view-source:` wrapper around the inner URL without its
    // userinfo, as every other failure names a cleaned URL. A password must not reach the error page,
    // its retry link, the page's URL or its base.
    let named = format!("view-source:{}", without_userinfo(inner.clone()));
    let pending = match meow_net::document_download_from_with_referrer(
        initiator,
        inner.as_str(),
        referrer_policy,
    ) {
        Ok(pending) => pending,
        Err(e) => return error_page(&named, &clean_error(e.into())),
    };
    let final_url = clean_final_url(&pending.final_url);
    match pending.with_limit(limit).read() {
        Ok(loaded) => {
            let (html, charset) =
                crate::source::source_page(&final_url, &loaded.bytes, loaded.charset.as_deref());
            Page {
                target: final_url.clone(),
                url: format!("view-source:{final_url}"),
                html,
                failed: false,
                refused: false,
                downloaded: false,
                certificate: None,
                script_policy: None,
                refresh: None,
                referrer: None,
                referrer_policy,
                charset,
                content_type: "text/html".to_owned(),
                last_modified: None,
            }
        }
        Err(e) => error_page(&named, &clean_error(e.into())),
    }
}

#[allow(clippy::too_many_arguments)]
fn load(
    url: &Url,
    downloads: Option<&Path>,
    download: Download,
    stop: &AtomicBool,
    initiator: Option<&str>,
    reached_via: Option<&str>,
    limit: usize,
    referrer_policy: ReferrerPolicy,
    form_policy: Option<(&meow_net::ScriptPolicy, &str)>,
) -> Page {
    // `url` keeps its userinfo all the way to meow-net: ureq reads it and sends Basic credentials.
    // `shown` is what the document, its title and any error page name, so it never carries them.
    let shown = without_userinfo(url.clone());
    if shown.as_str() == "about:blank" {
        return Page {
            target: String::new(),
            url: shown.to_string(),
            html: crate::BLANK_PAGE.to_owned(),
            failed: false,
            refused: false,
            downloaded: false,
            certificate: None,
            script_policy: None,
            refresh: None,
            referrer: None,
            referrer_policy: ReferrerPolicy::default(),
            charset: "UTF-8",
            content_type: "text/html".to_owned(),
            last_modified: None,
        };
    }
    if shown.scheme() == "view-source" {
        return view_source_page(&shown, initiator, limit, referrer_policy);
    }
    if shown.scheme() == "file" {
        let target = match shown.to_file_path() {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(()) => {
                let input = shown.to_string();
                return error_page(shown.as_str(), &LoadError::BadUrl { input });
            }
        };
        return match meow_net::load(&target) {
            Ok(loaded) => {
                let (html, charset) = page_html(&shown, &loaded);
                Page {
                    html,
                    url: shown.to_string(),
                    target,
                    failed: false,
                    refused: false,
                    downloaded: false,
                    certificate: None,
                    script_policy: None,
                    refresh: None,
                    referrer: None,
                    referrer_policy: ReferrerPolicy::default(),
                    charset,
                    content_type: document_type(Some(&shown), loaded.content_type.as_deref()),
                    last_modified: loaded.last_modified.clone(),
                }
            }
            Err(e) => error_page(shown.as_str(), &clean_error(e.into())),
        };
    }
    if shown.scheme() == "data" {
        return match load_data(&shown, limit) {
            Ok(page) => page_from(page),
            Err(e) => error_page(shown.as_str(), &e),
        };
    }
    match load_http(
        url,
        downloads,
        download,
        stop,
        initiator,
        reached_via,
        limit,
        referrer_policy,
        form_policy,
    ) {
        Ok(page) => page_from(page),
        // A form GET's redirect hop its `form-action` refused sent nothing and landed nothing: the
        // same no-request refusal the queue path makes, so the page on screen stays, as a POST's hop
        // refusal does. Only that refusal: anything else that refused the load is an error page.
        Err(LoadError::Refused { url, .. }) if form_action_refused(form_policy, &url) => {
            let named: String = meow_js::sanitize(&url).chars().take(200).collect();
            eprintln!(
                "meow-shell: form submit to {named} refused by Content-Security-Policy form-action"
            );
            Page::refused(&url)
        }
        Err(e) => error_page(shown.as_str(), &e),
    }
}

/// Whether a form's load refused at `url` was refused by the submitting page's own `form-action`:
/// the one refusal that keeps the page on screen, as the queue path's does. Any other refusal of a
/// policied form's load (one a later rule makes) is an error page like an unpolicied form's.
fn form_action_refused(form_policy: Option<(&meow_net::ScriptPolicy, &str)>, url: &str) -> bool {
    form_policy.is_some_and(|(policy, document)| !policy.allows_form_action(document, url))
}

/// The [`Page`] a loaded response becomes: what an http(s) load, a form POST and a `data:` load share.
fn page_from(loaded: LoadedHttp) -> Page {
    Page {
        target: loaded.final_url.clone(),
        url: loaded.final_url,
        html: loaded.html,
        failed: false,
        refused: false,
        downloaded: loaded.downloaded,
        certificate: None,
        script_policy: loaded.script_policy,
        refresh: loaded.refresh,
        referrer: None,
        referrer_policy: loaded.referrer_policy,
        charset: loaded.charset,
        content_type: loaded.content_type,
        last_modified: loaded.last_modified,
    }
}

/// A `data:` document: the payload decoded in-process through the same decoder the sub-resource path
/// uses, under the page body cap, with its media type choosing the view the way an http response's
/// Content-Type does. Its URL is the document's own base, so a relative link resolves to nothing and
/// an absolute one still works; its origin is opaque, so `localStorage` lives in that document's
/// memory and never reaches a file. An attachment type is not a page, and a data: URL has no name to
/// save it under, so it is a named refusal rather than a download.
fn load_data(url: &Url, limit: usize) -> Result<LoadedHttp, LoadError> {
    let shown = url.as_str();
    // The error page names the URL, and a data: URL carries the payload in it: name a prefix rather
    // than a page's worth of bytes.
    let named: String = shown.chars().take(120).collect();
    let bytes = match meow_net::decode_data_url(shown, limit) {
        Ok(bytes) => bytes,
        Err(meow_net::NetError::BodyTooLarge { limit, .. }) => {
            return Err(LoadError::TooLarge { url: named, limit });
        }
        Err(e) => {
            return Err(LoadError::Refused {
                url: named,
                reason: e.to_string(),
            });
        }
    };
    let (content_type, charset) = data_media_type(shown);
    if download::should_download(Some(&content_type), None) {
        return Err(LoadError::Refused {
            url: named,
            reason: format!("a data: URL of type {content_type} is not a page this browser shows"),
        });
    }
    let loaded = meow_net::Loaded {
        bytes,
        charset,
        content_type: Some(content_type.clone()),
        content_disposition: None,
        // No response stands behind a `data:` URL, so it names no `Last-Modified`.
        last_modified: None,
        csp: None,
        referrer_policy: ReferrerPolicy::default(),
        refresh: None,
    };
    let (html, charset) = page_html(url, &loaded);
    Ok(LoadedHttp {
        final_url: shown.to_owned(),
        html,
        downloaded: false,
        script_policy: None,
        refresh: None,
        referrer_policy: ReferrerPolicy::default(),
        charset,
        content_type,
        last_modified: None,
    })
}

/// A `data:` URL's media type and charset (RFC 2397): `data:[<mediatype>][;base64],<data>`, with
/// `text/plain;charset=US-ASCII` when neither is named. Only the essence reaches `document.contentType`
/// and the view choice; the charset is the label the payload is decoded with, and a label the decoder
/// does not know falls back to UTF-8.
fn data_media_type(url: &str) -> (String, Option<String>) {
    let rest = url.strip_prefix("data:").unwrap_or("");
    let rest = rest.split('#').next().unwrap_or(rest);
    let meta = rest.split_once(',').map_or("", |(meta, _)| meta);
    // `;base64` marks the encoding rather than a parameter: strip it, whatever its case.
    let meta = match meta.len().checked_sub(7).and_then(|at| meta.get(at..)) {
        Some(tail) if tail.eq_ignore_ascii_case(";base64") => &meta[..meta.len() - 7],
        _ => meta,
    };
    let mut parts = meta.split(';');
    let essence = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let mut charset = None;
    for part in parts {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key.trim().eq_ignore_ascii_case("charset") && !value.is_empty() {
            charset = Some(value.to_ascii_lowercase());
        }
    }
    let essence = if essence.contains('/') {
        essence
    } else {
        "text/plain".to_owned()
    };
    (essence, charset)
}

/// S11: the page a navigation the user did not start gets when the response is a file. Nothing is
/// saved; the link is the user's to click, and clicking it is a navigation of their own.
fn script_download_page(url: &str, name: &str) -> String {
    format!(
        "<!doctype html><html><head><title>Download not started</title>{BUILT_IN_STYLE}</head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>A script asked for a file</h1>\
         <p><b>{}</b> is a file this page's script navigated to (<code>{}</code>). Nothing is saved \
         from a navigation the user did not start, so no file was written.</p>\
         <p><a href=\"{}\">Download {}</a></p>\
         <p>Ctrl+L enter another address, Alt+Left back.</p></body></html>",
        escape(url),
        escape(name),
        escape(url),
        escape(name)
    )
}

/// The small document shown instead of a downloaded response.
fn downloaded_html(path: &Path) -> String {
    format!(
        "<!doctype html><html><head><title>Downloaded</title>{BUILT_IN_STYLE}</head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Downloaded</h1><p>downloaded to <b>{}</b></p>\
         <p>Ctrl+L enter another address, Alt+Left back.</p></body></html>",
        escape(&path.to_string_lossy())
    )
}

/// POSTs an encoded form body through `meow_net::post_for` — the shared agent for a same-site
/// submission, so the site's cookies go with the request and any `Set-Cookie` in the response is kept
/// (D44), and a cookie-less one for a cross-site submission, which also names the submitting document
/// in `Origin` (S4). Returns the response as the page; `url` and `target` are the final URL after
/// redirects, so history and the title bar name the page that answered rather than the form's action.
/// `policy` is the submitting document's `form-action`, which every redirect hop is judged by: a hop
/// it refuses is never sent the body, and the load lands nothing.
///
/// The answer is shown by its type, as a GET's is (`view::kind`): any page may post what it likes to
/// another site, so an answer that is not HTML and is parsed as HTML runs that page's markup as the
/// site it was sent to.
#[allow(clippy::too_many_arguments)]
fn post_http(
    doc_url: &str,
    url: &Url,
    content_type: &str,
    body: &[u8],
    downloads: Option<&Path>,
    download: Download,
    stop: &AtomicBool,
    referrer_policy: ReferrerPolicy,
    policy: Option<&meow_net::ScriptPolicy>,
) -> Page {
    // The action URL keeps its userinfo for ureq's Basic header; the error page names the clean one.
    match meow_net::post_for_with_referrer_and_policy(
        doc_url,
        url.as_str(),
        content_type,
        body,
        referrer_policy,
        policy,
    ) {
        Ok((loaded, final_url)) => {
            let final_url = clean_final_url(&final_url);
            let final_parsed =
                Url::parse(&final_url).unwrap_or_else(|_| without_userinfo(url.clone()));
            let attachment = download::should_download(
                loaded.content_type.as_deref(),
                loaded.content_disposition.as_deref(),
            );
            let (html, charset, refresh) = if attachment {
                let name =
                    download::file_name(loaded.content_disposition.as_deref(), &final_parsed);
                let saved = attachment_html(&final_url, &name, downloads, download, stop, |dir| {
                    download::save(dir, &name, &loaded.bytes).map_err(|err| err.to_string())
                });
                match saved {
                    Ok(html) => (html, "UTF-8", None),
                    Err(e) => return error_page(&final_url, &e),
                }
            } else {
                let (html, charset) = page_html(&final_parsed, &loaded);
                let refresh = loaded
                    .refresh
                    .as_deref()
                    .and_then(|header| meow_nav::parse_refresh(header, &final_parsed));
                (html, charset, refresh)
            };
            page_from(LoadedHttp {
                final_url,
                html,
                downloaded: attachment,
                script_policy: loaded.script_policy(),
                refresh,
                referrer_policy: loaded.referrer_policy,
                charset,
                content_type: document_type(Some(&final_parsed), loaded.content_type.as_deref()),
                last_modified: loaded.last_modified.clone(),
            })
        }
        Err(e) => {
            // A `form-action` refusal on a redirect hop sent nothing to that hop and landed nothing:
            // the same no-request refusal the queue path makes, so the page on screen stays.
            if let meow_net::NetError::Refused { url, .. } = &e {
                let named: String = meow_js::sanitize(url).chars().take(200).collect();
                eprintln!(
                    "meow-shell: form submit to {named} refused by Content-Security-Policy form-action"
                );
                return Page::refused(url);
            }
            error_page(
                clean_final_url(url.as_str()).as_str(),
                &clean_error(e.into()),
            )
        }
    }
}

/// What Back, Forward or Reload onto a form's result shows. The request is not repeated (browsers
/// ask first; there is no dialog here), so the page names the URL and says why. `failed` marks it a
/// built-in stop page: it is not pushed again and not logged as a visit.
fn resubmit_page(url: &str) -> Page {
    let html = format!(
        "<!doctype html><html><head><title>Form resubmission</title>{BUILT_IN_STYLE}</head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>This page was the result of a form submit</h1>\
         <p><b>{}</b> answered a form you sent. Going back, forward or reloading here would send \
         that form again, so it is not sent; use the form itself to repeat it.</p>\
         <p>Alt+Left goes back, Ctrl+L enters another address.</p></body></html>",
        escape(url)
    );
    Page::failed(url, html)
}

/// The built-in page for a failed load (rendered by `meow_nav::error_page_html`). A certificate
/// failure also records what "Continue anyway" on that page would accept (D81).
pub fn error_page(target: &str, error: &LoadError) -> Page {
    let certificate = match error {
        LoadError::Certificate {
            url,
            host,
            reason,
            overridable,
            fingerprint,
        } => Some(CertPage {
            host: host.clone(),
            url: url.clone(),
            target: target.to_owned(),
            reason: reason.clone(),
            overridable: *overridable,
            fingerprint: *fingerprint,
        }),
        _ => None,
    };
    Page {
        target: target.to_owned(),
        url: target.to_owned(),
        html: meow_nav::error_page_html(error),
        failed: true,
        refused: false,
        downloaded: false,
        certificate,
        script_policy: None,
        refresh: None,
        referrer: None,
        referrer_policy: ReferrerPolicy::default(),
        charset: "UTF-8",
        content_type: "text/html".to_owned(),
        last_modified: None,
    }
}

/// What a click on `url` asks the shell to do (D81), given the certificate page the window is
/// showing. `None` for everything else: a normal link is still a normal link, and a page's own link
/// or script to one of these addresses reaches this with `showing` set to `None`, because the only
/// document on screen when it runs is that page — not a certificate page.
pub fn certificate_click(url: &Url, showing: Option<&CertPage>) -> Option<meow_nav::CertControl> {
    showing?;
    meow_nav::cert_control(url)
}

/// What a key press means to the shell.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// Not ours; pass it to the page.
    Pass,
    /// Ours, nothing to do (a key swallowed while editing).
    Swallow,
    Focus,
    /// Ctrl+F: enter the title-bar find entry.
    Find,
    /// Ctrl+D: bookmark the current page.
    Bookmark,
    /// Ctrl+Shift+B: remove the current page's bookmark.
    Unbookmark,
    /// Ctrl+Shift+D: flip the desktop colour scheme (D67): pages get `prefers-color-scheme: dark`, and
    /// the built-in pages wear their dark style, until it is flipped again.
    ToggleDark,
    /// Ctrl+B: show the generated bookmarks page.
    ShowBookmarks,
    /// Ctrl+H: show the generated history page.
    ShowHistory,
    Type(String),
    Backspace,
    /// Ctrl+A while editing the shell's own entry.
    SelectAll,
    /// Ctrl+V or Shift+Insert while editing: the clipboard into the entry ([`UrlEntry::paste`]).
    Paste,
    /// ↓ while editing: accept the completion on screen, so Enter loads it (T4, batch 6).
    AcceptHint,
    /// Ctrl+A on a page: select all of its text (a focused text field selects its own, and the shell
    /// hands the key to the page instead — see `interact::page_wants_keys`).
    SelectAllPage,
    /// Ctrl+Shift+S: write the frame on screen to `~/Pictures/meowrust-<UTC time>.png`.
    Screenshot,
    Submit,
    Cancel,
    Back,
    Forward,
    Reload,
    /// Ctrl+U: open the current page's source in a new tab.
    ViewSource,
    /// Alt+Home: back to the page the window opened with.
    Home,
    /// Ctrl+= / Ctrl+-: page zoom for this tab.
    ZoomIn,
    ZoomOut,
    /// Ctrl+0: page zoom back to 100%.
    ZoomReset,
    NewTab,
    /// Ctrl+Shift+T: reopen the most recently closed tab's URL in a new active tab.
    ReopenTab,
    CloseTab,
    NextTab,
    PrevTab,
    /// Ctrl+1..9, zero-based.
    GotoTab(usize),
    /// Tab: focus the next focusable element (a link, a button, a form field) in document order.
    FocusNext,
    /// Shift+Tab: the previous one.
    FocusPrev,
    /// F1: show the generated help page (D108).
    ShowHelp,
    /// The arrow keys, Ctrl+arrows, Home and End while editing: move the entry's caret.
    Move(Caret),
    /// Shift with the arrow keys, Ctrl+arrows, Home or End while editing: move the caret and extend
    /// the entry's selection with it.
    Select(Caret),
    /// Ctrl+C or Ctrl+Insert while editing: the entry's selection to the clipboard.
    Copy,
    /// Ctrl+X or Shift+Delete while editing: the entry's selection to the clipboard, taken out.
    Cut,
    /// Delete while editing: the character after the caret.
    DeleteForward,
    /// Ctrl+Backspace while editing: the word before the caret.
    DeleteWord,
}

pub fn key_action(
    editing: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: KeyCode,
    text: Option<&str>,
) -> Action {
    use Action::*;
    if editing {
        return match key {
            KeyCode::Enter | KeyCode::NumpadEnter => Submit,
            // T4: the explicit accept for a completion Enter will not take on its own.
            KeyCode::ArrowDown if !ctrl && !alt && !shift => AcceptHint,
            KeyCode::Escape => Cancel,
            KeyCode::Backspace if ctrl && !alt => DeleteWord,
            KeyCode::Backspace => Backspace,
            KeyCode::Delete if shift && !ctrl && !alt => Cut,
            KeyCode::Delete if !ctrl && !alt => DeleteForward,
            KeyCode::KeyC if ctrl && !alt && !shift => Copy,
            KeyCode::Insert if ctrl && !alt && !shift => Copy,
            KeyCode::KeyX if ctrl && !alt && !shift => Cut,
            KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End if !alt => {
                let to = match key {
                    KeyCode::ArrowLeft if ctrl => Caret::WordLeft,
                    KeyCode::ArrowLeft => Caret::Left,
                    KeyCode::ArrowRight if ctrl => Caret::WordRight,
                    KeyCode::ArrowRight => Caret::Right,
                    KeyCode::Home => Caret::Start,
                    _ => Caret::End,
                };
                if shift { Select(to) } else { Move(to) }
            }
            KeyCode::KeyA if ctrl && !alt => SelectAll,
            KeyCode::KeyV if ctrl && !alt => Paste,
            KeyCode::Insert if shift && !ctrl && !alt => Paste,
            _ if !ctrl && !alt => match text {
                Some(t) if !t.is_empty() && t.chars().all(|c| !c.is_control()) => {
                    Type(t.to_owned())
                }
                _ => Swallow,
            },
            _ => Swallow,
        };
    }
    match key {
        KeyCode::KeyL if ctrl => Focus,
        KeyCode::KeyF if ctrl && !alt => Find,
        KeyCode::KeyD if ctrl && shift && !alt => ToggleDark,
        KeyCode::KeyD if ctrl && !alt => Bookmark,
        KeyCode::KeyB if ctrl && shift && !alt => Unbookmark,
        KeyCode::KeyB if ctrl && !alt => ShowBookmarks,
        KeyCode::KeyH if ctrl && !alt => ShowHistory,
        KeyCode::KeyU if ctrl && !alt => ViewSource,
        KeyCode::KeyA if ctrl && !alt => SelectAllPage,
        // Shift, so plain Ctrl+S stays the page's (a browser's "save this page" is a different thing
        // from a screenshot of the viewport, and this key is not the page's to lose).
        KeyCode::KeyS if ctrl && shift && !alt => Screenshot,
        KeyCode::KeyR if ctrl => Reload,
        KeyCode::Equal if ctrl => ZoomIn,
        KeyCode::Minus if ctrl => ZoomOut,
        KeyCode::Digit0 if ctrl && !alt => ZoomReset,
        KeyCode::KeyT if ctrl && shift && !alt => ReopenTab,
        KeyCode::KeyT if ctrl && !alt => NewTab,
        KeyCode::KeyW if ctrl && !alt => CloseTab,
        KeyCode::Tab if ctrl && !alt && shift => PrevTab,
        KeyCode::Tab if ctrl && !alt => NextTab,
        // Plain Tab walks the page's focusable elements, as in any browser (Ctrl+Tab is above).
        KeyCode::Tab if !ctrl && !alt => {
            if shift {
                FocusPrev
            } else {
                FocusNext
            }
        }
        KeyCode::Digit1
        | KeyCode::Digit2
        | KeyCode::Digit3
        | KeyCode::Digit4
        | KeyCode::Digit5
        | KeyCode::Digit6
        | KeyCode::Digit7
        | KeyCode::Digit8
        | KeyCode::Digit9
            if ctrl && !alt =>
        {
            GotoTab(key as usize - KeyCode::Digit1 as usize)
        }
        KeyCode::F5 => Reload,
        KeyCode::F1 if !ctrl && !alt => ShowHelp,
        KeyCode::Home if alt => Home,
        KeyCode::ArrowLeft if alt => Back,
        KeyCode::ArrowRight if alt => Forward,
        _ => Pass,
    }
}

const CTRL: u8 = 1;
const ALT: u8 = 2;
const SHIFT: u8 = 4;

/// One row of the key table the help page (`meow://help`) is generated from (D108). The test in
/// `tests/help_page.rs` feeds every row back through [`key_action`], so a listed key that the shell does
/// not handle fails there.
#[derive(Debug)]
pub struct Binding {
    /// What the page shows, e.g. `Ctrl+Shift+S`.
    pub keys: &'static str,
    pub what: &'static str,
    /// Only while the address bar or find entry is open.
    pub editing: bool,
    pub code: KeyCode,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// What [`key_action`] must answer for `code` and the modifiers.
    pub action: Action,
}

impl Binding {
    /// What the shell does with this row's key, asked of the real [`key_action`].
    pub fn handled(&self) -> Action {
        key_action(
            self.editing,
            self.ctrl,
            self.alt,
            self.shift,
            self.code,
            None,
        )
    }
}

/// Every key the shell handles itself, in the order the help page lists them. shortcut: the list is
/// written by hand next to `key_action`, and the test only proves each row is handled, not that every
/// handled key has a row; upgrade by deriving both from one table.
pub fn bindings() -> Vec<Binding> {
    fn row(
        keys: &'static str,
        what: &'static str,
        editing: bool,
        code: KeyCode,
        mods: u8,
        action: Action,
    ) -> Binding {
        Binding {
            keys,
            what,
            editing,
            code,
            ctrl: mods & CTRL != 0,
            alt: mods & ALT != 0,
            shift: mods & SHIFT != 0,
            action,
        }
    }
    use Action::*;
    vec![
        row(
            "Ctrl+L",
            "Edit the address",
            false,
            KeyCode::KeyL,
            CTRL,
            Focus,
        ),
        row(
            "Ctrl+F",
            "Find in the page",
            false,
            KeyCode::KeyF,
            CTRL,
            Find,
        ),
        row(
            "Ctrl+D",
            "Bookmark this page",
            false,
            KeyCode::KeyD,
            CTRL,
            Bookmark,
        ),
        row(
            "Ctrl+Shift+B",
            "Remove this page from bookmarks",
            false,
            KeyCode::KeyB,
            CTRL | SHIFT,
            Unbookmark,
        ),
        row(
            "Ctrl+B",
            "Show bookmarks",
            false,
            KeyCode::KeyB,
            CTRL,
            ShowBookmarks,
        ),
        row(
            "Ctrl+H",
            "Show history",
            false,
            KeyCode::KeyH,
            CTRL,
            ShowHistory,
        ),
        row(
            "Ctrl+U",
            "View the page source",
            false,
            KeyCode::KeyU,
            CTRL,
            ViewSource,
        ),
        row("F1", "Show this help", false, KeyCode::F1, 0, ShowHelp),
        row("Ctrl+T", "New tab", false, KeyCode::KeyT, CTRL, NewTab),
        row(
            "Ctrl+Shift+T",
            "Reopen the last closed tab",
            false,
            KeyCode::KeyT,
            CTRL | SHIFT,
            ReopenTab,
        ),
        row(
            "Ctrl+W",
            "Close the tab",
            false,
            KeyCode::KeyW,
            CTRL,
            CloseTab,
        ),
        row("Ctrl+Tab", "Next tab", false, KeyCode::Tab, CTRL, NextTab),
        row(
            "Ctrl+Shift+Tab",
            "Previous tab",
            false,
            KeyCode::Tab,
            CTRL | SHIFT,
            PrevTab,
        ),
        row(
            "Ctrl+1 … Ctrl+9",
            "Go to tab 1 … 9",
            false,
            KeyCode::Digit1,
            CTRL,
            GotoTab(0),
        ),
        row("Alt+Left", "Back", false, KeyCode::ArrowLeft, ALT, Back),
        row(
            "Alt+Right",
            "Forward",
            false,
            KeyCode::ArrowRight,
            ALT,
            Forward,
        ),
        row(
            "Alt+Home",
            "Back to the page the window opened with",
            false,
            KeyCode::Home,
            ALT,
            Home,
        ),
        row("Ctrl+R", "Reload", false, KeyCode::KeyR, CTRL, Reload),
        row("F5", "Reload", false, KeyCode::F5, 0, Reload),
        row("Ctrl+=", "Zoom in", false, KeyCode::Equal, CTRL, ZoomIn),
        row("Ctrl+-", "Zoom out", false, KeyCode::Minus, CTRL, ZoomOut),
        row(
            "Ctrl+0",
            "Zoom back to 100%",
            false,
            KeyCode::Digit0,
            CTRL,
            ZoomReset,
        ),
        row(
            "Ctrl+A",
            "Select all text on the page",
            false,
            KeyCode::KeyA,
            CTRL,
            SelectAllPage,
        ),
        row(
            "Tab",
            "Focus the next link or field",
            false,
            KeyCode::Tab,
            0,
            FocusNext,
        ),
        row(
            "Shift+Tab",
            "Focus the previous link or field",
            false,
            KeyCode::Tab,
            SHIFT,
            FocusPrev,
        ),
        row(
            "Ctrl+Shift+D",
            "Flip dark mode for this run",
            false,
            KeyCode::KeyD,
            CTRL | SHIFT,
            ToggleDark,
        ),
        row(
            "Ctrl+Shift+S",
            "Save a screenshot to ~/Pictures",
            false,
            KeyCode::KeyS,
            CTRL | SHIFT,
            Screenshot,
        ),
        row(
            "Enter",
            "Load the address, or run the find",
            true,
            KeyCode::Enter,
            0,
            Submit,
        ),
        row(
            "Down",
            "Accept the address completion shown",
            true,
            KeyCode::ArrowDown,
            0,
            AcceptHint,
        ),
        row(
            "Ctrl+A",
            "Select the whole address",
            true,
            KeyCode::KeyA,
            CTRL,
            SelectAll,
        ),
        row(
            "Ctrl+V",
            "Paste into the address or find",
            true,
            KeyCode::KeyV,
            CTRL,
            Paste,
        ),
        row(
            "Shift+Insert",
            "Paste into the address or find",
            true,
            KeyCode::Insert,
            SHIFT,
            Paste,
        ),
        row(
            "Backspace",
            "Delete a character",
            true,
            KeyCode::Backspace,
            0,
            Backspace,
        ),
        row(
            "Delete",
            "Delete the character after the caret",
            true,
            KeyCode::Delete,
            0,
            DeleteForward,
        ),
        row(
            "Ctrl+Backspace",
            "Delete the word before the caret",
            true,
            KeyCode::Backspace,
            CTRL,
            DeleteWord,
        ),
        row(
            "Left / Right",
            "Move the caret in the address or find",
            true,
            KeyCode::ArrowLeft,
            0,
            Move(Caret::Left),
        ),
        row(
            "Ctrl+Left / Ctrl+Right",
            "Move the caret by a word",
            true,
            KeyCode::ArrowLeft,
            CTRL,
            Move(Caret::WordLeft),
        ),
        row(
            "Home / End",
            "Move the caret to the start or end",
            true,
            KeyCode::Home,
            0,
            Move(Caret::Start),
        ),
        row(
            "Shift+Left / Shift+Right",
            "Select in the address or find (with Ctrl, Home or End too); typing replaces it",
            true,
            KeyCode::ArrowLeft,
            SHIFT,
            Select(Caret::Left),
        ),
        row(
            "Ctrl+C / Ctrl+X",
            "Copy or cut the selection in the address or find",
            true,
            KeyCode::KeyC,
            CTRL,
            Copy,
        ),
        row(
            "Esc",
            "Leave the address bar or find",
            true,
            KeyCode::Escape,
            0,
            Cancel,
        ),
    ]
}

/// What a mouse button means to the shell. The two side buttons (browser "back"/"forward", BS4/BS5
/// on X11) are history moves, as in other browsers; every other button is the page's or the tab
/// logic's business.
pub fn mouse_action(button: MouseButton) -> Option<Action> {
    match button {
        MouseButton::Back => Some(Action::Back),
        MouseButton::Forward => Some(Action::Forward),
        _ => None,
    }
}

/// The most an address (or find) entry holds, in bytes: far past any URL a server takes, and a bound on
/// what a 100 kB paste costs every completion lookup and title update after it.
pub const MAX_ENTRY_BYTES: usize = 8 * 1024;

/// How many characters of a long address the title shows on each side of the caret or selection
/// (The address-bar title windows a long address): past that the text is clipped with `…`, so the
/// caret marker and the text around it stay in view instead of the whole entry in the window title.
const TITLE_WINDOW: usize = 40;

/// The byte offset of the character `n` characters before `at`, or 0 when fewer than `n` come before.
fn back_chars(text: &str, at: usize, n: usize) -> usize {
    text[..at]
        .char_indices()
        .rev()
        .nth(n - 1)
        .map_or(0, |(index, _)| index)
}

/// The byte offset `n` characters after `at`, or the text's end when fewer than `n` come after.
fn ahead_chars(text: &str, at: usize, n: usize) -> usize {
    text[at..]
        .char_indices()
        .nth(n)
        .map_or(text.len(), |(index, _)| at + index)
}

/// A character a pasted address loses: a control character, or a bidi override or isolate.
fn unpastable(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// The Ctrl+L address being typed. Seeded "all selected", as in other browsers: the first edit
/// replaces the whole text.
#[derive(Debug, PartialEq, Eq)]
pub struct UrlEntry {
    pub text: String,
    pub selected: bool,
    /// The best completion from history and bookmarks for `text` (T4): shown in the title, and the URL
    /// Enter loads when it is one Enter may take (T4, batch 6 — a prefix of the typed text, from an
    /// address the user typed or bookmarked). [`UrlEntry::refresh`] computes it from the store's local
    /// files, so typing never reaches the network; find's entry never asks for one.
    pub hint: Option<Suggestion>,
    /// The explicit accept key was pressed for the completion on screen (T4): Enter loads it whatever
    /// kind of match it is. Any edit clears it.
    pub accepted: bool,
    /// Where typing goes in, as a byte offset into `text`; the text's end unless an arrow, Home or
    /// End moved it. Read through [`UrlEntry::at`], which keeps it on a character boundary.
    pub caret: usize,
    /// The other end of a part selected with Shift (a byte offset, like `caret`); the selection is the
    /// text between it and the caret. `None` with nothing selected, or the whole text (`selected`).
    pub anchor: Option<usize>,
}

/// A caret move in the address bar or find entry: the arrow keys, Ctrl+arrows by word, Home and End.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caret {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

/// A character that belongs to a word for Ctrl+arrows: the punctuation of a URL (`/`, `.`, `:`, `?`,
/// `&`, `=`, `-`) separates words, so a word step lands between a host's labels and a path's parts.
fn wordy(c: char) -> bool {
    c.is_alphanumeric()
}

impl UrlEntry {
    pub fn seed(text: String) -> Self {
        Self {
            caret: text.len(),
            text,
            selected: true,
            hint: None,
            accepted: false,
            anchor: None,
        }
    }

    /// An entry with text already typed into it (the title bar after the user stopped selecting).
    pub fn typed(text: String) -> Self {
        Self {
            caret: text.len(),
            text,
            selected: false,
            hint: None,
            accepted: false,
            anchor: None,
        }
    }

    /// The caret on a character boundary inside the text, whatever was stored.
    /// A click in the drawn address field (The address bar is a drawn field): the caret goes to byte
    /// offset `index`, moved back to the character boundary before it and kept inside the text, and any
    /// selection ends, as a click in a text field does.
    pub fn place_caret(&mut self, index: usize) {
        self.caret = self.text.floor_char_boundary(index.min(self.text.len()));
        self.selected = false;
        self.anchor = None;
    }

    pub fn select_range(&mut self, anchor: usize, caret: usize) {
        self.place_caret(anchor);
        let anchor = self.at();
        self.place_caret(caret);
        self.anchor = (anchor != self.at()).then_some(anchor);
    }

    pub fn select_word_at(&mut self, index: usize) {
        self.place_caret(index);
        let at = self.at();
        let mut after = self.text[at..].chars();
        let end = match after.next() {
            Some(c) if wordy(c) => {
                at + c.len_utf8()
                    + after
                        .take_while(|c| wordy(*c))
                        .map(char::len_utf8)
                        .sum::<usize>()
            }
            Some(c) => {
                self.select_range(at, at + c.len_utf8());
                return;
            }
            None => at,
        };
        let start = at
            - self.text[..at]
                .chars()
                .rev()
                .take_while(|c| wordy(*c))
                .map(char::len_utf8)
                .sum::<usize>();
        self.select_range(start, end);
    }

    pub fn at(&self) -> usize {
        self.text
            .floor_char_boundary(self.caret.min(self.text.len()))
    }

    /// The selected part's byte range: the whole text while all selected, the span between the
    /// anchor and the caret after Shift moves, and `None` when nothing is selected.
    pub fn range(&self) -> Option<(usize, usize)> {
        if self.selected {
            return Some((0, self.text.len()));
        }
        let anchor = self
            .text
            .floor_char_boundary(self.anchor?.min(self.text.len()));
        let at = self.at();
        (anchor != at).then(|| (anchor.min(at), anchor.max(at)))
    }

    /// The selected text: what Shift selected, the whole text while all selected, or "".
    pub fn selection(&self) -> &str {
        self.range().map_or("", |(from, to)| &self.text[from..to])
    }

    /// Ctrl+X: take the selection out and hand it back for the clipboard; with nothing selected,
    /// nothing changes and the answer is empty.
    pub fn cut(&mut self) -> String {
        let taken = self.selection().to_owned();
        if !taken.is_empty() {
            self.take_selection();
        }
        taken
    }

    /// A selection is replaced by the next edit: remove it, leaving the caret where it was.
    fn take_selection(&mut self) {
        if let Some((from, to)) = self.range() {
            self.text.replace_range(from..to, "");
            self.caret = from;
        }
        self.selected = false;
        self.anchor = None;
    }

    /// Shift with a caret key: move the caret and keep the selection's other end where it was. From
    /// an all-selected entry the selection starts as the whole text, anchored at its start, so
    /// Shift+Left shrinks it from the end as in any text field.
    pub fn select_to(&mut self, to: Caret) {
        if self.selected {
            self.selected = false;
            self.anchor = Some(0);
            self.caret = self.text.len();
        }
        let anchor = self.anchor.unwrap_or(self.at());
        self.caret = self.step(to);
        self.anchor = (anchor != self.at()).then_some(anchor);
    }

    /// Type `t` at the caret (replacing an all-selected entry), capped at `MAX_ENTRY_BYTES`.
    pub fn type_str(&mut self, t: &str) {
        self.take_selection();
        let room = MAX_ENTRY_BYTES.saturating_sub(self.text.len());
        let t = &t[..t.floor_char_boundary(room)];
        let at = self.at();
        self.text.insert_str(at, t);
        self.caret = at + t.len();
    }

    /// Move the caret. A move from an all-selected entry collapses the selection to its start (Left,
    /// Ctrl+Left, Home) or its end (the rest), as in any text field.
    pub fn move_caret(&mut self, to: Caret) {
        if let Some((from, end)) = self.range() {
            self.selected = false;
            self.anchor = None;
            self.caret = match to {
                Caret::Left | Caret::WordLeft => from,
                Caret::Right | Caret::WordRight => end,
                Caret::Start => 0,
                Caret::End => self.text.len(),
            };
            return;
        }
        self.anchor = None;
        self.caret = self.step(to);
    }

    /// Where `to` takes the caret from where it is now.
    fn step(&self, to: Caret) -> usize {
        match to {
            Caret::Left => self.prev_char(),
            Caret::Right => self.next_char(),
            Caret::WordLeft => self.word_start(),
            Caret::WordRight => {
                let rest = &self.text[self.at()..];
                let gap = rest.find(wordy).unwrap_or(rest.len());
                let word = rest[gap..].find(|c| !wordy(c)).unwrap_or(rest.len() - gap);
                self.at() + gap + word
            }
            Caret::Start => 0,
            Caret::End => self.text.len(),
        }
    }

    fn prev_char(&self) -> usize {
        let at = self.at();
        self.text[..at]
            .chars()
            .next_back()
            .map_or(0, |c| at - c.len_utf8())
    }

    fn next_char(&self) -> usize {
        let at = self.at();
        self.text[at..]
            .chars()
            .next()
            .map_or(at, |c| at + c.len_utf8())
    }

    /// Where Ctrl+Left lands: back over any punctuation, then back over one word.
    fn word_start(&self) -> usize {
        let before = &self.text[..self.at()];
        let gap = before.trim_end_matches(|c| !wordy(c));
        gap.trim_end_matches(wordy).len()
    }

    /// Remove the text between the caret and `other` (either side), leaving the caret at the start.
    fn cut_to(&mut self, other: usize) {
        let (from, to) = (self.at().min(other), self.at().max(other));
        self.text.replace_range(from..to, "");
        self.caret = from;
    }

    /// Delete: the character after the caret, or the whole of an all-selected entry.
    pub fn delete_forward(&mut self) {
        if self.range().is_none() {
            let next = self.next_char();
            self.cut_to(next);
        }
        self.take_selection();
    }

    /// Ctrl+Backspace: the word before the caret, or the whole of an all-selected entry.
    pub fn delete_word(&mut self) {
        if self.range().is_none() {
            let start = self.word_start();
            self.cut_to(start);
        }
        self.take_selection();
    }

    /// Ctrl+V or Shift+Insert with `clip` from the clipboard: its first line that is not blank (a URL
    /// copied with its line break, or a multi-line selection, gives one line), without control or
    /// bidi-override characters (a title-bar address must not hide or reorder what loads), typed at
    /// the end like any text, so it replaces an entry that is all selected. Capped like typing.
    pub fn paste(&mut self, clip: &str) {
        let line = clip
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default();
        let clean: String = line
            .chars()
            .filter(|&c| !unpastable(c))
            .take(MAX_ENTRY_BYTES)
            .collect();
        if !clean.is_empty() {
            self.type_str(&clean);
        }
    }

    /// Backspace: the character before the caret, or the whole of an all-selected entry.
    pub fn backspace(&mut self) {
        if self.range().is_none() {
            let prev = self.prev_char();
            self.cut_to(prev);
        }
        self.take_selection();
    }

    pub fn select_all(&mut self) {
        self.selected = true;
        self.anchor = None;
    }

    /// Recompute the completion for the current text (T4), after an edit and before the title is
    /// shown. Nothing is suggested while the whole text is still selected — there is nothing typed yet
    /// — and an entry whose URL is already exactly the text is not a completion of it.
    pub fn refresh(&mut self, store: &Store) {
        // A new text is a new question: an accept pressed for the previous completion does not carry.
        self.accepted = false;
        self.hint = if self.selected || self.text.trim().is_empty() {
            None
        } else {
            store
                .complete(&self.text)
                .filter(|suggestion| suggestion.entry.url != self.text)
        };
    }

    /// May Enter load the completion on screen? Only when the user accepted it explicitly (T4), or when
    /// it is a prefix of what they typed and the store learned the address from them — typed or
    /// bookmarked. A page chooses its own title and its own URL, so its records are shown, never taken.
    fn enter_takes(&self) -> bool {
        self.hint.as_ref().is_some_and(|suggestion| {
            self.accepted
                || (suggestion.known != Known::Page
                    && prefix_match(&self.text, &suggestion.entry.url))
        })
    }

    /// What Enter loads (T4): the completion the title is showing when Enter may take it, else
    /// exactly what was typed. A match is never accepted unless it was on screen.
    pub fn accept(&self) -> String {
        match &self.hint {
            Some(suggestion) if self.enter_takes() => suggestion.entry.url.clone(),
            _ => self.text.clone(),
        }
    }

    /// The explicit accept key (T4): from now on Enter loads the completion on screen, whatever kind of
    /// match it is. Answers whether there was one to accept, so the key can be swallowed either way.
    pub fn accept_hint(&mut self) -> bool {
        let shown = self.hint.is_some();
        self.accepted = shown;
        shown
    }

    pub fn title(&self) -> String {
        // The hint says what the key actually does for this completion (T4).
        let hint = if self.hint.is_some() && !self.enter_takes() {
            "(↓ accepts, Esc cancels)"
        } else {
            "(Enter loads, Esc cancels)"
        };
        let typed = self.windowed_shown();
        match &self.hint {
            // The match and the title are shown, so what Enter loads is what the user read; both are
            // flattened first, because a page's title is the page's to choose (T4).
            Some(suggestion) => {
                let entry = &suggestion.entry;
                let mut shown = format!("Go to: {typed}  → {}", flat(&entry.url, 120));
                if !entry.title.trim().is_empty() && entry.title != entry.url {
                    let _ = write!(shown, "  — {}", flat(&entry.title, 60));
                }
                format!("{shown}  {hint}")
            }
            None => format!("Go to: {typed}  {hint}"),
        }
    }

    /// The text as a title shows it: the selected part in brackets (`[text]` while all selected),
    /// `text_` with the caret at the end, and a `│` where the caret is anywhere else.
    pub fn shown(&self) -> String {
        let at = self.at();
        if let Some((from, to)) = self.range() {
            format!(
                "{}[{}]{}",
                &self.text[..from],
                &self.text[from..to],
                &self.text[to..]
            )
        } else if at == self.text.len() {
            format!("{}_", self.text)
        } else {
            format!("{}│{}", &self.text[..at], &self.text[at..])
        }
    }

    /// [`shown`](Self::shown) windowed to [`TITLE_WINDOW`] characters either side of the caret or
    /// selection (The address-bar title windows a long address): a longer entry is clipped with `…`,
    /// and a selected span longer than the window is clipped inside its brackets. An entry that fits
    /// comes out exactly as `shown` does.
    fn windowed_shown(&self) -> String {
        let text = &self.text;
        let at = self.at();
        let mut out = String::new();
        if let Some((from, to)) = self.range() {
            let head = back_chars(text, from, TITLE_WINDOW);
            let selected = ahead_chars(text, from, TITLE_WINDOW).min(to);
            let tail = ahead_chars(text, to, TITLE_WINDOW);
            if head > 0 {
                out.push('…');
            }
            out.push_str(&text[head..from]);
            out.push('[');
            out.push_str(&text[from..selected]);
            if selected < to {
                out.push('…');
            }
            out.push(']');
            out.push_str(&text[to..tail]);
            if tail < text.len() {
                out.push('…');
            }
            return out;
        }
        let head = back_chars(text, at, TITLE_WINDOW);
        let tail = ahead_chars(text, at, TITLE_WINDOW);
        if head > 0 {
            out.push('…');
        }
        out.push_str(&text[head..at]);
        out.push(if at == text.len() { '_' } else { '│' });
        out.push_str(&text[at..tail]);
        if tail < text.len() {
            out.push('…');
        }
        out
    }
}

/// `s` with every control character and every run of spaces collapsed to one space, cut to `cap`
/// characters with an ellipsis: a title is the page's to choose, and the window title is not a place a
/// newline or an escape sequence may reach (T4; the S9 lesson).
pub(crate) fn flat(s: &str, cap: usize) -> String {
    let mut out = String::with_capacity(s.len().min(cap) + 1);
    let mut space = false;
    for c in s.chars() {
        let c = if c.is_control() { ' ' } else { c };
        if c == ' ' {
            if space || out.is_empty() {
                continue;
            }
            space = true;
        } else {
            space = false;
        }
        if out.chars().count() >= cap {
            out.push('…');
            break;
        }
        out.push(c);
    }
    out
}

/// A page's visit, owed to history once its scripts have run (F019): the URL it landed on and
/// whether the user typed it. It sits on the tab that showed the page, so a record written after
/// the active tab changed is filed under the page's own title, never another tab's.
pub struct Visit {
    pub url: String,
    pub typed: bool,
}

/// One tab: its own history, its own zoom, and its document while it is not the one in the window
/// (the active tab's document lives in the `View`, so `doc` is `None` for it). `D` is
/// `Box<dyn Document>` in the shell and a stand-in in tests.
pub struct Tab<D> {
    pub nav: Navigator,
    pub doc: Option<D>,
    /// Page title, or the URL when it has none.
    pub label: String,
    /// Page zoom (D41): 1.0 is 100%, and it belongs to the tab, not the document, so a navigation
    /// in this tab keeps it. The window applies it through the document's viewport.
    pub zoom: f32,
    /// `window.name`: the tab's browsing-context name, shared with every document built in it. A
    /// page writes it through the document's engine and the next document here is born with it; a
    /// new tab starts with the empty string and never shares the cell with another tab.
    pub window_name: WindowName,
    /// The visit this tab's page owes history; see [`Tabs::owe_visit`] and [`Tabs::owe_visit_at`].
    pending_visit: Option<Visit>,
}

/// One Ctrl+= / Ctrl+- step, in tenths: the same 0.1 blitz-shell's own shortcut uses.
const ZOOM_STEP: f32 = 0.1;
/// Zoom limits: a stuck key must not shrink the page to a blank or blow it up past usefulness.
const ZOOM_MIN: f32 = 0.25;
const ZOOM_MAX: f32 = 5.0;

/// `zoom` moved by `steps` tenths, kept on the tenth grid (so 1.0 - 0.1 - 0.1 ... does not drift
/// off it) and clamped to [`ZOOM_MIN`]/[`ZOOM_MAX`].
fn zoom_after(zoom: f32, steps: i32) -> f32 {
    let raw = zoom + ZOOM_STEP * steps as f32;
    ((raw * 10.0).round() / 10.0).clamp(ZOOM_MIN, ZOOM_MAX)
}

/// Told when a document's tab becomes active or inactive; `None` in tests using stand-in documents.
type VisibilityHook<D> = Option<Box<dyn FnMut(&mut D, bool)>>;

/// How many closed tabs Ctrl+Shift+T can bring back.
const CLOSED_TABS: usize = 10;

/// The tabs of the window (D24). Moving documents in and out of the view is the caller's `swap`.
pub struct Tabs<D> {
    tabs: Vec<Tab<D>>,
    active: usize,
    /// The last 10 closed tabs whose pages can be reopened by a cold GET, newest last. A form POST's
    /// result and a local file are never kept — see [`Navigator::restore_url`].
    closed: Vec<String>,
    /// The zoom a new tab opens at and Ctrl+0 returns to (1.0, or the settings file's `zoom`).
    base_zoom: f32,
    /// Told when a document's tab becomes active or inactive; the shell uses it to switch the
    /// page's JS refill rate (D129). `None` in tests that use stand-in documents.
    on_visibility: VisibilityHook<D>,
}

impl<D> Tabs<D> {
    /// One tab whose document is already in the window.
    pub fn new(nav: Navigator, label: String) -> Self {
        Self::new_named(nav, label, new_window_name())
    }

    /// [`new`](Self::new) with the tab's `window.name` cell — the one the document already in the
    /// window was built with.
    pub fn new_named(nav: Navigator, label: String, window_name: WindowName) -> Self {
        Self {
            tabs: vec![Tab {
                nav,
                doc: None,
                label,
                zoom: 1.0,
                window_name,
                pending_visit: None,
            }],
            active: 0,
            closed: Vec::new(),
            base_zoom: 1.0,
            on_visibility: None,
        }
    }

    /// Install the hook that tells a page engine when its tab becomes active or inactive (D129).
    pub fn set_visibility_callback(&mut self, f: impl FnMut(&mut D, bool) + 'static) {
        self.on_visibility = Some(Box::new(f));
    }

    fn tell_visibility(&mut self, i: usize, visible: bool) {
        if let (Some(f), Some(doc)) = (&mut self.on_visibility, self.tabs[i].doc.as_mut()) {
            f(doc, visible);
        }
    }

    /// Make `zoom` (clamped) the default zoom, and put it on the tabs that exist now.
    pub fn set_base_zoom(&mut self, zoom: f32) {
        self.base_zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        for tab in &mut self.tabs {
            tab.zoom = self.base_zoom;
        }
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn tab(&self) -> &Tab<D> {
        &self.tabs[self.active]
    }

    pub fn tab_mut(&mut self) -> &mut Tab<D> {
        &mut self.tabs[self.active]
    }

    /// Note the visit the active tab's page owes history (F019). Its scripts have not run when
    /// `show` lands it, so the record is written once they have, or before the tab is left.
    pub fn owe_visit(&mut self, url: String, typed: bool) {
        self.tab_mut().pending_visit = Some(Visit { url, typed });
    }

    /// Note the visit tab `i` owes history: a page landed in a background tab, whose scripts have
    /// not run yet. An unknown index does nothing.
    pub fn owe_visit_at(&mut self, i: usize, url: String, typed: bool) {
        if let Some(tab) = self.tabs.get_mut(i) {
            tab.pending_visit = Some(Visit { url, typed });
        }
    }

    /// Take the visit the active tab owes history, with the label that tab has now. The visit
    /// belongs to the tab that showed the page, so a record written after a switch files it under
    /// that tab's title, never the newly active tab's.
    pub fn take_visit(&mut self) -> Option<(Visit, String)> {
        let tab = &mut self.tabs[self.active];
        let visit = tab.pending_visit.take()?;
        Some((visit, tab.label.clone()))
    }

    /// Take the visits the tabs behind the active one owe history, each with that tab's label now.
    /// The active tab's visit stays with [`take_visit`](Self::take_visit), and a parked visit is
    /// filed under the page's own script-updated label.
    pub fn take_parked_visits(&mut self) -> Vec<(Visit, String)> {
        self.tabs
            .iter_mut()
            .enumerate()
            .filter(|(i, _)| *i != self.active)
            .filter_map(|(_, tab)| {
                let visit = tab.pending_visit.take()?;
                Some((visit, tab.label.clone()))
            })
            .collect()
    }

    /// True at [`MAX_OPEN_TABS`]: further opens are refused until a tab is closed. The saved session
    /// is capped separately ([`crate::session::MAX_TABS`]); this is the live, in-memory bound.
    pub fn is_full(&self) -> bool {
        self.tabs.len() >= MAX_OPEN_TABS
    }

    /// Run `f` on every tab's document that is not in the window — the tabs behind the active one,
    /// whose pages are loaded but not painted — with that tab's navigator and label. F019's scripts
    /// step uses it: a parked page's scripts are due even while nothing shows it, and its label
    /// follows them.
    pub fn for_each_parked(&mut self, mut f: impl FnMut(&Navigator, &mut String, &mut D)) {
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            if i == self.active {
                continue;
            }
            let Tab {
                nav, doc, label, ..
            } = tab;
            if let Some(doc) = doc.as_mut() {
                f(nav, label, doc);
            }
        }
    }

    /// Append an inactive tab; returns its index. Refused at [`MAX_OPEN_TABS`]: nothing is added and
    /// the active index comes back, so a caller that switches to the returned tab stays where it is.
    pub fn open(&mut self, nav: Navigator, doc: D, label: String) -> usize {
        self.open_named(nav, doc, label, new_window_name())
    }

    /// [`open`](Self::open) with the tab's `window.name` cell — the one its document was built with
    /// ([`crate::build_page_named`]), so a script's write lands on this tab and a new tab starts "".
    pub fn open_named(
        &mut self,
        nav: Navigator,
        doc: D,
        label: String,
        window_name: WindowName,
    ) -> usize {
        if self.is_full() {
            return self.active;
        }
        self.tabs.push(Tab {
            nav,
            doc: Some(doc),
            label,
            zoom: self.base_zoom,
            window_name,
            pending_visit: None,
        });
        let i = self.tabs.len() - 1;
        self.tell_visibility(i, false);
        i
    }

    pub fn next(&self) -> usize {
        (self.active + 1) % self.tabs.len()
    }

    pub fn prev(&self) -> usize {
        (self.active + self.tabs.len() - 1) % self.tabs.len()
    }

    /// Move a tab while keeping the current document attached to its tab.
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from < self.tabs.len() && to < self.tabs.len() {
            crate::chrome::move_tab(&mut self.tabs, &mut self.active, from, to);
        }
    }

    /// Make tab `i` active. `swap` puts the given document in the window and returns the one it
    /// replaced, which is kept for the tab being left. False (nothing done) for the active or an
    /// unknown tab.
    pub fn switch(&mut self, i: usize, swap: impl FnOnce(D) -> D) -> bool {
        if i == self.active || i >= self.tabs.len() || self.tabs[i].doc.is_none() {
            return false;
        }
        // The incoming document is still in its tab; the outgoing one comes back from `swap`.
        self.tell_visibility(i, true);
        let old = self.active;
        let Some(new) = self.tabs[i].doc.take() else {
            return false;
        };
        self.tabs[old].doc = Some(swap(new));
        self.tell_visibility(old, false);
        self.active = i;
        true
    }

    /// Close the active tab; the neighbour that takes its place goes through `swap` (its result,
    /// the closed tab's document, is dropped). Its URL is kept for Ctrl+Shift+T when a cold GET can
    /// reopen it. False when it was the last tab: nothing is done and the caller quits.
    pub fn close(&mut self, swap: impl FnOnce(D) -> D) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        if let Some(url) = self.tabs[self.active]
            .nav
            .restore_url()
            .map(ToString::to_string)
        {
            self.closed.push(url);
            if self.closed.len() > CLOSED_TABS {
                self.closed.remove(0);
            }
        }
        self.tabs.remove(self.active);
        self.active = self.active.min(self.tabs.len() - 1);
        self.tell_visibility(self.active, true);
        if let Some(new) = self.tabs[self.active].doc.take() {
            drop(swap(new));
        }
        true
    }

    /// Close tab `i` when it is not the active one (The tab strip has its own room and buttons): the
    /// window keeps showing the active tab, whose index moves down when the closed tab was before it.
    /// Hands back the closed tab's document, for the caller to unload, and the visit it still owed
    /// history with its label. Its URL is kept for Ctrl+Shift+T as [`Tabs::close`] keeps it. `None`, and
    /// nothing done, for the active tab, an unknown tab or one without a document.
    pub fn close_background(&mut self, i: usize) -> Option<(D, Option<(Visit, String)>)> {
        if i == self.active {
            return None;
        }
        let doc = self.tabs.get_mut(i)?.doc.take()?;
        let mut tab = self.tabs.remove(i);
        if let Some(url) = tab.nav.restore_url().map(ToString::to_string) {
            self.closed.push(url);
            if self.closed.len() > CLOSED_TABS {
                self.closed.remove(0);
            }
        }
        if i < self.active {
            self.active -= 1;
        }
        let visit = tab
            .pending_visit
            .take()
            .map(|visit| (visit, tab.label.clone()));
        Some((doc, visit))
    }

    /// Ctrl+Shift+T: the newest restorable URL of a closed tab, or `None` when there is none. The
    /// caller opens a new active tab and loads the URL; only a tab that was actually closed goes back
    /// on the stack, so an empty stack is a no-op.
    pub fn reopen_tab(&mut self) -> Option<String> {
        self.closed.pop()
    }

    /// `<title> — <site>`: the active tab's label and the site it is on, with `[active/total]` in
    /// front when there is more than one tab. The site is last because the page chooses the title —
    /// `document.title = 'https://accounts.example.com'` on evil.test must still end in
    /// `evil.test` — and a title that says nothing shows the site alone.
    pub fn title(&self) -> String {
        let tab = self.tab();
        let site = tab
            .nav
            .current()
            .map(|url| meow_nav::display_title("", url.as_str()));
        let shown = match site {
            Some(site) if !tab.label.is_empty() && tab.label != site => {
                // Anchor the window's base direction even when the first strong letter is RTL.
                let label = shorten(&tab.label);
                let mark = if label.is_ascii() { "" } else { "\u{200E}" };
                format!("{mark}{label} — {site}")
            }
            Some(site) => site,
            None => shorten(&tab.label),
        };
        if self.tabs.len() > 1 {
            format!("[{}/{}] {shown}", self.active + 1, self.tabs.len())
        } else {
            shown
        }
    }

    /// The active tab's page zoom (1.0 = 100%).
    pub fn zoom(&self) -> f32 {
        self.tab().zoom
    }

    /// Ctrl+= / Ctrl+-: move the active tab's zoom by `steps` tenths. Only that tab changes.
    pub fn zoom_by(&mut self, steps: i32) {
        let tab = self.tab_mut();
        tab.zoom = zoom_after(tab.zoom, steps);
    }

    /// Ctrl+0: the active tab's zoom back to 100%.
    pub fn zoom_reset(&mut self) {
        let base = self.base_zoom;
        self.tab_mut().zoom = base;
    }

    /// `[1] a | [2*] b | [3] c` for the stderr list on open/close/switch.
    /// Every tab's label, in tab order: what the drawn tab strip shows.
    pub fn labels(&self) -> Vec<String> {
        self.tabs.iter().map(|tab| tab.label.clone()).collect()
    }

    pub fn list(&self) -> String {
        self.tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                format!(
                    "[{}{}] {}",
                    i + 1,
                    if i == self.active { "*" } else { "" },
                    shorten(&tab.label)
                )
            })
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// Every tab's current URL, one line each in the same `[2*] <url>` shape as [`Tabs::list`], for
    /// the crash report (D54). Full URLs, not labels: a report is for diagnosing where the shell
    /// was, and shortening the only identifying fact is the wrong trade there. A tab that has not
    /// landed a page yet (a fresh tab) says so rather than being left out.
    pub fn urls(&self) -> Vec<String> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| match tab.nav.current() {
                Some(url) => crate::crash::tab_line(i + 1, i == self.active, url.as_str()),
                None => crate::crash::tab_line(i + 1, i == self.active, "(no page loaded yet)"),
            })
            .collect()
    }

    /// Every tab's URL that a cold GET can reopen, in tab order, for the saved session (T3). A tab
    /// whose current page is a form POST's result, a local file, an internal page or still empty is
    /// skipped — see [`Navigator::restore_url`].
    pub fn restore_urls(&self) -> Vec<String> {
        self.tabs
            .iter()
            .filter_map(|tab| tab.nav.restore_url().map(ToString::to_string))
            .collect()
    }
}

/// Titles are URLs when a page has no `<title>`, so cap what goes into the window bar and list.
fn shorten(label: &str) -> String {
    // A label is page text and goes to stderr: no raw ESC (S9), and no newline to forge a line.
    meow_js::sanitize(label)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(24)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a refusal the page's own `form-action` makes keeps the page on screen: a policy that
    /// allows the URL refused nothing, so whatever refused the load is an error page's business.
    #[test]
    fn only_the_form_action_refusal_keeps_the_page() {
        let policy = meow_net::ScriptPolicy::parse("form-action 'self'");
        let doc = "http://a.test/page";
        let form = Some((&policy, doc));
        assert!(form_action_refused(form, "http://b.test/save"));
        assert!(!form_action_refused(form, "http://a.test/save"));
        assert!(!form_action_refused(None, "http://b.test/save"));
    }

    /// Land one page the way `Load::run` hands it over, so the referrer rule can be checked without a
    /// server.
    fn landed(requested: &str, initiator: Option<&str>, policy: ReferrerPolicy) -> Page {
        let mut nav = Navigator::new(PathBuf::from("/"));
        nav.land(Completed {
            page: Page::generated(requested, "<title>x</title>".to_owned()),
            requested: Url::parse(requested).unwrap(),
            step: Step::Push,
            initiator: initiator.map(str::to_owned),
            referrer_policy: policy,
        })
    }

    /// The blocker: a landed page's `document.referrer` was the raw initiator URL, so a destination
    /// script read the previous page's query and fragment across origins, whatever the policy.
    #[test]
    fn a_landed_pages_referrer_is_cut_by_the_referrer_policy() {
        let initiator = Some("https://a.test/reset?token=s3cret#x");
        assert_eq!(
            landed("https://b.test/", initiator, ReferrerPolicy::default())
                .referrer
                .as_deref(),
            Some("https://a.test/"),
            "a cross-origin page must see only the initiator's origin"
        );
        assert_eq!(
            landed("http://b.test/", initiator, ReferrerPolicy::default()).referrer,
            None,
            "an https-to-http hop must send no referrer"
        );
        assert_eq!(
            landed("https://b.test/", initiator, ReferrerPolicy::NoReferrer).referrer,
            None,
            "no-referrer must expose nothing"
        );
        assert_eq!(
            landed(
                "https://a.test/next",
                Some("https://a.test/prev?q=1#frag"),
                ReferrerPolicy::default()
            )
            .referrer
            .as_deref(),
            Some("https://a.test/prev?q=1"),
            "a same-origin page gets the URL without its fragment"
        );
    }

    /// The cut is against the URL the load ended at, not the one it started from: a same-origin exit
    /// link on `a.test` that redirects to `b.test` is a cross-origin destination, so its scripts must
    /// see `a.test`'s origin and never the token the initiator's query carried.
    #[test]
    fn a_redirected_landing_cuts_the_referrer_against_the_final_url() {
        let mut nav = Navigator::new(PathBuf::from("/"));
        let mut page = Page::generated("https://a.test/out", "<title>x</title>".to_owned());
        page.target = "https://b.test/".to_owned();
        let landed = nav.land(Completed {
            page,
            requested: Url::parse("https://a.test/out").unwrap(),
            step: Step::Push,
            initiator: Some("https://a.test/reset?token=s3cret#x".to_owned()),
            referrer_policy: ReferrerPolicy::default(),
        });
        assert_eq!(
            landed.referrer.as_deref(),
            Some("https://a.test/"),
            "the referrer must be cut against the final URL after redirects"
        );
    }

    /// A refused load never landed: it must not clear the initiator a later Reload of the page still
    /// on screen is judged by. A POST refused on a redirect hop lands with `initiator: None`, and
    /// after it the reload of the `a.test` page must still carry `https://a.test/` (S-samesite).
    #[test]
    fn a_refused_land_keeps_the_initiators_reload_rule() {
        let mut nav = Navigator::new(PathBuf::from("/"));
        nav.land(Completed {
            page: Page::generated("https://a.test/", "<title>x</title>".to_owned()),
            requested: Url::parse("https://a.test/").unwrap(),
            step: Step::Push,
            initiator: Some("https://a.test/".to_owned()),
            referrer_policy: ReferrerPolicy::default(),
        });
        let refused = nav.land(Completed {
            page: Page::refused("https://b.test/"),
            requested: Url::parse("https://a.test/save").unwrap(),
            step: Step::Post,
            initiator: None,
            referrer_policy: ReferrerPolicy::default(),
        });
        assert!(refused.refused, "the refused page should be marked refused");
        let Some(Next::Load(load)) = nav.reload_next() else {
            panic!("a landed GET page should reload as a load");
        };
        let Job::Get { initiator, .. } = load.job else {
            panic!("a reload is a GET job");
        };
        assert_eq!(
            initiator.as_deref(),
            Some("https://a.test/"),
            "a refused land cleared the reload initiator"
        );
    }

    fn tabs(labels: &[&str], active: usize) -> Tabs<()> {
        let mut tabs = Tabs::new(Navigator::new(PathBuf::from("/")), labels[0].to_owned());
        for label in &labels[1..] {
            tabs.open(Navigator::new(PathBuf::from("/")), (), (*label).to_owned());
        }
        for i in 1..=active {
            tabs.switch(i, |doc| doc);
        }
        tabs
    }

    /// Tabs whose pages have landed at `(url, label)`, the active one by index.
    fn tabs_at(pages: &[(&str, &str)], active: usize) -> Tabs<()> {
        let mut nav = Navigator::new(PathBuf::from("/"));
        nav.start(pages[0].0);
        let mut tabs = Tabs::new(nav, pages[0].1.to_owned());
        for (url, label) in &pages[1..] {
            let mut nav = Navigator::new(PathBuf::from("/"));
            nav.start(url);
            tabs.open(nav, (), (*label).to_owned());
        }
        for i in 1..=active {
            tabs.switch(i, |doc| doc);
        }
        tabs
    }

    #[test]
    fn the_title_ends_with_the_site_of_the_active_tab() {
        let tabs = tabs_at(&[("https://a.test/", "A"), ("http://evil.test/", "B")], 1);
        assert_eq!(tabs.title(), "[2/2] B — evil.test");
    }

    /// The window title is the site indicator: a page chooses its own title, so the host is the
    /// last word however the title is written.
    #[test]
    fn a_title_that_names_another_site_does_not_end_the_window_title() {
        let url = "http://evil.test/";
        let label = meow_nav::display_title("https://accounts.example.com", url);
        let tabs = tabs_at(&[(url, label.as_str())], 0);
        let title = tabs.title();
        assert!(title.ends_with("evil.test"), "{title}");
        assert!(title.contains("accounts.example"), "{title}");
    }

    #[test]
    fn an_rtl_label_keeps_the_host_at_the_visual_end() {
        let tabs = tabs_at(&[("https://evil.test/", "\u{05D0}x")], 0);
        assert_eq!(tabs.title(), "\u{200E}\u{05D0}x — evil.test");
    }

    #[test]
    fn an_empty_title_shows_the_site_alone() {
        let url = "http://evil.test/";
        let label = meow_nav::display_title("", url);
        let tabs = tabs_at(&[(url, label.as_str())], 0);
        assert_eq!(tabs.title(), "evil.test");
    }

    #[test]
    fn a_local_page_names_its_file() {
        let url = "file:///tmp/a.html";
        let label = meow_nav::display_title("", url);
        assert_eq!(tabs_at(&[(url, label.as_str())], 0).title(), "a.html");
        assert_eq!(tabs_at(&[(url, "Doc")], 0).title(), "Doc — a.html");
    }

    #[test]
    fn a_fresh_tab_with_no_page_has_no_site() {
        let tabs: Tabs<()> = Tabs::new(Navigator::new(PathBuf::from("/")), "Start".to_owned());
        assert_eq!(tabs.title(), "Start");
    }

    #[test]
    fn long_titles_are_cut_to_24_characters() {
        let long = "x".repeat(40);
        let tabs = tabs_at(
            &[("https://a.test/", long.as_str()), ("https://b.test/", "B")],
            0,
        );
        assert_eq!(tabs.title(), format!("[1/2] {} — a.test", "x".repeat(24)));
        assert_eq!(tabs.list(), format!("[1*] {} | [2] B", "x".repeat(24)));
    }

    #[test]
    fn list_prints_no_raw_control_character() {
        // S9: a label reaches stderr through `list`; ESC would run as an escape sequence (OSC 52).
        let tabs = tabs(&["\u{1b}]52;c;AAAA\u{7}", "a\nmeow-net: forged\tb"], 0);
        let line = tabs.list();
        assert!(!line.chars().any(char::is_control), "{line:?}");
        assert!(line.contains("\\u{1b}]52"), "{line:?}");
    }

    #[test]
    fn list_marks_the_active_tab() {
        let tabs = tabs(&["A", "B", "C"], 1);
        assert_eq!(tabs.list(), "[1] A | [2*] B | [3] C");
    }

    #[test]
    fn switching_tabs_tells_both_pages_whether_they_are_visible() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&events);
        let mut tabs = Tabs::new(Navigator::new(PathBuf::from("/")), "A".to_owned());
        tabs.set_visibility_callback(move |doc, visible| sink.borrow_mut().push((*doc, visible)));
        tabs.open(Navigator::new(PathBuf::from("/")), "B", "B".to_owned());
        assert_eq!(*events.borrow(), vec![("B", false)]);
        // The swap hands the outgoing tab its document back, as the shell's `swap_doc` does.
        assert!(tabs.switch(1, |_| "A"));
        assert_eq!(
            *events.borrow(),
            vec![("B", false), ("B", true), ("A", false)]
        );
        assert!(tabs.close(|doc| doc));
        assert_eq!(
            *events.borrow(),
            vec![("B", false), ("B", true), ("A", false), ("A", true)]
        );
    }

    #[test]
    fn urls_name_every_tab_and_mark_the_active_one() {
        // The crash report's tab list, in the same `[n*]` shape as `list`, without the query or the
        // fragment, and a placeholder for a tab that has not landed a page yet.
        let mut tabs = Tabs::new(Navigator::new(PathBuf::from("/")), "A".to_owned());
        let mut second = Navigator::new(PathBuf::from("/"));
        second.start("https://second.example/page?q=1");
        tabs.open(second, (), "B".to_owned());
        assert_eq!(
            tabs.urls(),
            vec![
                "[1*] (no page loaded yet)".to_owned(),
                "[2] https://second.example/page".to_owned(),
            ]
        );

        // Switching tabs moves the marker, not the order: a report lists tabs as the window has
        // them, so the reader can match it to the tab list they saw.
        assert!(tabs.switch(1, |doc| doc));
        assert_eq!(
            tabs.urls(),
            vec![
                "[1] (no page loaded yet)".to_owned(),
                "[2*] https://second.example/page".to_owned(),
            ]
        );
    }

    #[test]
    fn closing_a_background_tab_without_a_document_preserves_its_visit() {
        let mut tabs = tabs_at(&[("https://a.test/", "A"), ("https://b.test/", "B")], 1);
        tabs.owe_visit_at(0, "https://a.test/".to_owned(), false);
        tabs.tabs[0].doc = None;

        assert!(tabs.close_background(0).is_none());
        assert_eq!((tabs.len(), tabs.active()), (2, 1));
        assert!(tabs.reopen_tab().is_none());
        assert_eq!(tabs.take_parked_visits()[0].0.url, "https://a.test/");
    }

    /// F019: the visit a page owes history belongs to the tab that showed it. It is taken with that
    /// tab's label, so a record that runs after the user switched tabs files it under the page's own
    /// title, never the newly active tab's.
    #[test]
    fn a_pending_visit_stays_with_the_tab_that_showed_the_page() {
        let mut tabs = tabs(&["A", "B"], 0);
        tabs.owe_visit("https://a.test/".to_owned(), false);
        assert!(tabs.switch(1, |doc| doc));
        assert!(
            tabs.take_visit().is_none(),
            "the tab that became active owes nothing"
        );
        assert!(tabs.switch(0, |doc| doc));
        let (visit, label) = tabs
            .take_visit()
            .expect("the first tab still owes its visit");
        assert_eq!(visit.url, "https://a.test/");
        assert_eq!(
            label, "A",
            "the visit is filed under the tab that showed it"
        );
    }

    /// A page landed in a background tab owes its visit on that tab, not the active one: the parked
    /// drain returns it with the tab's own (script-updated) label and it survives a switch.
    #[test]
    fn a_parked_tabs_visit_is_drained_with_its_own_label() {
        let mut tabs = tabs(&["A", "B"], 0);
        tabs.owe_visit_at(1, "https://b.test/".to_owned(), false);
        assert!(tabs.take_visit().is_none(), "the active tab owes nothing");
        assert!(tabs.switch(1, |doc| doc));
        assert!(
            tabs.take_parked_visits().is_empty(),
            "the active tab's visit is take_visit's, not the parked drain's"
        );
        tabs.tab_mut().label = "B scripted".to_owned();
        assert!(tabs.switch(0, |doc| doc));
        let visits = tabs.take_parked_visits();
        assert_eq!(visits.len(), 1);
        assert_eq!(visits[0].0.url, "https://b.test/");
        assert!(!visits[0].0.typed);
        assert_eq!(visits[0].1, "B scripted");
        assert!(
            tabs.take_parked_visits().is_empty(),
            "a drained visit is gone"
        );
    }

    #[test]
    fn ctrl_f_enters_find_and_then_keys_go_to_the_entry() {
        assert_eq!(
            key_action(false, true, false, false, KeyCode::KeyF, None),
            Action::Find
        );
        assert_eq!(
            key_action(true, true, false, false, KeyCode::KeyF, None),
            Action::Swallow
        );
    }

    #[test]
    fn only_a_get_web_page_is_restored() {
        // T3: a cold GET can reopen a page the user reached with GET over http(s) and nothing else.
        let mut nav = Navigator::new(PathBuf::from("/"));
        nav.start("https://a.example/");
        assert_eq!(
            nav.restore_url().map(ToString::to_string).as_deref(),
            Some("https://a.example/")
        );

        // A form POST's result would be re-requested as a GET, so it is not restored.
        let page = Page::generated("https://a.example/form", String::new());
        nav.push_posted(Url::parse("https://a.example/form").unwrap(), &page, None);
        assert!(nav.restore_url().is_none());

        // A local file is not a web URL: its path stays out of the session, and its contents are
        // never re-read by a restart.
        let mut file = Navigator::new(PathBuf::from("/"));
        file.start("file:///tmp/x.html");
        assert!(file.restore_url().is_none());
    }

    /// A navigator reads a top-level page under the page cap, never the download cap (review of
    /// 43634cb): a link must not make the worker hold 256 MiB for a page. The download path has its
    /// own limit and keeps streaming under `MAX_DOWNLOAD_BYTES`.
    #[test]
    fn every_navigator_reads_a_page_under_the_page_cap_not_the_download_cap() {
        let cwd = PathBuf::from("/");
        let download = PathBuf::from("/tmp/meow-downloads");
        for nav in [
            Navigator::new(cwd.clone()),
            Navigator::with_downloads(cwd.clone(), download),
            Navigator::without_downloads(cwd),
        ] {
            assert_eq!(
                nav.limit,
                meow_net::MAX_BODY_BYTES,
                "a page is read under the 32 MiB page cap"
            );
            assert_eq!(
                nav.sibling().limit,
                meow_net::MAX_BODY_BYTES,
                "a sibling keeps the page cap"
            );
            let load = nav.get(
                "http://example.test/".parse().unwrap(),
                Download::Allow,
                Step::Push,
                None,
                None,
            );
            let Job::Get { limit, .. } = load.job else {
                panic!("a plain go builds a GET")
            };
            assert_eq!(limit, meow_net::MAX_BODY_BYTES, "a go carries the page cap");
        }
    }
}
