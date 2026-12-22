//! The file picker behind `<input type=file>` (A file input asks the user for its files).
//!
//! A real click or keyboard activation on a file input, or on a `<label>` bound to one, asks the
//! chooser for files: in a window that is the desktop's file chooser, reached through blitz-shell's
//! `open_file_dialog` (rfd's xdg-desktop-portal `FileChooser` over D-Bus, with zenity as its own
//! fallback). When neither can answer, the shell asks for a path in the address field instead
//! ([`Picked::NoPicker`]). Tests install their own chooser with [`set_chooser`].
//!
//! The page never names a file: the files an input sends are the ones the user chose, kept by the
//! shell ([`crate::interact::set_chosen_files`]), never read from the page's `value`.

use std::cell::RefCell;
use std::io::Read;
use std::path::{Path, PathBuf};

use blitz_traits::shell::{FileDialogFilter, ShellProvider};

/// Files one input may hold: a chooser that answers more is cut to the first ones.
pub const MAX_CHOSEN_FILES: usize = 64;

/// The bytes one input's files may add up to, checked when they are chosen: the form reads each
/// file whole into its body.
pub const MAX_CHOSEN_BYTES: u64 = 64 << 20;

/// What the input asks the chooser for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickRequest {
    /// The input has `multiple`: more than one file may be chosen.
    pub multiple: bool,
    /// The extensions its `accept` stands for, lowercase and without the dot; empty for any file.
    pub extensions: Vec<String>,
}

/// What the chooser answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    /// The files the user chose.
    Files(Vec<PathBuf>),
    /// The user closed the chooser: the input keeps what it had.
    Cancelled,
    /// No chooser can answer here: the shell asks for a path in the address field.
    NoPicker,
}

type Chooser = Box<dyn Fn(&PickRequest) -> Picked>;

thread_local! {
    /// A chooser installed in place of the desktop's, for tests; `None` uses the desktop's.
    static CHOOSER: RefCell<Option<Chooser>> = const { RefCell::new(None) };
    /// What the window has yet to tell the user about a file that was not taken or a form not sent.
    static NOTICE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Leave `message` for the window to show, and print it for a terminal user.
pub(crate) fn notify(message: String) {
    eprintln!("meow-shell: {message}");
    NOTICE.set(Some(message));
}

/// The message waiting to be shown, once.
pub fn take_notice() -> Option<String> {
    NOTICE.take()
}

/// Answer this thread's file inputs with `chooser` instead of the desktop's; `None` goes back to it.
pub fn set_chooser(chooser: Option<Chooser>) {
    CHOOSER.with(|slot| *slot.borrow_mut() = chooser);
}

/// Ask for files: the installed chooser when there is one, otherwise the desktop's through `shell`.
pub fn choose(shell: &dyn ShellProvider, request: &PickRequest) -> Picked {
    let installed = CHOOSER.with(|slot| slot.borrow().as_ref().map(|chooser| chooser(request)));
    if let Some(picked) = installed {
        return picked;
    }
    if !desktop_chooser_available() {
        return Picked::NoPicker;
    }
    let filter = (!request.extensions.is_empty()).then(|| FileDialogFilter {
        name: "Accepted files".to_owned(),
        extensions: request.extensions.clone(),
    });
    let files = shell.open_file_dialog(request.multiple, filter);
    if files.is_empty() {
        Picked::Cancelled
    } else {
        Picked::Files(files)
    }
}

/// Whether the desktop can show a chooser: rfd asks the xdg-desktop-portal over the session bus and
/// falls back to zenity, and with neither it answers nothing at once, which reads the same as a
/// cancel. So the shell checks first: a session bus with the portal's service installed, or zenity
/// on `PATH`.
fn desktop_chooser_available() -> bool {
    let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|a| !a.is_empty());
    let portal = bus
        && data_dirs().iter().any(|dir| {
            dir.join("dbus-1/services/org.freedesktop.portal.Desktop.service")
                .is_file()
        });
    portal || on_path("zenity")
}

/// `XDG_DATA_DIRS`, or its default, where D-Bus looks for session service files.
fn data_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    dirs.split(':')
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// The extensions an `accept` attribute stands for, lowercase and without the dot: `.pdf` is `pdf`,
/// a media type is its usual extensions, and `image/*`, `audio/*` and `video/*` are the common ones of
/// each. A token this table does not know adds nothing; an `accept` that adds nothing is any file.
pub fn accept_extensions(accept: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for token in accept.split(',').map(|t| t.trim().to_ascii_lowercase()) {
        let found: Vec<&str> = if let Some(ext) = token.strip_prefix('.') {
            if ext.is_empty() || ext.contains(['/', '.', '*']) {
                Vec::new()
            } else {
                out.push(ext.to_owned());
                continue;
            }
        } else {
            match token.as_str() {
                "image/*" => vec!["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"],
                "audio/*" => vec!["mp3", "ogg", "oga", "wav", "flac", "m4a", "opus"],
                "video/*" => vec!["mp4", "webm", "ogv", "mov", "mkv"],
                other => TYPES
                    .iter()
                    .filter(|(_, media)| *media == other)
                    .map(|(ext, _)| *ext)
                    .collect(),
            }
        };
        out.extend(found.into_iter().map(str::to_owned));
    }
    out.sort();
    out.dedup();
    out
}

/// The media type a chosen file is sent as, from its extension; `application/octet-stream`, the
/// HTML standard's default for a file, when the table does not know it.
pub fn media_type_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    TYPES
        .iter()
        .find(|(known, _)| *known == ext)
        .map_or("application/octet-stream", |(_, media)| media)
}

/// Extensions and the media types they are sent as.
const TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("bmp", "image/bmp"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("json", "application/json"),
    ("xml", "application/xml"),
    ("txt", "text/plain"),
    ("csv", "text/csv"),
    ("html", "text/html"),
    ("htm", "text/html"),
    ("css", "text/css"),
    ("js", "text/javascript"),
    ("md", "text/markdown"),
    ("mp3", "audio/mpeg"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("wav", "audio/wav"),
    ("flac", "audio/flac"),
    ("m4a", "audio/mp4"),
    ("opus", "audio/opus"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("ogv", "video/ogg"),
    ("mov", "video/quicktime"),
    ("mkv", "video/x-matroska"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
];

/// The files of `paths` an input may take: regular files only, at most [`MAX_CHOSEN_FILES`] (one
/// without `multiple`), within [`MAX_CHOSEN_BYTES`] together. `None` when none is left, so the input
/// keeps what it had.
pub fn usable(paths: &[PathBuf], multiple: bool) -> Option<Vec<PathBuf>> {
    let most = if multiple { MAX_CHOSEN_FILES } else { 1 };
    let mut total = 0u64;
    let mut out = Vec::new();
    for path in paths {
        if out.len() == most {
            break;
        }
        let Ok(meta) = std::fs::metadata(path) else {
            notify(format!("{} cannot be read", path.display()));
            continue;
        };
        if !meta.is_file() {
            notify(format!("{} is not a file", path.display()));
            continue;
        }
        total = total.saturating_add(meta.len());
        if total > MAX_CHOSEN_BYTES {
            notify(format!("Left out: {}", too_big(path)));
            break;
        }
        out.push(path.clone());
    }
    (!out.is_empty()).then_some(out)
}

/// The bytes of one chosen file, read with a cap: a file that has grown past what the form may still
/// send — or a path swapped for an endless device after the pick — is not read whole into the form
/// body. `left` is what the form's own cap still has room for, so files chosen together cannot add up
/// past it. The error says why the form cannot be sent.
pub fn chosen_bytes(path: &Path, left: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(left + 1).read_to_end(&mut bytes))
        .map_err(|_| format!("{} cannot be read", name(path)))?;
    if bytes.len() as u64 > left {
        return Err(too_big(path));
    }
    Ok(bytes)
}

fn too_big(path: &Path) -> String {
    format!(
        "{} does not fit in the {} MiB of files a form can carry",
        name(path),
        MAX_CHOSEN_BYTES >> 20
    )
}

/// A file's name without its directory, as it is sent and shown.
pub(crate) fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What the page reads as the input's `value` once files are chosen: the first file's name behind
/// `C:\fakepath\`, the string every browser reports, never the directory it came from.
pub fn fake_path(path: &Path) -> String {
    format!("C:\\fakepath\\{}", name(path))
}
