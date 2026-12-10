//! The window-free half of navigation: what a typed entry, back, forward and reload load, and what
//! the window shows when a load fails. `main.rs` only maps keys to these calls and swaps documents.

use std::path::PathBuf;
use std::sync::mpsc;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use meow_nav::{History, LoadError, Url, parse_entry};
use meow_net::MeowNetProvider;
use winit::keyboard::KeyCode;

/// `NetProvider::fetch` reports the URL the bytes came from after redirects. The top-level load
/// uses it so the document base, history and title bar all name the final page, not the redirect.
struct FinalUrl(mpsc::Sender<Result<(String, Vec<u8>), String>>);

impl NetHandler for FinalUrl {
    fn bytes(self: Box<Self>, resolved_url: String, bytes: Bytes) {
        let _ = self.0.send(Ok((resolved_url, bytes.to_vec())));
    }

    fn error(self: Box<Self>, _url: String, error: String) {
        let _ = self.0.send(Err(error));
    }
}

/// GET the page through meow-net's provider and return its final URL and decoded HTML.
fn load_http(url: &Url) -> Result<(String, String), LoadError> {
    let (tx, rx) = mpsc::channel();
    MeowNetProvider::new().fetch(0, Request::get(url.clone()), Box::new(FinalUrl(tx)));
    match rx.recv() {
        Ok(Ok((final_url, bytes))) => Ok((final_url, meow_net::decode(&bytes, None).0)),
        Ok(Err(detail)) => Err(LoadError::Connect {
            url: url.to_string(),
            detail,
        }),
        Err(_) => Err(LoadError::Connect {
            url: url.to_string(),
            detail: "the fetch thread ended without a response".to_owned(),
        }),
    }
}

/// A page ready for `build_document`: `target` is the URL/path the document's base is built from
/// (the final URL after redirects for http), `url` is what the user sees and history stores.
pub struct Page {
    pub target: String,
    pub url: String,
    pub html: String,
    pub failed: bool,
}

pub struct Navigator {
    history: History,
    cwd: PathBuf,
}

impl Navigator {
    pub fn new(cwd: PathBuf) -> Self {
        Self {
            history: History::new(),
            cwd,
        }
    }

    /// Record the page the window opened with, which the caller already loaded.
    /// shortcut: a start target `parse_entry` rejects is not in history; Back then has nowhere to go.
    pub fn start(&mut self, target: &str) {
        if let Ok(url) = parse_entry(target, &self.cwd) {
            self.history.push(url);
        }
    }

    /// A navigator with no history and the same working directory, for a new tab.
    pub fn sibling(&self) -> Self {
        Self::new(self.cwd.clone())
    }

    pub fn current(&self) -> Option<&Url> {
        self.history.current()
    }

    /// Address-bar entry: a bad entry or failed load gives an error page and leaves history alone.
    pub fn enter(&mut self, input: &str) -> Page {
        match parse_entry(input, &self.cwd) {
            Err(e) => error_page(input.trim(), &e.into()),
            Ok(url) => {
                let page = load(&url);
                self.push_loaded(url, &page);
                page
            }
        }
    }

    /// Record where the body actually came from: after a redirect that is the final URL, both in
    /// history and (through `page.url`) in the title bar.
    fn push_loaded(&mut self, requested: Url, page: &Page) {
        if !page.failed {
            self.history
                .push(Url::parse(&page.url).unwrap_or(requested));
        }
    }

    /// A clicked link or GET form: already absolute, so it skips the typed-entry rules. Only
    /// http(s) and (from a file page) file load; any other scheme is refused with no request.
    pub fn go(&mut self, url: Url) -> Page {
        let from_file = self.current().is_some_and(|u| u.scheme() == "file");
        self.go_from(from_file, url)
    }

    /// A link opened in a new tab (middle or Ctrl click): the same rules as [`go`](Self::go), judged
    /// against the page the click came from, since the new tab has no history of its own yet.
    pub fn open_link(&self, url: Url) -> (Navigator, Page) {
        let from_file = self.current().is_some_and(|u| u.scheme() == "file");
        let mut nav = self.sibling();
        let page = nav.go_from(from_file, url);
        (nav, page)
    }

    fn go_from(&mut self, from_file: bool, url: Url) -> Page {
        let refusal = match url.scheme() {
            "http" | "https" => None,
            "file" if from_file => None,
            "file" => Some("a web page cannot open a local file".to_owned()),
            s => Some(format!("unsupported link scheme {s}")),
        };
        if let Some(msg) = refusal {
            return message_page(url.as_str(), &msg);
        }
        let page = load(&url);
        self.push_loaded(url, &page);
        page
    }

    /// `None` at the start of history. A failed load still moves, so Back from an error page works.
    pub fn back(&mut self) -> Option<Page> {
        self.history.back().map(load)
    }

    pub fn forward(&mut self) -> Option<Page> {
        self.history.forward().map(load)
    }

    pub fn reload(&self) -> Option<Page> {
        self.history.reload().map(load)
    }
}

fn load(url: &Url) -> Page {
    if url.scheme() == "file" {
        let target = match url.to_file_path() {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(()) => {
                let input = url.to_string();
                return error_page(url.as_str(), &LoadError::BadUrl { input });
            }
        };
        return match meow_net::load(&target) {
            Ok(loaded) => Page {
                html: meow_net::decode(&loaded.bytes, loaded.charset.as_deref()).0,
                url: url.to_string(),
                target,
                failed: false,
            },
            Err(e) => error_page(url.as_str(), &e.into()),
        };
    }
    match load_http(url) {
        Ok((final_url, html)) => Page {
            target: final_url.clone(),
            url: final_url,
            html,
            failed: false,
        },
        Err(e) => error_page(url.as_str(), &e),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The built-in page for a failed load; names the target and the reason.
pub fn error_page(target: &str, error: &LoadError) -> Page {
    message_page(target, &error.to_string())
}

fn message_page(target: &str, message: &str) -> Page {
    let html = format!(
        "<!doctype html><html><head><title>Cannot load page</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Cannot load this page</h1><p><b>{}</b></p><p>{}</p>\
         <p>Ctrl+L enter another address, Alt+Left back, F5 try again.</p></body></html>",
        escape(target),
        escape(message)
    );
    Page {
        target: target.to_owned(),
        url: target.to_owned(),
        html,
        failed: true,
    }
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
    /// Ctrl+B: show the generated bookmarks page.
    ShowBookmarks,
    /// Ctrl+H: show the generated history page.
    ShowHistory,
    Type(String),
    Backspace,
    SelectAll,
    Submit,
    Cancel,
    Back,
    Forward,
    Reload,
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    /// Ctrl+1..9, zero-based.
    GotoTab(usize),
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
            KeyCode::Escape => Cancel,
            KeyCode::Backspace | KeyCode::Delete => Backspace,
            KeyCode::KeyA if ctrl && !alt => SelectAll,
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
        KeyCode::KeyD if ctrl && !alt => Bookmark,
        KeyCode::KeyB if ctrl && !alt => ShowBookmarks,
        KeyCode::KeyH if ctrl && !alt => ShowHistory,
        KeyCode::KeyR if ctrl => Reload,
        KeyCode::KeyT if ctrl && !alt => NewTab,
        KeyCode::KeyW if ctrl && !alt => CloseTab,
        KeyCode::Tab if ctrl && !alt && shift => PrevTab,
        KeyCode::Tab if ctrl && !alt => NextTab,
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
        KeyCode::ArrowLeft if alt => Back,
        KeyCode::ArrowRight if alt => Forward,
        _ => Pass,
    }
}

/// The Ctrl+L address being typed. Seeded "all selected", as in other browsers: the first edit
/// replaces the whole text.
#[derive(Debug, PartialEq, Eq)]
pub struct UrlEntry {
    pub text: String,
    pub selected: bool,
}

impl UrlEntry {
    pub fn seed(text: String) -> Self {
        Self {
            text,
            selected: true,
        }
    }

    pub fn type_str(&mut self, t: &str) {
        if self.selected {
            self.text.clear();
            self.selected = false;
        }
        self.text.push_str(t);
    }

    pub fn backspace(&mut self) {
        if self.selected {
            self.text.clear();
            self.selected = false;
        } else {
            self.text.pop();
        }
    }

    pub fn select_all(&mut self) {
        self.selected = true;
    }

    pub fn title(&self) -> String {
        let hint = "(Enter loads, Esc cancels)";
        if self.selected {
            format!("Go to: [{}]  {hint}", self.text)
        } else {
            format!("Go to: {}_  {hint}", self.text)
        }
    }
}

/// One tab: its own history, and its document while it is not the one in the window (the active
/// tab's document lives in the `View`, so `doc` is `None` for it). `D` is `Box<dyn Document>` in
/// the shell and a stand-in in tests.
pub struct Tab<D> {
    pub nav: Navigator,
    pub doc: Option<D>,
    /// Page title, or the URL when it has none.
    pub label: String,
}

/// The tabs of the window (D24). Moving documents in and out of the view is the caller's `swap`.
pub struct Tabs<D> {
    tabs: Vec<Tab<D>>,
    active: usize,
}

impl<D> Tabs<D> {
    /// One tab whose document is already in the window.
    pub fn new(nav: Navigator, label: String) -> Self {
        Self {
            tabs: vec![Tab {
                nav,
                doc: None,
                label,
            }],
            active: 0,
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

    /// Append an inactive tab; returns its index.
    pub fn open(&mut self, nav: Navigator, doc: D, label: String) -> usize {
        self.tabs.push(Tab {
            nav,
            doc: Some(doc),
            label,
        });
        self.tabs.len() - 1
    }

    pub fn next(&self) -> usize {
        (self.active + 1) % self.tabs.len()
    }

    pub fn prev(&self) -> usize {
        (self.active + self.tabs.len() - 1) % self.tabs.len()
    }

    /// Make tab `i` active. `swap` puts the given document in the window and returns the one it
    /// replaced, which is kept for the tab being left. False (nothing done) for the active or an
    /// unknown tab.
    pub fn switch(&mut self, i: usize, swap: impl FnOnce(D) -> D) -> bool {
        if i == self.active || i >= self.tabs.len() {
            return false;
        }
        let Some(new) = self.tabs[i].doc.take() else {
            return false;
        };
        self.tabs[self.active].doc = Some(swap(new));
        self.active = i;
        true
    }

    /// Close the active tab; the neighbour that takes its place goes through `swap` (its result,
    /// the closed tab's document, is dropped). False when it was the last tab: nothing is done and
    /// the caller quits.
    pub fn close(&mut self, swap: impl FnOnce(D) -> D) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        self.tabs.remove(self.active);
        self.active = self.active.min(self.tabs.len() - 1);
        if let Some(new) = self.tabs[self.active].doc.take() {
            drop(swap(new));
        }
        true
    }

    /// `[2/3] <label> - meow`
    pub fn title(&self) -> String {
        format!(
            "[{}/{}] {} - meow",
            self.active + 1,
            self.tabs.len(),
            self.tab().label
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
