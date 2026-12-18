//! A response's bytes reach the page: `response.arrayBuffer()` gives the bytes the server sent, and an
//! `XMLHttpRequest` with `responseType` `arraybuffer`, `blob` or `json` answers in that shape. Before,
//! every body was decoded to text before the page saw it, `arrayBuffer()` did not exist, and bytes that
//! were not valid text came back as replacement characters. Window-free, against a loopback server.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

/// Answers every request with `content_type` and `body`, as raw bytes.
fn serve(content_type: &'static str, body: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(body).ok();
        }
    });
    base
}

fn page(html: &str, url: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(url));
    assert!(errors.is_empty(), "{errors:?}");
    (doc, js.expect("engine"))
}

fn settle(doc: &mut BaseDocument, js: &Js) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while js.has_pending_fetches() {
        js.enter(doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "the fetch never settled");
        thread::sleep(Duration::from_millis(2));
    }
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("element");
    doc.get_node(node).unwrap().text_content()
}

/// Bytes that are not UTF-8: a decode to text would turn three of them into U+FFFD.
const BYTES: &[u8] = &[0x00, 0x01, 0x7f, 0x80, 0xfe, 0xff];

#[test]
fn array_buffer_gives_the_bytes_the_server_sent() {
    let base = serve("application/octet-stream", BYTES);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/bin").then(function (r) { return r.arrayBuffer(); }).then(function (b) {
            document.getElementById("o").textContent =
              (b instanceof ArrayBuffer) + " " + Array.from(new Uint8Array(b)).join(",");
          }, function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "true 0,1,127,128,254,255");
}

#[test]
fn text_still_decodes_by_the_response_charset() {
    // "café" in Latin-1: the é is one byte, 0xE9, which UTF-8 would reject.
    let base = serve("text/plain; charset=iso-8859-1", b"caf\xe9");
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/t").then(function (r) { return r.text(); }).then(function (t) {
            document.getElementById("o").textContent = t + " " + t.length;
          });
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "café 4");
}

#[test]
fn a_cloned_response_reads_its_bytes_and_the_original_its_text() {
    let base = serve("text/plain; charset=utf-8", b"hi");
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/t").then(function (r) {
            var c = r.clone();
            return Promise.all([r.text(), c.arrayBuffer()]);
          }).then(function (both) {
            document.getElementById("o").textContent =
              both[0] + " " + Array.from(new Uint8Array(both[1])).join(",");
          }, function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "hi 104,105");
}

#[test]
fn xhr_array_buffer_response_type_gives_the_bytes() {
    let base = serve("application/octet-stream", BYTES);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var x = new XMLHttpRequest();
          x.open("GET", "/bin");
          x.responseType = "arraybuffer";
          x.onload = function () {
            document.getElementById("o").textContent =
              (x.response instanceof ArrayBuffer) + " " + Array.from(new Uint8Array(x.response)).join(",");
          };
          x.send();
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "true 0,1,127,128,254,255");
}

#[test]
fn xhr_json_and_blob_response_types() {
    let base = serve("application/json", b"{\"n\":7}");
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var out = [];
          var done = function () {
            if (out.length === 2) document.getElementById("o").textContent = out.sort().join(" ");
          };
          var j = new XMLHttpRequest();
          j.open("GET", "/j");
          j.responseType = "json";
          j.onload = function () { out.push("json:" + j.response.n); done(); };
          j.send();
          var b = new XMLHttpRequest();
          b.open("GET", "/j");
          b.responseType = "blob";
          b.onload = function () {
            out.push("blob:" + (b.response instanceof Blob) + ":" + b.response.size + ":" + b.response.type);
            done();
          };
          b.send();
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "blob:true:7:application/json json:7");
}
