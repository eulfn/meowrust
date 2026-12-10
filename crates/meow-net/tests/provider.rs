use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request, Url};
use meow_net::MeowNetProvider;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

struct Probe(Sender<Result<(String, Bytes), (String, String)>>);

impl NetHandler for Probe {
    fn bytes(self: Box<Self>, url: String, bytes: Bytes) {
        self.0.send(Ok((url, bytes))).unwrap();
    }
    fn error(self: Box<Self>, url: String, error: String) {
        self.0.send(Err((url, error))).unwrap();
    }
}

fn run(provider: &MeowNetProvider, url: &str) -> Result<(String, Bytes), (String, String)> {
    let (tx, rx) = channel();
    provider.fetch(
        0,
        Request::get(Url::parse(url).unwrap()),
        Box::new(Probe(tx)),
    );
    rx.recv_timeout(Duration::from_secs(10))
        .expect("handler never called")
}

/// Answers every request on a loopback socket: `/ok` is a stylesheet, anything else is a 404.
fn serve(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap_or(0);
            let ok = buf[..n].starts_with(b"GET /ok");
            let resp = if ok {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
            };
            stream.write_all(resp.as_bytes()).ok();
        }
    });
    base
}

#[test]
fn http_stylesheet_bytes_reach_the_handler() {
    let base = serve("body{color:red}");
    let url = format!("{base}/ok");
    let (got_url, bytes) = run(&MeowNetProvider::new(), &url).unwrap();
    assert_eq!(got_url, url);
    assert_eq!(&bytes[..], b"body{color:red}");
}

#[test]
fn http_404_calls_error_without_panic() {
    let base = serve("x");
    let (url, msg) = run(&MeowNetProvider::new(), &format!("{base}/nope")).unwrap_err();
    assert!(url.ends_with("/nope"));
    assert!(msg.contains("404"), "{msg}");
}

#[test]
fn http_body_over_the_cap_is_dropped() {
    let base = serve("0123456789");
    let (_, msg) = run(&MeowNetProvider::with_limit(4), &format!("{base}/ok")).unwrap_err();
    assert!(msg.contains("larger than"), "{msg}");
}

#[test]
fn file_url_reads_off_disk() {
    let path = std::env::temp_dir().join(format!("meow-net-prov-{}.css", std::process::id()));
    std::fs::write(&path, b"p{margin:0}").unwrap();
    let url = Url::from_file_path(&path).unwrap();
    let got = run(&MeowNetProvider::new(), url.as_str());
    let over = run(&MeowNetProvider::with_limit(3), url.as_str());
    std::fs::remove_file(&path).ok();
    assert_eq!(&got.unwrap().1[..], b"p{margin:0}");
    assert!(over.unwrap_err().1.contains("larger than"));
}

#[test]
fn missing_file_and_unreachable_host_do_not_panic() {
    let p = MeowNetProvider::new();
    assert!(run(&p, "file:///definitely/not/here.css").is_err());
    assert!(run(&p, "http://127.0.0.1:1/x").is_err());
    assert!(run(&p, "ftp://example.invalid/x").is_err());
}
