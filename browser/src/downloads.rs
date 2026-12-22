//! Files from the web: what is one, where it is saved, and the row under the tabs that shows them. Ours, not servoshell's.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
use egui::{Panel, ScrollArea, Ui};
use headers::HeaderMap;
use mime_guess::{Mime, mime};
use net::download::{DOWNLOADS, Download, Downloads};
use net::fetch::methods::Data;
use net_traits::NetworkError;
use net_traits::fetch::headers::extract_mime_type_as_mime;
use net_traits::mime_classifier::{MediaType, MimeClassifier};
use net_traits::request::{Destination, Initiator, RequestMode};
use servo::protocol_handler::{Request, Response};
use servo::{EventLoopWaker, WebViewId};
use tokio::sync::mpsc::Receiver;

use crate::desktop::gui::truncate_with_ellipsis;

/// A page that sends files in a loop gets this many connections and threads, and no more.
const MOST_ASKING: usize = 10;
const MOST_SHOWN: usize = 20;
/// How many files a site may send by itself after as many clicks.
const MOST_CLICKS: usize = 3;
/// How long after a click its file may still come without a question.
const CLICK_COUNTS: Duration = Duration::from_secs(30);
/// How long the row says that a file is still on its way when the user closes the browser. Closing again in that time does it.
const CLOSING: Duration = Duration::from_secs(10);

struct File {
    id: u64,
    name: String,
    site: String,
    got: u64,
    of: Option<u64>,
    state: State,
    stop: Box<dyn Fn() + Send>,
}

enum State {
    /// Nobody clicked for it. The site waits with it until the user says yes.
    Asks,
    Runs,
    Saved(PathBuf),
    Failed(String),
}

static FILES: Mutex<Vec<File>> = Mutex::new(Vec::new());
static ANSWERED: Condvar = Condvar::new();
static NEWS: Mutex<Option<Vec<WebViewId>>> = Mutex::new(None);
static CLICKS: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
static CLOSED: Mutex<Option<Instant>> = Mutex::new(None);

fn files() -> MutexGuard<'static, Vec<File>> {
    FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From now on files are saved in `folder`. Without this call the engine shows its page "Unknown content type".
pub fn init(folder: Option<PathBuf>, waker: Box<dyn EventLoopWaker>) {
    if let Some(folder) = &folder {
        remove_left_over(folder);
    }
    let start = Box::new(move |download| begin(download, folder.clone(), waker.clone_box()));
    let _ = DOWNLOADS.set(Downloads { is_file, start });
}

/// The user clicked, or pressed Enter: the next file is one they asked for.
pub fn clicked() {
    let mut clicks = clicks();
    if clicks.len() == MOST_CLICKS {
        clicks.remove(0);
    }
    clicks.push(Instant::now());
}

fn clicks() -> MutexGuard<'static, Vec<Instant>> {
    CLICKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the user clicked for the file that comes now. A click is good for one.
fn asked_for() -> bool {
    let mut clicks = clicks();
    clicks.retain(|at| at.elapsed() < CLICK_COUNTS);
    (!clicks.is_empty()).then(|| clicks.remove(0)).is_some()
}

fn asks_about_closing(files: &[File]) -> bool {
    let closed = *CLOSED.lock().unwrap_or_else(PoisonError::into_inner);
    closed.is_some_and(|at| at.elapsed() < CLOSING)
        && files.iter().any(|file| matches!(file.state, State::Runs))
}

/// The user closes the browser. `false` when that would cut off a file and the row did not say so yet.
pub(crate) fn may_close() -> bool {
    let files = files();
    if asks_about_closing(&files) || !files.iter().any(|file| matches!(file.state, State::Runs)) {
        return true;
    }
    *CLOSED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    false
}

/// `None` when the row has nothing new to show since the last call. With the tabs that asked for a file since then.
pub(crate) fn news() -> Option<Vec<WebViewId>> {
    NEWS.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// What a browser that was killed left behind: `save_stream` writes under such a name until a file is whole.
fn remove_left_over(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let process = name
            .to_str()
            .and_then(|name| name.strip_prefix(".meow-")?.strip_suffix(".part"))
            .and_then(|name| name.split_once('-')?.0.parse::<u32>().ok());
        if process.is_some_and(|id| !Path::new("/proc").join(id.to_string()).exists()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    let value = headers.get(name)?; // names of files come in plain UTF-8 too, which `to_str` refuses
    Some(String::from_utf8_lossy(value.as_bytes()).into_owned())
}

/// Whatever a download link leads to. In a tab, what the engine has no way to show, by its own list. In a frame, only what the site calls a file: a page with a
/// document inside it is not to save that by itself.
fn is_file(request: &Request, response: &Response) -> bool {
    let disposition = header(&response.headers, "content-disposition");
    let attachment = meow_nav::download::should_download(None, disposition.as_deref());
    let shown = extract_mime_type_as_mime(&response.headers).is_none_or(|kind| {
        // Without `; charset=`: the list knows plain text only without it.
        let bare = kind.essence_str().parse().unwrap_or(kind);
        !matches!(
            MimeClassifier::get_media_type(&bare),
            None | Some(MediaType::Font)
        )
    });
    request.mode == RequestMode::Navigate
        && response.status.in_range(200..=203)
        && match request.destination {
            Destination::Document => {
                request.initiator == Initiator::Download || attachment || !shown
            },
            Destination::Frame | Destination::IFrame => attachment,
            _ => false,
        }
}

/// For a file that came without a name, as a PDF that a page made and opened.
fn ending(kind: &Mime) -> Option<&'static str> {
    if *kind == mime::APPLICATION_OCTET_STREAM {
        return None;
    }
    let known = mime_guess::get_mime_extensions(kind)?;
    let usual = |ending: &&&str| kind.subtype() == **ending || **ending == "txt";
    known.iter().find(usual).or(known.first()).copied()
}

fn begin(download: Download, folder: Option<PathBuf>, waker: Box<dyn EventLoopWaker>) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let Download {
        tab,
        url,
        headers,
        body,
        stop,
    } = download;
    // Of the page, for a file it made itself. A `data:` address does not tell.
    let host = url.origin().host().map(ToString::to_string);
    let site = host.unwrap_or_else(|| "A page".to_owned());
    let clicked = asked_for();
    let mut files = files();
    let asking = files
        .iter()
        .filter(|file| matches!(file.state, State::Asks));
    if !clicked && asking.count() >= MOST_ASKING {
        log::warn!("not saved, too many files that nobody asked for: {site}");
        return;
    }
    let finished = |file: &File| matches!(file.state, State::Saved(_) | State::Failed(_));
    if files.len() >= MOST_SHOWN
        && let Some(oldest) = files.iter().position(finished)
    {
        files.remove(oldest);
    }
    let id = NEXT.fetch_add(1, Relaxed);
    let disposition = header(&headers, "content-disposition");
    let mut name = meow_nav::download::file_name(disposition.as_deref(), url.as_url());
    let named = disposition.is_some_and(|value| value.contains("filename"));
    if !named
        && !name.contains('.')
        && let Some(ending) = extract_mime_type_as_mime(&headers)
            .as_ref()
            .and_then(ending)
    {
        name = format!("{name}.{ending}");
    }
    let packed = headers.contains_key("content-encoding"); // then the length is not the file's
    let length = header(&headers, "content-length").filter(|_| !packed);
    files.push(File {
        id,
        name: name.clone(),
        site,
        got: 0,
        of: length.and_then(|length| length.parse().ok()),
        state: if clicked { State::Runs } else { State::Asks },
        stop,
    });
    drop(files);
    let tell = move |tab: Option<WebViewId>| {
        let mut news = NEWS.lock().unwrap_or_else(PoisonError::into_inner);
        news.get_or_insert_default().extend(tab);
        drop(news);
        waker.wake();
    };
    tell(tab);
    thread::spawn(move || {
        let state = match save(id, folder.as_deref(), &name, body, &|| tell(None)) {
            Ok(path) => State::Saved(path),
            Err(why) => State::Failed(why),
        };
        if let Some(file) = self::files().iter_mut().find(|file| file.id == id) {
            file.state = state;
        }
        tell(None);
    });
}

fn save(
    id: u64,
    folder: Option<&Path>,
    name: &str,
    mut body: Receiver<Data>,
    tell: &dyn Fn(),
) -> Result<PathBuf, String> {
    let folder = folder.ok_or("there is no folder for downloads")?;
    let asks = |files: &mut Vec<File>| {
        let file = files.iter().find(|file| file.id == id);
        file.is_some_and(|file| matches!(file.state, State::Asks))
    };
    drop(ANSWERED.wait_while(files(), asks));
    let mut told = Instant::now();
    meow_nav::download::save_stream(folder, name, |file| {
        loop {
            let part = body.blocking_recv();
            if let Some(Data::Payload(bytes)) = &part {
                file.write_all(bytes).map_err(|error| error.to_string())?;
            }
            // The user's X takes it off the list.
            let mut files = files();
            let Some(shown) = files.iter_mut().find(|file| file.id == id) else {
                return Err("stopped".to_owned());
            };
            match part {
                Some(Data::Payload(bytes)) => shown.got += bytes.len() as u64,
                Some(Data::Done) => return Ok(()),
                Some(Data::Error(NetworkError::ResourceLoadError(why))) => return Err(why),
                _ => return Err("the connection broke off".to_owned()),
            }
            drop(files);
            if told.elapsed() > Duration::from_millis(250) {
                told = Instant::now();
                tell();
            }
        }
    })
    .map_err(|error| error.to_string())
}

/// Draws the row, when there is something in it, and gives its lower edge.
pub(crate) fn show(ui: &mut Ui) -> Option<f32> {
    let mut files = files();
    if files.is_empty() {
        return None;
    }
    let mut closed = None;
    let row = Panel::top("downloads").show_inside(ui, |ui| {
        // Its bar would lie over the buttons.
        let area = ScrollArea::horizontal().scroll_bar_visibility(AlwaysHidden);
        area.show(ui, |ui| {
            ui.horizontal(|ui| {
                if asks_about_closing(&files) {
                    ui.strong("A file is still on its way. Close again to stop it.");
                    ui.separator();
                }
                for (index, file) in files.iter_mut().enumerate().rev() {
                    ui.strong(truncate_with_ellipsis(&file.name, 40))
                        .on_hover_text(&file.name);
                    let mut close = "Take it off this row";
                    match &file.state {
                        State::Asks => {
                            ui.label(format!("{} sends this file by itself.", file.site));
                            if ui.button("Save").clicked() {
                                file.state = State::Runs;
                                ANSWERED.notify_all();
                            }
                            close = "Do not save it";
                        },
                        State::Runs => {
                            ui.label(progress(file.got, file.of));
                            close = "Stop";
                        },
                        State::Saved(path) => {
                            ui.label("saved");
                            if ui.button("Show in folder").clicked()
                                && let Some(folder) = path.parent()
                            {
                                let mut open = Command::new("xdg-open");
                                open.arg(folder);
                                thread::spawn(move || open.status());
                            }
                        },
                        State::Failed(why) => {
                            ui.label(format!("not saved: {why}"));
                        },
                    }
                    if ui.button("X").on_hover_text(close).clicked() {
                        closed = Some(index);
                    }
                    ui.separator();
                }
            });
        });
    });
    // A click here is not for the page. It let the next file through, so a page got one saved for each that was refused.
    let row_clicked = ui.input(|input| {
        let at = input.pointer.interact_pos();
        input.pointer.any_pressed() && at.is_some_and(|at| row.response.rect.contains(at))
    });
    if row_clicked {
        clicks().clear();
    }
    if let Some(index) = closed {
        (files.remove(index).stop)();
        ANSWERED.notify_all();
    }
    Some(row.response.rect.max.y)
}

fn progress(got: u64, of: Option<u64>) -> String {
    let mb = |bytes: u64| bytes as f64 / 1e6;
    match of {
        Some(of) => format!("{:.1} of {:.1} MB", mb(got), mb(of)),
        None => format!("{:.1} MB", mb(got)),
    }
}

#[test]
fn closing_waits_once_for_a_file_on_its_way() {
    assert!(may_close());
    files().push(File {
        id: 0,
        name: String::new(),
        site: String::new(),
        got: 0,
        of: None,
        state: State::Runs,
        stop: Box::new(|| ()),
    });
    assert!(!may_close());
    assert!(may_close());
    files()[0].state = State::Asks; // nothing of it is on the disk
    *CLOSED.lock().unwrap() = None;
    assert!(may_close());

    // Clicks for files: each is good for one, not for ever, and one on the row is for none.
    clicked();
    assert!(asked_for() && !asked_for());
    clicks().extend(Instant::now().checked_sub(CLICK_COUNTS));
    assert!(!asked_for());
    let click_at = |at: egui::Pos2| {
        clicked();
        let press = egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 600.0),
            )),
            events: vec![egui::Event::PointerMoved(at), press],
            ..Default::default()
        };
        let _ = egui::Context::default().run_ui(input, |ui| {
            show(ui);
        });
        asked_for()
    };
    assert!(click_at(egui::pos2(20.0, 500.0)), "a click on the page");
    assert!(!click_at(egui::pos2(20.0, 8.0)), "a click on the row");
}

#[test]
fn only_a_dead_browsers_unfinished_files_are_removed() {
    let folder = std::env::temp_dir().join(format!("meowrust-left-over-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let running = format!(".meow-{}-0.part", std::process::id());
    let all = [
        ".meow-4294967295-0.part",
        &running,
        ".meow-x-0.part",
        "a.part",
    ];
    for name in all {
        fs::write(folder.join(name), "").unwrap();
    }
    remove_left_over(&folder);
    let left = all.map(|name| folder.join(name).exists());
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(left, [false, true, true, true]);
}
