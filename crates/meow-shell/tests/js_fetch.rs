//! A page's `fetch()` on the window's path, window-free (D47): `PageDoc::tick` settles the promise and
//! reports work, so the event loop redraws, and `next_timer` keeps the loop waking while a request is in
//! flight. Loopback only.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use meow_shell::build_page;

/// Answers every request with `body` and returns the base URL.
fn serve(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 1024];
            // The head is all this needs to read: one request per connection.
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

#[test]
fn a_fetch_settles_in_a_tick_and_asks_for_a_redraw() {
    let base = serve("done");
    let mut page = build_page(
        r#"<p id="o">waiting</p><script>
          fetch("/x").then(function (r) { return r.text(); }).then(function (t) {
            document.getElementById("o").textContent = t;
          });
        </script>"#,
        &format!("{base}/page.html"),
        None,
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut redraw = false;
    while !redraw {
        assert!(
            page.next_timer().is_some(),
            "the loop must be told to wake while a fetch is in flight"
        );
        redraw = page.tick(Instant::now());
        assert!(Instant::now() < deadline, "the fetch never settled");
        if !redraw {
            thread::sleep(Duration::from_millis(2));
        }
    }

    let node = page.get_element_by_id("o").expect("element");
    assert_eq!(page.get_node(node).unwrap().text_content(), "done");
    assert!(
        page.next_timer().is_none(),
        "nothing left to wait for, so the loop can sleep"
    );
}
