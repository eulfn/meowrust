//! WebSocket threads across pages: a socket's thread can outlive its page (a handshake or a write
//! that waits on the network), so the browser counts live socket threads, not the sockets a page
//! still lists. Its own test binary, because the count is shared by every page of the process.

use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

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

fn text(doc: &BaseDocument, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("element");
    doc.get_node(node).unwrap().text_content()
}

/// A server that takes the TCP connection and never answers the handshake: the socket thread waits
/// out its connect timeout (10 s) whatever its page does.
fn serve_silent() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            held.push(stream);
        }
    });
    base
}

/// Pages that open sockets and go away (a page reloading itself) cannot pile up socket threads: the
/// threads of a page that is gone still count while they wait on the network, so past the browser's
/// cap a new page's socket is refused (error, then close 1006) until they end.
#[test]
fn socket_threads_of_pages_that_went_away_still_count() {
    let base = serve_silent();
    let html = format!(
        r#"<p id=o></p><script>
        var log = [];
        for (var i = 0; i < 16; i++) {{
          var ws = new WebSocket('{base}/');
          ws.onclose = (e) => {{ log.push(e.code); document.getElementById('o').textContent = log.join(','); }};
        }}
        </script>"#
    );
    // Five pages of 16, each dropped at once: 80 threads waiting on handshakes.
    for _ in 0..4 {
        let (_doc, js) = page(&html, "http://127.0.0.1/page.html");
        drop(js);
    }
    let (mut doc, js) = page(&html, "http://127.0.0.1/page.html");
    let deadline = Instant::now() + Duration::from_secs(3);
    let got = loop {
        js.enter(&mut doc, |_| {
            js.poll_fetches();
            js.tick(Instant::now());
        });
        let got = text(&doc, "o");
        if !got.is_empty() || Instant::now() > deadline {
            break got;
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert!(
        got.contains("1006"),
        "the fifth page opened all its sockets while 64 threads of gone pages still waited: {got:?}"
    );
}
