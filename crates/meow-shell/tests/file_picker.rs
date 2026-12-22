//! A file input has a picker (A file input asks the user for its files): a real click or keyboard
//! activation asks the chooser — the desktop portal in a window, a hook here — for files, honouring
//! `multiple` and `accept`, and the form sends each chosen file with its name and media type. A page
//! can never name a file itself, a script's click opens nothing, and the page sees `C:\fakepath\` and
//! the name, never the directory. With no portal, the shell asks for a path in the address field.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

mod common;

use blitz_dom::{BaseDocument, Document};
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::file_picker::{self, PickRequest, Picked};
use meow_shell::interact::LinkNav;
use meow_shell::page::PageDoc;

const DOC: &str = "https://upload.test/page";

fn page(html: &str) -> (PageDoc, LinkNav) {
    let mut doc = meow_shell::build_page(html, DOC, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    (doc, links)
}

fn node(doc: &BaseDocument, selector: &str) -> blitz_dom::NodeId {
    doc.query_selector(selector)
        .expect("selector")
        .unwrap_or_else(|| panic!("no {selector}"))
}

fn click(doc: &mut PageDoc, selector: &str) {
    let id = node(doc, selector);
    let event = doc
        .get_node(id)
        .expect("node")
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

fn text(doc: &PageDoc, selector: &str) -> String {
    doc.get_node(node(doc, selector))
        .expect("node")
        .text_content()
}

/// Files in a fresh folder of their own under the build's temp root, kept for the test's life.
struct Files {
    dir: common::TmpDir,
}

impl Files {
    fn new(tag: &str) -> Self {
        Files {
            dir: common::TmpDir::new(&format!("picker-{tag}")),
        }
    }
    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

/// Installs a chooser that answers `answer` and records every request it was asked.
fn chooser(answer: Picked) -> Rc<RefCell<Vec<PickRequest>>> {
    let asked: Rc<RefCell<Vec<PickRequest>>> = Rc::default();
    let log = Rc::clone(&asked);
    file_picker::set_chooser(Some(Box::new(move |request: &PickRequest| {
        log.borrow_mut().push(request.clone());
        answer.clone()
    })));
    asked
}

/// Submits the form `#f` by script and returns the multipart body it queued.
fn submitted_body(doc: &mut PageDoc, links: &LinkNav) -> String {
    doc.tick(Instant::now() + Duration::from_secs(1));
    let request = links
        .take_last_for(doc.id())
        .expect("the submit queued no navigation");
    let (_, body) = request.post.expect("a multipart POST");
    String::from_utf8_lossy(&body).into_owned()
}

const FORM: &str = "<!doctype html><form id=f action=/up method=post enctype=multipart/form-data>\
    <input id=pick type=file name=doc ATTRS></form><p id=log></p><button id=go \
    onclick=\"document.getElementById('f').requestSubmit()\">go</button>";

fn form(attrs: &str) -> String {
    FORM.replace("ATTRS", attrs)
}

#[test]
fn a_click_asks_for_files_and_the_form_sends_them_with_their_type() {
    let files = Files::new("one");
    let photo = files.put("photo.png", b"\x89PNG-bytes");
    let asked = chooser(Picked::Files(vec![photo]));
    let (mut doc, links) = page(&form("accept=\".png,image/jpeg\""));
    click(&mut doc, "#pick");
    {
        let asked = asked.borrow();
        assert_eq!(asked.len(), 1, "the chooser was asked once");
        assert!(!asked[0].multiple);
        let mut extensions = asked[0].extensions.clone();
        extensions.sort();
        assert_eq!(extensions, ["jpeg", "jpg", "png"]);
    }
    click(&mut doc, "#go");
    let body = submitted_body(&mut doc, &links);
    assert!(
        body.contains(
            "name=\"doc\"; filename=\"photo.png\"\r\nContent-Type: image/png\r\n\r\n\u{FFFD}PNG-bytes"
        ),
        "{body}"
    );
    assert!(
        !body.contains(&files.dir.path().display().to_string()),
        "{body}"
    );
}

#[test]
fn multiple_sends_every_file_and_a_single_input_only_the_first() {
    let files = Files::new("many");
    let a = files.put("a.txt", b"alpha");
    let b = files.put("b.txt", b"beta");
    for (attrs, want_b) in [("multiple", true), ("", false)] {
        let asked = chooser(Picked::Files(vec![a.clone(), b.clone()]));
        let (mut doc, links) = page(&form(attrs));
        click(&mut doc, "#pick");
        assert_eq!(asked.borrow()[0].multiple, want_b, "{attrs}");
        click(&mut doc, "#go");
        let body = submitted_body(&mut doc, &links);
        assert!(
            body.contains("filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\nalpha"),
            "{body}"
        );
        assert_eq!(
            body.contains("filename=\"b.txt\""),
            want_b,
            "{attrs}: {body}"
        );
    }
}

#[test]
fn a_script_can_neither_open_the_picker_nor_name_a_file() {
    let asked = chooser(Picked::Files(vec![PathBuf::from("/etc/hostname")]));
    let (mut doc, links) = page(&format!(
        "{}<label id=lab for=pick>choose</label><script>\
         var i = document.getElementById('pick');\
         i.setAttribute('value', '/etc/hostname');\
         try {{ i.value = '/etc/hostname'; }} catch (e) {{}}\
         setTimeout(function () {{ i.click(); document.getElementById('lab').click(); }}, 0);\
         </script>",
        form("")
    ));
    doc.tick(Instant::now() + Duration::from_secs(1));
    assert!(
        asked.borrow().is_empty(),
        "a script's click opened the picker"
    );
    click(&mut doc, "#go");
    let body = submitted_body(&mut doc, &links);
    assert!(body.contains("name=\"doc\"; filename=\"\""), "{body}");
    assert!(!body.contains("hostname"), "{body}");
}

#[test]
fn the_page_sees_the_fake_path_and_input_and_change_fire() {
    let files = Files::new("seen");
    let report = files.put("report.pdf", b"%PDF");
    chooser(Picked::Files(vec![report]));
    let (mut doc, _) = page(&format!(
        "{}<script>var i = document.getElementById('pick'), log = document.getElementById('log');\
         i.addEventListener('input', function () {{ log.textContent += 'input;'; }});\
         i.addEventListener('change', function () {{ log.textContent += 'change:' + i.value + ';'; }});\
         </script>",
        form("")
    ));
    click(&mut doc, "#pick");
    assert_eq!(text(&doc, "#log"), "input;change:C:\\fakepath\\report.pdf;");
}

#[test]
fn a_cancelled_pick_keeps_the_last_choice() {
    let files = Files::new("keep");
    let first = files.put("first.txt", b"one");
    chooser(Picked::Files(vec![first]));
    let (mut doc, links) = page(&form(""));
    click(&mut doc, "#pick");
    chooser(Picked::Cancelled);
    click(&mut doc, "#pick");
    click(&mut doc, "#go");
    let body = submitted_body(&mut doc, &links);
    assert!(body.contains("filename=\"first.txt\""), "{body}");
}

/// `form.reset()` and `input.value = ""` clear a file input's files, as a browser's do: the value
/// the page shows is cleared, and the form stops sending the file the user picked for it.
#[test]
fn clearing_the_input_drops_the_files_it_would_send() {
    let files = Files::new("clear");
    for clear in [
        "document.getElementById('f').reset()",
        "document.getElementById('pick').value = ''",
    ] {
        let photo = files.put("photo.png", b"\x89PNG");
        let _asked = chooser(Picked::Files(vec![photo]));
        let html = format!(
            "<!doctype html><form id=f action=/up method=post enctype=multipart/form-data>\
             <input id=pick type=file name=doc></form>\
             <button id=clear onclick=\"{clear}\">clear</button>\
             <button id=go onclick=\"document.getElementById('f').requestSubmit()\">go</button>"
        );
        let (mut doc, links) = page(&html);
        click(&mut doc, "#pick");
        click(&mut doc, "#clear");
        click(&mut doc, "#go");
        let body = submitted_body(&mut doc, &links);
        assert!(!body.contains("filename=\"photo.png\""), "{clear}: {body}");
        assert!(body.contains("filename=\"\""), "{clear}: {body}");
    }
}

#[test]
fn with_no_portal_the_shell_asks_for_a_path_and_attaches_it() {
    let files = Files::new("prompt");
    let notes = files.put("notes.txt", b"typed in");
    chooser(Picked::NoPicker);
    let (mut doc, links) = page(&form(""));
    click(&mut doc, "#pick");
    let prompt = doc.take_file_prompt().expect("the shell asks for a path");
    assert!(!prompt.multiple);
    assert!(doc.take_file_prompt().is_none(), "asked once");
    // A folder or a missing path is refused and leaves the field as it was.
    assert!(!doc.attach_files(prompt.input, &[files.dir.path().to_path_buf()]));
    assert!(!doc.attach_files(prompt.input, &[files.dir.path().join("missing.txt")]));
    let told = file_picker::take_notice().expect("the window is told why");
    assert!(told.ends_with("missing.txt cannot be read"), "{told}");
    let big = files.put("big.bin", b"");
    let size = file_picker::MAX_CHOSEN_BYTES + 1;
    std::fs::File::create(&big).unwrap().set_len(size).unwrap();
    assert!(!doc.attach_files(prompt.input, &[big]));
    let told = file_picker::take_notice().expect("the window is told why");
    assert_eq!(
        told,
        "Left out: big.bin does not fit in the 64 MiB of files a form can carry"
    );
    assert!(doc.attach_files(prompt.input, &[notes]));
    click(&mut doc, "#go");
    let body = submitted_body(&mut doc, &links);
    assert!(
        body.contains("filename=\"notes.txt\"\r\nContent-Type: text/plain\r\n\r\ntyped in"),
        "{body}"
    );
}

#[test]
fn accept_becomes_a_filter_of_extensions() {
    let cases: [(&str, &[&str]); 5] = [
        ("", &[]),
        (".PDF, .Txt", &["pdf", "txt"]),
        ("image/png", &["png"]),
        (
            "image/*",
            &["avif", "bmp", "gif", "jpeg", "jpg", "png", "svg", "webp"],
        ),
        ("application/x-unknown", &[]),
    ];
    for (accept, want) in cases {
        let mut got = file_picker::accept_extensions(accept);
        got.sort();
        assert_eq!(got, want, "{accept}");
    }
}
