//! The program itself, without a window: it loads a page, says its own name and keeps its files to itself.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::{fs, thread};

use meowrust::USER_AGENT;

/// The page asks for `/seen?<navigator.userAgent>` before it is done, so the request list shows what
/// scripts are told too.
const PAGE: &str = r#"<!doctype html><title>hello</title><p>hello
<script>document.write('<script src="/seen?' + encodeURIComponent(navigator.userAgent) + '"><' + '/script>')</script>"#;

#[test]
fn a_page_loads_under_the_browsers_own_name_and_the_profile_is_private() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = requests.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let head: Vec<String> = lines.by_ref().take_while(|line| !line.is_empty()).collect();
            let (kind, body) = if head.first().is_some_and(|line| line.starts_with("GET / ")) {
                ("text/html", PAGE)
            } else {
                ("text/javascript", "")
            };
            seen.lock().unwrap().push(head.join("\n"));
            let _ = write!(
                &stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });

    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("home-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let picture = home.join("page.png");
    let run = Command::new(env!("CARGO_BIN_EXE_meowrust"))
        .args(["--headless", "-x", "-o"])
        .arg(&picture)
        .arg(format!("http://{address}/"))
        .env("HOME", &home)
        .env("XDG_DATA_HOME", home.join("data"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{:?}: {said}", run.status);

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
    fs::remove_dir_all(&home).unwrap();
}
