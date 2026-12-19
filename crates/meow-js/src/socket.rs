//! A page's `WebSocket`s: each socket runs on a thread of its own, which owns the connection
//! `meow-net` opened; the page's sends go to the thread over a channel and its events come back over a
//! bounded one, which the event loop's poller drains into the page. A thread that cannot hand an event
//! over waits, so a page that does not read cannot make it buffer without end, and a thread whose page
//! is gone closes its socket and ends.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::time::Duration;

use meow_net::WsIncoming;

/// Most sockets a page may have open, or opening, at once.
pub(crate) const MAX_SOCKETS: usize = 16;

/// Events a socket thread may hold for its page before it waits for the poller.
const EVENT_QUEUE: usize = 64;
/// The most a page may have sent and the socket thread not yet written: the queue lives outside the
/// script heap, so a page sending faster than the server reads is stopped here. A send past it
/// fails the socket, as the spec asks when the buffer is full.
pub(crate) const MAX_BUFFERED: usize = 16 << 20;

/// Events one poll takes from one socket, so a busy server cannot hold the event loop.
pub(crate) const EVENTS_PER_POLL: usize = 64;

/// How long the socket thread waits on the server before it looks for the page's sends again.
const POLL: Duration = Duration::from_millis(20);

/// What the page asks its socket thread to do.
pub(crate) enum Outgoing {
    Text(String),
    Binary(Vec<u8>),
    Close(u16, String),
}

/// What a socket thread tells its page.
pub(crate) enum SocketEvent {
    /// The handshake finished; the subprotocol the server chose, or "".
    Open(String),
    Text(String),
    Binary(Vec<u8>),
    /// The connection failed or broke; the page gets `error`, then the close that follows it.
    Error,
    /// The connection ended: code, reason, and whether the closing handshake completed.
    Closed(u16, String, bool),
}

/// One live socket as the engine keeps it.
pub(crate) struct Socket {
    pub(crate) id: f64,
    pub(crate) out: Sender<Outgoing>,
    pub(crate) events: Receiver<SocketEvent>,
    /// Bytes the page sent that the thread has not written yet: `bufferedAmount`.
    pub(crate) buffered: Arc<AtomicUsize>,
}

/// Start a socket to `url` for the document at `doc_url`; `None` when no thread could be started.
pub(crate) fn open(
    id: f64,
    doc_url: String,
    url: String,
    protocols: Vec<String>,
) -> Option<Socket> {
    let (out, out_rx) = channel();
    let (ev_tx, events) = sync_channel(EVENT_QUEUE);
    let buffered = Arc::new(AtomicUsize::new(0));
    let unsent = buffered.clone();
    std::thread::Builder::new()
        .name("meow-websocket".into())
        .spawn(move || run(&doc_url, &url, &protocols, &out_rx, &ev_tx, &unsent))
        .ok()?;
    Some(Socket {
        id,
        out,
        events,
        buffered,
    })
}

/// The socket thread: connect, then alternate between the page's sends and the server's messages
/// until either side ends the connection or the page goes away.
fn run(
    doc_url: &str,
    url: &str,
    protocols: &[String],
    out: &Receiver<Outgoing>,
    events: &SyncSender<SocketEvent>,
    buffered: &AtomicUsize,
) {
    let mut sock = match meow_net::ws_connect(doc_url, url, protocols) {
        Ok(sock) => sock,
        Err(_) => {
            // The reason stays here: a page is told only that the connection failed, as in a
            // browser, so it cannot probe which hosts and ports answer.
            let _ = events.send(SocketEvent::Error);
            let _ = events.send(SocketEvent::Closed(1006, String::new(), false));
            return;
        }
    };
    if events
        .send(SocketEvent::Open(sock.protocol.clone()))
        .is_err()
    {
        sock.close(1001, "");
        return;
    }
    sock.set_poll_timeout(POLL);
    loop {
        loop {
            match out.try_recv() {
                Ok(Outgoing::Text(text)) => {
                    let len = text.len();
                    let _ = sock.send_text(text);
                    buffered.fetch_sub(len, Ordering::Relaxed);
                }
                Ok(Outgoing::Binary(bytes)) => {
                    let len = bytes.len();
                    let _ = sock.send_binary(bytes);
                    buffered.fetch_sub(len, Ordering::Relaxed);
                }
                Ok(Outgoing::Close(code, reason)) => sock.close(code, &reason),
                Err(TryRecvError::Empty) => break,
                // The page is gone: say so to the server and end.
                Err(TryRecvError::Disconnected) => {
                    sock.close(1001, "");
                    return;
                }
            }
        }
        let event = match sock.read() {
            None => continue,
            Some(WsIncoming::Text(text)) => SocketEvent::Text(text),
            Some(WsIncoming::Binary(bytes)) => SocketEvent::Binary(bytes),
            Some(WsIncoming::Closed {
                code,
                reason,
                clean,
            }) => {
                if !clean {
                    let _ = events.send(SocketEvent::Error);
                }
                let _ = events.send(SocketEvent::Closed(code, reason, clean));
                return;
            }
        };
        if events.send(event).is_err() {
            sock.close(1001, "");
            return;
        }
    }
}
