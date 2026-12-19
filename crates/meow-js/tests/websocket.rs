//! `WebSocket`: a page's live connection to a server, for chat, live scores and dashboards that
//! update. The socket runs on a thread of its own and the event loop's poller hands its events to
//! the page, as `fetch()` does. Window-free, against a loopback server built on the same library.

use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};
use tungstenite::handshake::server::{Request, Response};
use tungstenite::protocol::CloseFrame;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::{Message, accept_hdr};

/// What the server saw of one connection: its `Origin` and `Sec-WebSocket-Protocol` headers.
struct Seen {
    origin: String,
    protocol: String,
}

/// A loopback server for one connection at a time: it answers the subprotocol the page asked for,
/// echoes text and binary, answers "binary" with three bytes and then "binary-sent", and closes with
/// 4000 "bye" when asked "close-me".
fn serve() -> (String, Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let tx = tx.clone();
            thread::spawn(move || {
                let mut seen = Seen {
                    origin: String::new(),
                    protocol: String::new(),
                };
                let callback = |req: &Request, mut resp: Response| {
                    let header = |name: &str| {
                        req.headers()
                            .get(name)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned()
                    };
                    seen.origin = header("origin");
                    seen.protocol = header("sec-websocket-protocol");
                    if let Some(first) = seen.protocol.split(',').next().filter(|p| !p.is_empty()) {
                        resp.headers_mut()
                            .insert("sec-websocket-protocol", first.trim().parse().unwrap());
                    }
                    Ok(resp)
                };
                let Ok(mut ws) = accept_hdr(stream, callback) else {
                    return;
                };
                tx.send(seen).ok();
                loop {
                    match ws.read() {
                        Ok(Message::Text(t)) if t.as_str() == "binary" => {
                            ws.send(Message::Binary(vec![1u8, 2, 3].into())).ok();
                            ws.send(Message::Text("binary-sent".into())).ok();
                        }
                        Ok(Message::Text(t)) if t.as_str() == "close-me" => {
                            ws.close(Some(CloseFrame {
                                code: CloseCode::from(4000),
                                reason: "bye".into(),
                            }))
                            .ok();
                        }
                        Ok(m @ (Message::Text(_) | Message::Binary(_))) => {
                            ws.send(m).ok();
                        }
                        Ok(_) => {}
                        Err(_) => return,
                    }
                }
            });
        }
    });
    (base, rx)
}

/// A page at `url` with its scripts already run, plus its engine.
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

/// What the event loop does: poll until `#o` ends with `done`. Panics rather than hang.
fn settle_until(doc: &mut BaseDocument, js: &Js, done: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        js.enter(doc, |_| js.poll_fetches());
        let got = text(doc, "o");
        if got.contains(done) {
            return got;
        }
        assert!(Instant::now() < deadline, "never reached {done:?}: {got}");
        thread::sleep(Duration::from_millis(2));
    }
}

const LOG: &str = "var log = []; function L(s) { log.push(s); document.getElementById('o').textContent = log.join('|'); }";

#[test]
fn a_socket_opens_exchanges_text_and_binary_and_closes() {
    let (base, seen) = serve();
    let http = base.replacen("ws://", "http://", 1);
    let (mut doc, js) = page(
        &format!(
            r#"<p id=o></p><script>{LOG}
            var ws = new WebSocket('{base}/chat', ['chat.v1']);
            L('state:' + ws.readyState + ':' + WebSocket.CONNECTING + ':' + ws.url);
            ws.binaryType = 'arraybuffer';
            ws.onopen = () => {{
              L('open:' + ws.readyState + ':' + ws.protocol);
              ws.send('hello');
              ws.send(new Uint8Array([9, 8]).buffer);
            }};
            ws.onmessage = (e) => {{
              if (typeof e.data === 'string') {{
                L('text:' + e.data + ':' + (e.origin === '{base}'));
                if (e.data === 'hello') ws.send('binary');
                if (e.data === 'binary-sent') ws.send('close-me');
              }} else {{
                L('bin:' + Array.from(new Uint8Array(e.data)).join(','));
              }}
            }};
            ws.addEventListener('close', (e) => L('close:' + e.code + ':' + e.reason + ':' + e.wasClean + ':' + ws.readyState));
            </script>"#
        ),
        &format!("{http}/page.html"),
    );
    let got = settle_until(&mut doc, &js, "close:");
    assert_eq!(
        got,
        format!(
            "state:0:0:{base}/chat|open:1:chat.v1|text:hello:true|bin:9,8|bin:1,2,3|text:binary-sent:true|close:4000:bye:true:3"
        )
    );
    let seen = seen
        .recv_timeout(Duration::from_secs(5))
        .expect("the handshake");
    assert_eq!(
        seen.origin, http,
        "the Origin header names the page's origin"
    );
    assert_eq!(seen.protocol, "chat.v1");
}

#[test]
fn a_blob_is_the_default_binary_type() {
    let (base, _seen) = serve();
    let http = base.replacen("ws://", "http://", 1);
    let (mut doc, js) = page(
        &format!(
            r#"<p id=o></p><script>{LOG}
            var ws = new WebSocket('{base}/');
            L(ws.binaryType);
            ws.onopen = () => ws.send(new Uint8Array([7, 7, 7]));
            ws.onmessage = (e) => e.data.arrayBuffer().then(b => L('blob:' + (e.data instanceof Blob) + ':' + new Uint8Array(b).join(',')));
            </script>"#
        ),
        &format!("{http}/page.html"),
    );
    let got = settle_until(&mut doc, &js, "blob:");
    assert_eq!(got, "blob|blob:true:7,7,7");
}

#[test]
fn bad_urls_and_calls_throw_as_a_browser_does() {
    let (doc, _js) = page(
        r#"<p id=o></p><script>
        var out = [];
        function t(f) { try { f(); out.push('ok'); } catch (e) { out.push(e.name); } }
        t(() => new WebSocket('ftp://127.0.0.1:1/'));
        t(() => new WebSocket('ws://127.0.0.1:1/#frag'));
        t(() => new WebSocket('ws://127.0.0.1:1/'));
        var ws = new WebSocket('wss://127.0.0.1:1/');
        out.push(ws.url);
        t(() => ws.send('early'));
        t(() => ws.close(1001));
        t(() => ws.close(1000, 'x'.repeat(124)));
        t(() => new WebSocket('wss://127.0.0.1:1/', ['a', 'a']));
        out.push(new WebSocket('https://127.0.0.1:1/x').url);
        document.getElementById('o').textContent = out.join(',');
        </script>"#,
        "https://127.0.0.1/page.html",
    );
    assert_eq!(
        text(&doc, "o"),
        "SyntaxError,SyntaxError,SecurityError,wss://127.0.0.1:1/,InvalidStateError,InvalidAccessError,SyntaxError,SyntaxError,wss://127.0.0.1:1/x"
    );
}

#[test]
fn a_refused_connection_fires_error_then_an_unclean_close() {
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let (mut doc, js) = page(
        &format!(
            r#"<p id=o></p><script>{LOG}
            var ws = new WebSocket('ws://127.0.0.1:{port}/');
            ws.onerror = () => L('error:' + ws.readyState);
            ws.onclose = (e) => L('close:' + e.code + ':' + e.wasClean + ':' + ws.readyState);
            </script>"#
        ),
        "http://127.0.0.1/page.html",
    );
    let got = settle_until(&mut doc, &js, "close:");
    assert_eq!(got, "error:3|close:1006:false:3");
}

#[test]
fn a_public_page_cannot_open_a_socket_to_this_machine() {
    let (base, seen) = serve();
    let (mut doc, js) = page(
        &format!(
            r#"<p id=o></p><script>{LOG}
            var ws = new WebSocket('{base}/');
            ws.onopen = () => L('open');
            ws.onclose = (e) => L('close:' + e.code);
            </script>"#
        ),
        "http://example.com/page.html",
    );
    let got = settle_until(&mut doc, &js, "close:");
    assert_eq!(got, "close:1006");
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "the loopback server saw a connection from a public page"
    );
}

/// A server that completes the handshake and then never reads: everything the page sends stays
/// queued on this side.
fn serve_deaf() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            if let Ok(ws) = tungstenite::accept(stream) {
                held.push(ws);
            }
        }
    });
    base
}

/// The page's sends wait in a queue on the engine's side, outside the script heap, so a page that
/// sends faster than the server reads must not grow it without end: past 16 MiB of unsent data the
/// socket is failed, as the spec asks for a full buffer, and the send is not queued.
#[test]
fn sends_past_the_buffer_cap_fail_the_socket_instead_of_queueing() {
    let base = serve_deaf();
    let (mut doc, js) = page(
        &format!(
            r#"<p id=o></p><script>{LOG}
            var ws = new WebSocket('{base}/');
            ws.onopen = () => {{
              var chunk = 'x'.repeat(1 << 20);
              var most = 0, sent = 0;
              for (var i = 0; i < 40 && ws.readyState === 1; i++) {{
                ws.send(chunk);
                sent++;
                most = Math.max(most, ws.bufferedAmount);
              }}
              L('sent:' + sent + ':' + (most <= 16 * 1048576) + ':' + ws.readyState);
            }};
            ws.onerror = () => L('error');
            ws.onclose = (e) => L('close:' + e.code + ':' + e.wasClean);
            </script>"#
        ),
        "http://127.0.0.1/page.html",
    );
    // The failure is reported on a later turn, from a timer, so this loop ticks as well as polls.
    let deadline = Instant::now() + Duration::from_secs(10);
    let got = loop {
        js.enter(&mut doc, |_| {
            js.poll_fetches();
            js.tick(Instant::now());
        });
        let got = text(&doc, "o");
        if got.contains("close:") {
            break got;
        }
        assert!(Instant::now() < deadline, "never closed: {got}");
        thread::sleep(Duration::from_millis(2));
    };
    let parts: Vec<&str> = got.split('|').collect();
    let sent: Vec<&str> = parts[0].split(':').collect();
    assert_eq!(sent[0], "sent", "{got}");
    let count: usize = sent[1].parse().unwrap();
    assert!(count < 40, "every send was queued: {got}");
    assert_eq!(&sent[2..], ["true", "2"], "{got}");
    assert_eq!(&parts[1..], ["error", "close:1006:false"], "{got}");
}
