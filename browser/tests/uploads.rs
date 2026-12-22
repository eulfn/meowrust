//! `<input type=file>`, tried on the engine itself: what the page and the site get of the files the user chose, and of the
//! pieces a page cuts out of them.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
use servo::{
    DevicePoint, EmbedderControl, EventLoopWaker, InputEvent, JSValue, LoadStatus, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, RenderingContext, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;

struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

/// The user in front of the file chooser: `None` presses "cancel".
#[derive(Default)]
struct User(RefCell<Option<Vec<PathBuf>>>);

impl WebViewDelegate for User {
    fn show_embedder_control(&self, _: WebView, control: EmbedderControl) {
        if let EmbedderControl::FilePicker(mut picker) = control {
            match &*self.0.borrow() {
                Some(files) => {
                    picker.select(files);
                    picker.submit();
                },
                None => picker.dismiss(),
            }
        }
    }
}

/// Writes down every event with the number of files, and whether the row beside the button got wider for a long name.
/// Its handler also makes the input new, which is how pages forget a choice.
const PAGE: &str = "<!doctype html><body style='margin:0'><input type=file><script>
    const input = document.querySelector('input'), said = [], empty = input.offsetWidth;
    const say = what => said.push(`${what} ${input.files.length} ${input.offsetWidth > empty ? 'named' : 'empty'}`);
    input.oncancel = () => say('cancel');
    input.onchange = async () => {
        say('change');
        window.chosen = input.files[0];
        const text = await chosen.text();
        input.type = 'text';
        input.type = 'file';
        say(text.length);
    };
</script>";

/// Cuts pieces out of `whole`, which is 0123456789 ten thousand times: sizes, texts, and what their addresses give. A long
/// piece is read in every way there is, each time a new one.
const PIECES: &str = "let pieces = '';
    const cut = async whole => {
        const told = [], piece = whole.slice(2, 8, 'text/css'), address = URL.createObjectURL(piece);
        const ask = async (address, range) => {
            const got = await fetch(address, range ? { headers: { Range: `bytes=${range}` } } : {}).catch(() => null);
            const head = name => got.headers.get(`Content-${name}`);
            told.push(got ? `${got.status} ${head('Range')} ${head('Length')} ${await got.text()}` : 'nothing');
        };
        told.push(`${piece.size} ${await piece.text()} ${piece.size}`);
        for (const range of ['', '0-', '1-2', '-2', '4-99']) await ask(address, range);
        const inner = piece.slice(1, 4);
        told.push(`${inner.size} ${await inner.text()} ${inner.size}`);
        await ask(URL.createObjectURL(inner), '1-');
        told.push(await fetch(address).then(got => got.headers.get('Content-Type'), () => 'nothing'));
        URL.revokeObjectURL(address);
        await ask(address, '');

        const long = () => whole.slice(40003, 90001), text = '0123456789'.repeat(10000).slice(40003, 90001);
        const read = async (name, got, wanted = text) => {
            const it = await got;
            if (it !== wanted) told.push(`${name}: ${it.length} letters from ${it.slice(0, 5)}`);
        };
        await read('text', long().text());
        await read('buffer', long().arrayBuffer().then(bytes => new TextDecoder().decode(bytes)));
        await read('stream', new Response(long().stream()).text());
        await read('body', new Response(long()).text());
        await read('address', fetch(URL.createObjectURL(long())).then(got => got.text()));
        const send = (body, to = '/') => fetch(to, { method: 'POST', body }).then(got => got.text());
        await read('sent', send(long()));
        await read('all of it sent', send(whole), '0123456789'.repeat(10000));
        await read('sent on', send(long(), '/moved'));
        await read('all of it sent on', send(whole, '/moved/twice'), '0123456789'.repeat(10000));
        await read('sent the old way', new Promise(done => {
            const request = new XMLHttpRequest();
            request.onloadend = () => done(request.responseText);
            request.open('POST', '/');
            request.send(long());
        }));
        const range = { headers: { Range: 'bytes=5-40004' } };
        await read('range', fetch(URL.createObjectURL(long()), range).then(got => got.text()), text.slice(5, 40005));
        const known = long();
        await known.text();
        await read('piece of one that was read', known.slice(5, 40005).text(), text.slice(5, 40005));
        return told.join('\\n');
    };
";

/// Has the page with the button in a frame, and sends the file chosen there itself. `/late` answers while the script is busy,
/// and the frame stops before the script can read the file again.
const AROUND: &str = "<!doctype html><body style='margin:0'>
    <iframe src='/' width=800 height=200 style='border:0;display:block'></iframe><script>
    let end = '';
    const send = () => {
        fetch('/late', { method: 'POST', body: frames[0].chosen }).then(() => end = 'sent', () => end = 'failed');
        setTimeout(() => {
            for (const start = performance.now(); performance.now() - start < 1000;);
            frames[0].stop();
        }, 250);
    };
</script>";

#[test]
fn a_page_gets_the_files_the_user_chose_and_shows_their_name() {
    let folder = env::temp_dir().join(format!("meowrust-uploads-{}", process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a name that is much longer than no file.txt");
    fs::write(&file, "0123456789".repeat(10_000)).unwrap();
    // The site gives the page, and sends back what is sent to it. A page on the disk may not fetch what it made itself.
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let page = Url::parse(&format!("http://{}/", site.local_addr().unwrap())).unwrap();
    thread::spawn(move || {
        for stream in site.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let (mut line, mut length, mut moved) = (String::new(), 0, None);
            let (mut late, mut page) = (false, PAGE);
            while reader.read_line(&mut line).unwrap_or(0) > 2 {
                if let Some(bytes) = line.to_lowercase().strip_prefix("content-length:") {
                    length = bytes.trim().parse().unwrap();
                }
                if line.starts_with("POST /moved") {
                    moved = Some(if line.contains("twice") {
                        "/moved"
                    } else {
                        "/"
                    });
                }
                if line.starts_with("POST /late") {
                    (late, moved) = (true, Some("/"));
                }
                if line.starts_with("GET /around") {
                    page = AROUND;
                }
                line.clear();
            }
            let mut sent = vec![0; length];
            let _ = reader.read_exact(&mut sent);
            if late {
                thread::sleep(Duration::from_millis(500));
            }
            let status = match moved {
                Some(to) => format!("307 Temporary Redirect\r\nLocation: {to}"),
                None => "200 OK".to_owned(),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n"
            );
            let body = if length == 0 { page.as_bytes() } else { &sent };
            let _ = (&stream).write_all(&[head.as_bytes(), body].concat());
        }
    });

    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(900, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .event_loop_waker(Box::new(NoWaker))
        .build();
    let spin = |for_ms: u64, done: &dyn Fn() -> bool| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(for_ms) && !done() {
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
        done()
    };
    let user = Rc::new(User::default());
    let tab = WebViewBuilder::new(&servo, context)
        .url(page.clone())
        .delegate(user.clone())
        .build();
    assert!(spin(10_000, &|| tab.load_status() == LoadStatus::Complete));

    let ask = |script: &str| {
        let answer = Rc::new(RefCell::new(None));
        let read = answer.clone();
        tab.evaluate_javascript(script, move |value| *read.borrow_mut() = Some(value));
        spin(3000, &|| answer.borrow().is_some());
        match answer.take() {
            Some(Ok(JSValue::String(text))) => text,
            other => format!("{other:?}"),
        }
    };
    let said = || ask("said.join()");
    let choose = |files: Option<&PathBuf>| {
        *user.0.borrow_mut() = files.map(|file| vec![file.clone()]);
        tab.paint();
        let button = DevicePoint::new(30.0, 12.0).into();
        tab.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(button)));
        for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
            let press = MouseButtonEvent::new(action, MouseButton::Primary, button);
            tab.notify_input_event(InputEvent::MouseButton(press));
        }
        spin(1000, &|| false);
    };

    choose(None);
    assert_eq!(said(), "cancel 0 empty");
    choose(Some(&file));
    assert_eq!(said(), "cancel 0 empty,change 1 named,100000 0 empty");

    let cut = |whole: &str| {
        ask(&format!(
            "pieces = ''; cut({whole}).then(told => pieces = told, error => pieces = `${{error}}`); ''"
        ));
        spin(10_000, &|| !ask("pieces").is_empty());
        ask("pieces")
    };
    ask(&format!("{PIECES}''"));
    let of_a_file = "6 234567 6\n200 null 6 234567\n206 bytes 0-5/6 6 234567\n206 bytes 1-2/6 2 34\n\
        206 bytes 4-5/6 2 67\n206 bytes 4-5/6 2 67\n3 345 3\n206 bytes 1-2/3 2 45\ntext/plain\nnothing";
    // A file on the disk has the type of its name.
    assert_eq!(cut("chosen"), of_a_file);
    let of_bytes = of_a_file.replace("text/plain", "text/css");
    assert_eq!(cut("new Blob(['0123456789'.repeat(10000)])"), of_bytes);

    tab.load(page.join("/around").unwrap());
    let button = "String(!!window.frames[0]?.document.querySelector('input'))";
    assert!(spin(10_000, &|| ask(button) == "true"));
    // The frame takes clicks only once it has been drawn.
    let is_chosen = || {
        choose(Some(&file));
        ask("String(frames[0].chosen?.size)") == "100000"
    };
    assert!(spin(10_000, &is_chosen), "no file chosen in the frame");
    ask("send(); ''");
    spin(10_000, &|| !ask("end").is_empty());
    assert_eq!(ask("end"), "failed", "the frame of the file stopped");
    fs::remove_dir_all(&folder).unwrap();
}
