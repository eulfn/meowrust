//! The program itself, without a window: it loads a page, says its own name, keeps its files to itself and does not
//! take half a file for a whole one.

use std::cell::Cell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{fs, thread};

use meowrust::USER_AGENT;

/// The page asks for `/seen?<navigator.userAgent>` before it is done, so the request list shows what
/// scripts are told too.
const PAGE: &str = r#"<!doctype html><title>hello</title><p>hello
<script>document.write('<script src="/seen?' + encodeURIComponent(navigator.userAgent) + '"><' + '/script>')</script>"#;

type Requests = Arc<Mutex<Vec<String>>>;

/// A server on this machine: `answer` gives the whole response to a path. Every request's head is kept.
fn serve(answer: fn(&str) -> String) -> (String, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let requests = Requests::default();
    let seen = requests.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let head: Vec<String> = lines.by_ref().take_while(|line| !line.is_empty()).collect();
            let path = head.first().and_then(|line| line.split(' ').nth(1));
            let response = answer(path.unwrap_or_default());
            seen.lock().unwrap().push(head.join("\n"));
            let _ = (&stream).write_all(response.as_bytes());
        }
    });
    (address, requests)
}

fn response(kind: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The browser without a window, with a profile in the folder `home`.
fn browser(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_meowrust"));
    command
        .arg("--headless")
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"));
    command
}

/// Loads `address` until it is done, and gives the profile's home and the picture taken.
fn load(name: &str, address: &str) -> (PathBuf, PathBuf) {
    let home =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let picture = home.join("page.png");
    let run = browser(&home)
        .args(["-x", "-o"])
        .arg(&picture)
        .arg(address)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{:?}: {said}", run.status);
    (home, picture)
}

#[test]
fn a_page_loads_under_the_browsers_own_name_and_the_profile_is_private() {
    let (address, requests) = serve(|path| match path {
        "/" => response("text/html", PAGE),
        _ => response("text/javascript", ""),
    });
    let (home, picture) = load("name", &address);

    let requests = requests.lock().unwrap();
    let page = &requests[0];
    assert!(
        page.lines()
            .any(|line| line.eq_ignore_ascii_case(&format!("user-agent: {USER_AGENT}"))),
        "{page}"
    );
    let script = requests
        .iter()
        .find(|head| head.starts_with("GET /seen?"))
        .expect("the page's script ran");
    let told = script
        .split([' ', '?'])
        .nth(2)
        .unwrap()
        .replace("%20", " ")
        .replace("%3B", ";")
        .replace("%2F", "/");
    assert_eq!(told, USER_AGENT);

    assert!(fs::metadata(&picture).unwrap().len() > 0);
    let profile = fs::metadata(home.join("data/meowrust/servo")).unwrap();
    assert_eq!(profile.permissions().mode() & 0o777, 0o700);
    // A run that only takes a picture is not one to come back to.
    assert!(!home.join("data/meowrust/session").exists());
    assert!(!home.join("data/meowrust/history.tsv").exists());
    fs::remove_dir_all(&home).unwrap();
}

/// `/cut.js` and `/cut.txt` promise more than they send, with a server that hangs up. `/open.js` gives no length, so
/// there the end of the connection is the end of the file. The browser asks ahead for scripts it finds in the text, so
/// what matters for the cache is written later: `/mark`, then `/cut.js` once more. `/saw` tells the server what the page
/// saw.
const CUT: &str = r#"<!doctype html><title>cut</title>
<script>
var ran = 0, said = [], fetched = 'waiting';
fetch('/cut.txt').then(r => r.text()).then(() => fetched = 'whole', () => fetched = 'broken');
function script(path) {
  document.write('<script src="' + path + '" onload="said.push(1)" onerror="said.push(0)"><' + '/script>');
}
</script>
<script src="/cut.js" onload="said.push(1)" onerror="said.push(0)"></script>
<script src="/open.js" onload="said.push(1)" onerror="said.push(0)"></script>
<script>script('/mark')</script>
<script>script('/cut.js')</script>
<script>script('/saw?' + ran + '-' + said.join('') + '-' + fetched)</script>"#;

#[test]
fn a_script_that_breaks_off_does_not_run_and_is_not_kept() {
    let (address, requests) = serve(|path| {
        match path {
        "/" => response("text/html", CUT),
        "/cut.js" | "/cut.txt" => "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nCache-Control: max-age=600\r\n\
             Content-Length: 5000\r\nConnection: close\r\n\r\nran += 1;\n"
            .to_owned(),
        "/open.js" => {
            "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nConnection: close\r\n\r\nran += 10;\n"
                .to_owned()
        },
        _ => response("text/javascript", ""),
    }
    });
    let (home, _) = load("cut", &address);

    let requests = requests.lock().unwrap();
    let paths: Vec<&str> = requests
        .iter()
        .filter_map(|head| head.split(' ').nth(1))
        .collect();
    assert!(paths.contains(&"/saw?10-0110-broken"), "{paths:?}");
    let mark = paths.iter().position(|path| *path == "/mark").unwrap();
    assert!(
        paths[mark..].contains(&"/cut.js"),
        "the half came from the cache: {paths:?}"
    );
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn an_event_stream_that_breaks_off_connects_again() {
    let (address, requests) = serve(|path| match path {
        // Without the chunk of length 0 that would end it.
        "/events" => {
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\
             Connection: close\r\n\r\nb\r\nretry: 10\n\n\r\n"
                .to_owned()
        },
        _ => response(
            "text/html",
            "<script>var stream = new EventSource('/events'); \
             stream.onerror = () => fetch('/told?' + stream.readyState)</script>",
        ),
    });
    let home =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("events-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let asked = |page: &str| {
        let requests = requests.lock().unwrap();
        let page = format!("GET {page} ");
        let asked = requests.iter().filter(|head| head.starts_with(&page));
        asked.count()
    };
    // The page is told, and that the stream is connecting again (0).
    run_until(browser(&home).arg(&address), || {
        asked("/events") > 1 && asked("/told?0") > 0
    });
    assert!(asked("/events") > 1, "asked {} times", asked("/events"));
    assert!(asked("/told?0") > 0, "the page was not told");
    fs::remove_dir_all(&home).unwrap();
}

/// Opens the page, takes its picture and expects the browser to end by itself. Gives the picture's colours at `points`.
fn ends_with_a_picture(name: &str, address: &str, points: &[(u32, u32)]) -> Vec<[u8; 3]> {
    let home =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let picture = home.join("page.png");
    let mut running = browser(&home)
        .args(["-x", "-o"])
        .arg(&picture)
        .arg(address)
        .spawn()
        .unwrap();
    let start = Instant::now();
    let mut ended = None;
    while ended.is_none() && start.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(50));
        ended = running.try_wait().unwrap();
    }
    let _ = running.kill();
    let _ = running.wait();
    assert!(picture.exists(), "no picture after 20 seconds");
    assert!(ended.is_some_and(|status| status.success()), "{ended:?}");
    let shown = image::open(&picture).unwrap().to_rgb8();
    fs::remove_dir_all(&home).unwrap();
    points
        .iter()
        .map(|(x, y)| shown.get_pixel(*x, *y).0)
        .collect()
}

/// Discord's page has such a module. The engine waited for it, and the browser stayed without a window.
#[test]
fn a_module_that_never_arrives_does_not_hold_the_browser() {
    let (address, _) = serve(|_| {
        let page = "<script>WebAssembly.compileStreaming(new Response(new ReadableStream(), \
             { headers: { 'Content-Type': 'application/wasm' } })).catch(() => {})</script>";
        response("text/html", page)
    });
    ends_with_a_picture("module", &address, &[]);
}

/// GitHub's page, one time in two: whoever waited for the first picture of an icon was forgotten when the icon changed.
#[test]
fn an_icon_that_changes_while_it_is_drawn_does_not_hold_the_page() {
    let (address, _) = serve(|path| {
        if path.contains("late") {
            thread::sleep(Duration::from_millis(1000)); // the page is not done before the last change
            return response("text/plain", "");
        }
        // Slow to draw, so that each change comes too early.
        let paths = "<path filter='url(#b)' fill='currentColor' d='M0 0h20v20h-20z'/>".repeat(60);
        let icon = format!(
            "<svg viewBox='0 0 20 20' width=300 height=300><filter id=b><feGaussianBlur \
             stdDeviation='.7'/></filter>{paths}</svg>"
        );
        let page = format!(
            "<body style='margin:0;color:#0f0'>{icon}{icon}<img src=late hidden><script>let left = 13;
             const timer = setInterval(() => {{
                 document.querySelector('svg').style.color = left % 2 ? '#00f' : '#f00';
                 if (--left == 0) clearInterval(timer);
             }}, 40)</script>"
        );
        response("text/html", &page)
    });
    assert_eq!(
        ends_with_a_picture("slow-icon", &address, &[(150, 150), (450, 150)]),
        [[0, 0, 255], [0, 255, 0]]
    );
}

/// Icons that look the same share one picture. With the mouse over one of them, all the others were gone.
/// The `<div>` matters: with the script beside them they were all laid out anew, and got their picture back.
#[test]
fn an_icon_that_changes_leaves_those_that_looked_the_same_alone() {
    let (address, _) = serve(|path| {
        if path.contains("late") {
            thread::sleep(Duration::from_millis(1000));
            return response("text/plain", "");
        }
        let icon = "<svg viewBox='0 0 20 20' width=100 height=100><path fill='currentColor' \
             d='M0 0h20v20h-20z'/></svg>";
        let page = format!(
            "<body style='margin:0;color:#0f0'><div>{icon}{icon}{icon}</div><img src=late hidden><script>setTimeout(() => \
             document.querySelectorAll('svg')[1].style.color = '#f00', 500)</script>"
        );
        response("text/html", &page)
    });
    assert_eq!(
        ends_with_a_picture("same-icons", &address, &[(50, 50), (150, 50), (250, 50)]),
        [[0, 255, 0], [255, 0, 0], [0, 255, 0]]
    );
}

/// Two icons that change their looks for each other's, like tabs do at a click: one of them went blank. The colours stand
/// outside of the drawings, for a change of their own attributes goes another way.
#[test]
fn icons_that_swap_their_looks_are_both_there() {
    let (address, _) = serve(|path| {
        if path.contains("late") {
            thread::sleep(Duration::from_millis(1000));
            return response("text/plain", "");
        }
        let icon = "<svg viewBox='0 0 20 20' width=100 height=100><path fill='currentColor' \
             d='M0 0h20v20h-20z'/></svg>";
        let page = format!(
            "<body style='margin:0'><div><span style='color:#0f0'>{icon}</span><span style='color:#f00'>{icon}</span></div>\
             <img src=late hidden><script>const [a, b] = document.querySelectorAll('span'); setTimeout(() => \
             [a.style.color, b.style.color] = [b.style.color, a.style.color], 500)</script>"
        );
        response("text/html", &page)
    });
    assert_eq!(
        ends_with_a_picture("swapped-icons", &address, &[(50, 50), (150, 50)]),
        [[255, 0, 0], [0, 255, 0]]
    );
}

/// Runs the browser until `done`, then kills it.
fn run_until(browser: &mut Command, done: impl Fn() -> bool) {
    let mut running = browser.spawn().unwrap();
    let start = Instant::now();
    while !done() && start.elapsed() < Duration::from_secs(30) {
        thread::sleep(Duration::from_millis(100));
    }
    running.kill().unwrap();
    running.wait().unwrap();
}

/// Tabs that all load at once cost a page's memory each, and the one that broke the browser would break it again.
#[test]
fn the_tabs_come_back_and_only_the_one_in_front_loads() {
    let (address, requests) = serve(|path| response("text/html", path));
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tabs-{}", std::process::id()));
    let file = home.join("data/meowrust/session");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let three = format!("{address}one\n{address}two\n{address}three\n");
    fs::write(&file, format!("front 1\n{three}")).unwrap();
    let saved = || fs::read_to_string(&file).unwrap_or_default();
    let asked = || -> Vec<String> {
        let requests = requests.lock().unwrap();
        let paths = requests.iter().filter_map(|head| head.split(' ').nth(1));
        let pages = paths.filter(|path| *path != "/favicon.ico");
        pages.map(str::to_owned).collect()
    };

    run_until(&mut browser(&home), || !asked().is_empty());
    assert_eq!(asked(), ["/two"]);
    assert_eq!(saved(), format!("front 1\n{three}"));

    // It was killed: the tabs are there, none is loaded, and a new tab is in front.
    let none_in_front = format!("front 3\n{three}");
    run_until(&mut browser(&home), || saved() == none_in_front);
    assert_eq!(saved(), none_in_front);
    assert_eq!(asked(), ["/two"]);

    // An address given at the start gets a tab of its own, in front.
    run_until(browser(&home).arg(format!("{address}four")), || {
        asked().len() > 1 && saved().ends_with("four\n")
    });
    assert_eq!(asked(), ["/two", "/four"]);
    assert_eq!(saved(), format!("front 3\n{three}{address}four\n"));
    fs::remove_dir_all(&home).unwrap();
}

/// `/hop` only sends on, so nobody was there. `/first` changes its address without a load, as chats and video sites do,
/// and its title after that.
#[test]
fn the_places_a_user_was_at_are_written_down_with_their_titles() {
    const HOP: &str = "<title>hop</title><script>location.replace('/first')</script>";
    const FIRST: &str = "<title>one</title><script>setTimeout(() => {
        history.pushState('', '', '/second');
        setTimeout(() => document.title = 'two', 100);
    }, 2500)</script>";
    let (address, _) =
        serve(|path| response("text/html", if path == "/hop" { HOP } else { FIRST }));
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("been-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let been = || fs::read_to_string(home.join("data/meowrust/history.tsv")).unwrap_or_default();
    run_until(browser(&home).arg(format!("{address}hop")), || {
        been().contains("second")
    });
    let been = been();
    let been: Vec<_> = been
        .lines()
        .map(|line| line.split('\t').collect())
        .collect();
    let been: Vec<_> = been
        .iter()
        .map(|line: &Vec<_>| (line[0], line[1]))
        .collect();
    let [first, second] = ["first", "second"].map(|page| format!("{address}{page}"));
    assert_eq!(been, [(&*first, "one"), (&*second, "two")]);
    fs::remove_dir_all(&home).unwrap();
}

/// The history, the bookmarks and a new tab with bookmarks on it are for the user alone. The site is one without encryption:
/// an encrypted one is refused anything else as mixed content, and so is this machine's own address. What is under
/// `servo:` it can read, so it asks the right way. The new tab was `servo:newtab` once, with the user's search address in it.
#[test]
fn a_website_cannot_read_the_browsers_own_pages() {
    const SPY: &str = r#"<!doctype html><script>
        Promise.all(['meow://history', 'meow://bookmarks', 'meow://start', 'servo:newtab', 'resource:///newtab.html',
             'servo:config'].map(page =>
            fetch(page).then(r => r.text()).then(t => t ? 'read' : 'empty', () => 'refused')
        )).then(said => {
            let script = document.createElement('script');
            script.src = '/saw?' + said.join('-');
            document.body.append(script);
        });
        </script><body>"#;
    let (address, requests) = serve(|_| response("text/html", SPY));
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("spy-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let saw = || {
        let requests = requests.lock().unwrap();
        let saw = requests.iter().find(|head| head.starts_with("GET /saw"));
        saw.and_then(|head| head.split(' ').nth(1).map(str::to_owned))
    };
    let hosts = home.join("hosts");
    fs::write(&hosts, "127.0.0.1 site.test").unwrap();
    let site = address.replace("127.0.0.1", "site.test");
    run_until(browser(&home).env("HOST_FILE", hosts).arg(site), || {
        saw().is_some()
    });
    assert_eq!(
        saw().as_deref(),
        Some("/saw?refused-refused-refused-refused-refused-read")
    );
    fs::remove_dir_all(&home).unwrap();
}

/// Two browsers on one profile would write over each other's cookies.
#[test]
fn a_second_start_leaves_the_profile_to_the_browser_that_runs() {
    let (address, _) = serve(|path| {
        let (name, text) = (path.trim_matches('/'), response("text/html", path));
        let cookie = format!("\r\nSet-Cookie: {name}=1; Max-Age=3600\r\n\r\n");
        text.replacen("\r\n\r\n", &cookie, 1)
    });
    let [one, two, picture] = ["one", "two", "picture"].map(|page| format!("{address}{page}"));
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pair-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let file = |name: &str| fs::read_to_string(home.join(name)).unwrap_or_default();
    let jar = || file("data/meowrust/servo/cookie_jar.json");

    let ended = Cell::new(None);
    run_until(browser(&home).arg(&one), || {
        if !jar().contains("one") {
            return false;
        }
        if ended.get().is_none() {
            load("pair", &picture);
            let mut second = browser(&home).arg(&two).spawn().unwrap();
            thread::sleep(Duration::from_secs(3));
            ended.set(Some(
                second.try_wait().unwrap().is_some_and(|end| end.success()),
            ));
            let _ = second.kill();
            second.wait().unwrap();
        }
        jar().contains("two")
    });
    assert_eq!(
        ended.get(),
        Some(true),
        "the second start hands over and ends"
    );
    let tabs = file("data/meowrust/session");
    assert_eq!(tabs, format!("front 1\n{one}\n{two}\n"));
    let jar = jar();
    assert!(jar.contains("one") && jar.contains("two"), "{jar}");
    assert!(!jar.contains("picture"), "{jar}");
    fs::remove_dir_all(&home).unwrap();
}

/// A browser that is killed has no time to save anything: what it is to keep must be on the disk already.
#[test]
fn a_login_outlives_a_kill_and_a_session_does_not() {
    let (address, requests) = serve(|path| match path {
        "/" => {
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nSet-Cookie: login=yes; Max-Age=3600\r\n\
             Set-Cookie: visit=now\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
                .to_owned()
        },
        _ => response("text/html", "again"),
    });
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("kill-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let jar = home.join("data/meowrust/servo/cookie_jar.json");
    run_until(browser(&home).arg(&address), || {
        fs::read_to_string(&jar).is_ok_and(|jar| jar.contains("login"))
    });
    let mode = fs::metadata(&jar).map(|jar| jar.permissions().mode() & 0o777);

    load("kill", &format!("{address}again"));
    let requests = requests.lock().unwrap();
    let again = requests
        .iter()
        .find(|head| head.starts_with("GET /again"))
        .unwrap();
    let cookies = again
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("cookie:"));
    assert_eq!(
        cookies.and_then(|line| line.split_once(": ")).map(|c| c.1),
        Some("login=yes"),
        "{again}"
    );
    assert_eq!(mode.unwrap(), 0o600);
    fs::remove_dir_all(&home).unwrap();
}

/// `ran += 1;`, packed with gzip.
const PACKED: &[u8] = &[
    31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 43, 74, 204, 83, 208, 182, 85, 48, 180, 230, 2, 0, 92, 140,
    212, 61, 10, 0, 0, 0,
];

#[test]
fn a_packed_file_is_read_to_its_end() {
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", site.local_addr().unwrap());
    let asked = Requests::default();
    let seen = asked.clone();
    thread::spawn(move || {
        for (connection, stream) in site.incoming().flatten().enumerate() {
            let seen = seen.clone();
            thread::spawn(move || {
                let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                loop {
                    let head: Vec<String> =
                        lines.by_ref().take_while(|line| !line.is_empty()).collect();
                    let Some(path) = head.first().and_then(|line| line.split(' ').nth(1)) else {
                        return;
                    };
                    seen.lock().unwrap().push(format!("{path} {connection}"));
                    if path.starts_with("/packed") {
                        let start = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Encoding: gzip\r\n\
                             Transfer-Encoding: chunked\r\n\r\n{:x}\r\n",
                            PACKED.len()
                        );
                        let _ = (&stream).write_all(&[start.as_bytes(), PACKED, b"\r\n"].concat());
                        // That it was all is said later.
                        thread::sleep(Duration::from_millis(100));
                        let _ = (&stream).write_all(b"0\r\n\r\n");
                    } else {
                        let page = "<script>let ran = 0;\n\
                             function script(path) { document.write('<script src=\"' + path + '\"><' + '/script>'); }</script>"
                            .to_owned()
                            + &(1..=6)
                                .map(|n| format!("<script>script('/packed{n}')</script>"))
                                .collect::<String>()
                            + "<script>script('/ran?' + ran)</script>";
                        let body = if path == "/" { &page } else { "" };
                        let _ = write!(
                            &stream,
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{body}",
                            body.len()
                        );
                    }
                }
            });
        }
    });
    let (home, _) = load("packed", &address);

    let asked = asked.lock().unwrap();
    assert!(
        asked.iter().any(|line| line.starts_with("/ran?6 ")),
        "{asked:?}"
    );
    // A load that stops before the end costs its connection.
    let connections: std::collections::HashSet<_> = asked
        .iter()
        .filter(|line| line.starts_with("/packed"))
        .filter_map(|line| line.split(' ').nth(1))
        .collect();
    assert!(connections.len() <= 2, "{asked:?}");
    fs::remove_dir_all(&home).unwrap();
}
