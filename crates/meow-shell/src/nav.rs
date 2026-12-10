//! The window-free half of navigation: what a typed entry, back, forward and reload load, and what
//! the window shows when a load fails. `main.rs` only maps keys to these calls and swaps documents.

use std::path::PathBuf;

use meow_nav::{History, LoadError, Url, parse_entry};
use winit::keyboard::KeyCode;

/// A page ready for `build_document`: `target` is what `meow_net::load` was given (a path for
/// `file://`, the URL otherwise), `url` is what the user sees and history stores.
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

    pub fn current(&self) -> Option<&Url> {
        self.history.current()
    }

    /// Address-bar entry: a bad entry or failed load gives an error page and leaves history alone.
    pub fn enter(&mut self, input: &str) -> Page {
        match parse_entry(input, &self.cwd) {
            Err(e) => error_page(input.trim(), &e.into()),
            Ok(url) => {
                let page = load(&url);
                if !page.failed {
                    self.history.push(url);
                }
                page
            }
        }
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
    let target = if url.scheme() == "file" {
        match url.to_file_path() {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(()) => {
                let input = url.to_string();
                return error_page(url.as_str(), &LoadError::BadUrl { input });
            }
        }
    } else {
        url.to_string()
    };
    match meow_net::load(&target) {
        Ok(loaded) => Page {
            html: meow_net::decode(&loaded.bytes, loaded.charset.as_deref()).0,
            url: url.to_string(),
            target,
            failed: false,
        },
        Err(e) => error_page(url.as_str(), &e.into()),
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
    let html = format!(
        "<!doctype html><html><head><title>Cannot load page</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Cannot load this page</h1><p><b>{}</b></p><p>{}</p>\
         <p>Ctrl+L enter another address, Alt+Left back, F5 try again.</p></body></html>",
        escape(target),
        escape(&error.to_string())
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
    Type(String),
    Backspace,
    SelectAll,
    Submit,
    Cancel,
    Back,
    Forward,
    Reload,
}

pub fn key_action(
    editing: bool,
    ctrl: bool,
    alt: bool,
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
        KeyCode::KeyR if ctrl => Reload,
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
