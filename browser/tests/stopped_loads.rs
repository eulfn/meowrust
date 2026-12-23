//! What `vendor/servo-net` changes for those who wait for a file that another part of the page asked for (D602).

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dpi::PhysicalSize;
use servo::{
    EventLoopWaker, JSValue, LoadStatus, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebViewBuilder,
};
use url::Url;

struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

fn spin(servo: &Servo, for_ms: u64, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(for_ms) {
        servo.spin_event_loop();
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(1));
    }
    false
}

/// Asks for files twice at the same time. The site sends half of one that is asked for the first time.
const TWICE: &str = "<!doctype html><script>
    const said = {}, pause = ms => new Promise(done => setTimeout(done, ms));
    const read = (name, file) => fetch(file).then(got => got.text()).catch(() => 'broken').then(text => said[name] = text);
    const stopped = async (name, file) => {
        const stop = new AbortController();
        await fetch(file, { signal: stop.signal });
        read(`${name} before`, file);
        await pause(300);
        stop.abort();
        read(`${name} after`, file);
    };
    stopped('silent', '/silent');
    stopped('slow', '/slow');
    read('broken itself', '/breaks');
    pause(300).then(() => read('broken before', '/breaks'));
    // One that waits, while each load it waits for is stopped as soon as the next has begun.
    (async () => {
        let last;
        const next = async () => {
            const stop = new AbortController();
            await fetch('/nested', { cache: 'reload', signal: stop.signal });
            last?.abort();
            last = stop;
        };
        await next();
        read('waits', '/nested');
        for (window.rounds = 0; rounds < 4000; rounds++) await next();
        await fetch('/whole');
        last.abort();
    })();
</script>";

/// Whoever waits for a file that another part of the page asked for gets all of it, also when that other load is stopped or its
/// connection breaks: it got an empty file, or waited forever. That is a reload of a page that was still loading.
#[test]
fn a_load_that_is_stopped_leaves_nothing_behind() {
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Url::parse(&format!("http://{}/", site.local_addr().unwrap())).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    thread::spawn(move || {
        for stream in site.incoming().flatten() {
            let asked = asked.clone();
            thread::spawn(move || {
                let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let first = lines.next().unwrap_or_default();
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                let again = {
                    let mut asked = asked.lock().unwrap();
                    asked.push(path.clone());
                    match path.as_str() {
                        "/nested" => asked.iter().any(|other| other == "/whole"),
                        _ => asked.iter().filter(|other| **other == path).count() > 1,
                    }
                };
                let body = if path == "/" { TWICE } else { "0123456789" };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: max-age=60\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = (&stream).write_all(head.as_bytes());
                if path == "/" || again {
                    let _ = (&stream).write_all(body.as_bytes());
                    return;
                }
                let _ = (&stream).write_all(b"01234");
                match path.as_str() {
                    // Until the browser closes the connection.
                    "/nested" => drop((&stream).read(&mut [0])),
                    "/silent" => thread::sleep(Duration::from_secs(60)),
                    "/slow" => {
                        thread::sleep(Duration::from_secs(1));
                        let _ = (&stream).write_all(b"56789");
                    },
                    _ => thread::sleep(Duration::from_secs(1)),
                }
            });
        }
    });

    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .event_loop_waker(Box::new(NoWaker))
        .build();
    let tab = WebViewBuilder::new(&servo, context).url(address).build();
    assert!(spin(&servo, 10_000, || tab.load_status() == LoadStatus::Complete));

    let said = || {
        let answer = Rc::new(RefCell::new(None));
        let read = answer.clone();
        let script = "Object.keys(said).sort().map(name => `${name}: ${said[name]}`).join('\\n')";
        tab.evaluate_javascript(script, move |value| *read.borrow_mut() = Some(value));
        spin(&servo, 3000, || answer.borrow().is_some());
        match answer.take() {
            Some(Ok(JSValue::String(text))) => text,
            other => format!("{other:?}"),
        }
    };
    let start = Instant::now();
    // Five seconds alone; 4000 loads one after the other take many times that while the computer builds something else.
    while said().lines().count() < 7 && start.elapsed() < Duration::from_secs(180) {}
    assert_eq!(
        said(),
        "broken before: 0123456789\nbroken itself: broken\nsilent after: 0123456789\nsilent before: 0123456789\n\
         slow after: 0123456789\nslow before: 0123456789\nwaits: 0123456789"
    );
}
