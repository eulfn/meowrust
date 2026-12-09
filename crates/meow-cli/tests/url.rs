//! R2 and R4 over a real HTTP request, on the loopback interface only.
//!
//! Each test answers exactly one request from a socket bound to 127.0.0.1, so the suite
//! never touches the network (R19).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::thread;

const DOC: &str = "<!doctype html><html><head><title> loop </title></head>\
<body><p id=\"x\">hi</p></body></html>";

fn meow(target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_meow"))
        .args(["dump", target])
        .output()
        .expect("spawn meow")
}

/// Serves exactly one request on `127.0.0.1` with `response` and returns its URL.
fn serve(response: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/", listener.local_addr().unwrap());

    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept the one request");

        // Read up to the end of the headers; the body is empty on a GET.
        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }

        stream
            .write_all(response.as_bytes())
            .expect("write the response");
    });

    url
}

fn ok_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn a_url_target_prints_the_same_tree_and_title() {
    let url = serve(ok_response(DOC));

    let out = meow(&url);
    let stdout = String::from_utf8(out.stdout).expect("UTF-8 tree");

    assert!(
        out.status.success(),
        "exit: {:?}, stderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    // R1/R2: the same tree and title as a local file, title trimmed.
    assert_eq!(stdout.lines().last(), Some("title: loop"));
    assert!(
        stdout.contains("\n    <body>\n      <p id=\"x\">\n        \"hi\"\n"),
        "attributes on the tag line, text quoted and indented:\n{stdout}"
    );
}

#[test]
fn a_non_2xx_status_exits_non_zero_and_prints_no_tree() {
    let url = serve(
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
    );

    let out = meow(&url);
    let stderr = String::from_utf8_lossy(&out.stderr);

    // R4: non-2xx -> non-zero, no tree on stdout, the target named, no panic.
    assert!(!out.status.success(), "expected a non-zero exit");
    assert!(
        out.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        stderr.contains(&url),
        "stderr must name the target: {stderr}"
    );
    assert!(
        !stderr.contains("panicked"),
        "the read error must not panic: {stderr}"
    );
}
