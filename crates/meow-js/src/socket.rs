//! A page's `WebSocket`s: each socket runs on a thread of its own, which owns the connection
//! `meow-net` opened; the page's sends go to the thread through a shared queue and its events come back
//! over a bounded channel, which the event loop's poller drains into the page. A thread that cannot
//! hand an event over waits, and one whose page has not taken a few MiB of messages stops reading, so
//! a page that does not read cannot make it buffer without end. A socket the page lets go of (closed by
//! a full buffer, or its page gone) has its queue emptied at once, and its thread ends at its next
//! turn; until it has, its thread still counts against [`MAX_LIVE_SOCKETS`].

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meow_net::WsIncoming;

/// Most sockets a page may have open, or opening, at once.
pub(crate) const MAX_SOCKETS: usize = 16;

/// Most socket threads alive in the whole browser, whatever page they were opened for: a thread waits
/// on the network up to its timeouts after its page has let go of it, so a page that fails or drops
/// sockets and opens new ones (or reloads itself) would otherwise pile threads up past
/// [`MAX_SOCKETS`].
pub(crate) const MAX_LIVE_SOCKETS: usize = 4 * MAX_SOCKETS;

/// Socket threads alive now, in every page.
static LIVE: AtomicUsize = AtomicUsize::new(0);

/// One live socket thread, counted in [`LIVE`] until it is dropped (when the thread ends, or when it
/// could not be started).
struct Live;

impl Live {
    fn take() -> Option<Live> {
        LIVE.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < MAX_LIVE_SOCKETS).then_some(n + 1)
        })
        .ok()
        .map(|_| Live)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Bytes of incoming messages a socket thread may have handed over that the page has not taken yet:
/// past this it stops reading, so the server waits on TCP instead of the engine holding its data.
const MAX_INBOX: usize = 4 << 20;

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

/// The page's sends waiting for the socket thread, and whether the page has let go of the socket.
#[derive(Default)]
pub(crate) struct Outbox {
    queue: Mutex<VecDeque<Outgoing>>,
    gone: AtomicBool,
}

impl Outbox {
    fn pop(&self) -> Option<Outgoing> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
    }
}

/// One live socket as the engine keeps it.
pub(crate) struct Socket {
    pub(crate) id: f64,
    out: Arc<Outbox>,
    pub(crate) events: Receiver<SocketEvent>,
    /// Bytes the page sent that the thread has not written yet: `bufferedAmount`.
    pub(crate) buffered: Arc<AtomicUsize>,
    /// Bytes of messages handed to `events` that the page has not taken yet ([`MAX_INBOX`]).
    inbox: Arc<AtomicUsize>,
}

impl Socket {
    /// Queue `message` for the socket thread.
    pub(crate) fn send(&self, message: Outgoing) {
        self.out
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(message);
    }

    /// The page took `event` from [`Socket::events`]: its bytes leave the inbox count.
    pub(crate) fn taken(&self, event: &SocketEvent) {
        let len = match event {
            SocketEvent::Text(text) => text.len(),
            SocketEvent::Binary(bytes) => bytes.len(),
            _ => return,
        };
        self.inbox.fetch_sub(len, Ordering::AcqRel);
    }
}

impl Drop for Socket {
    /// The page let go of the socket: its unsent messages are freed now, not when the thread next
    /// looks, and the thread ends at its next turn.
    fn drop(&mut self) {
        self.out.gone.store(true, Ordering::Release);
        self.out
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
}

/// Start a socket to `url` for the document at `doc_url`, or say why not: the browser's live socket
/// threads at [`MAX_LIVE_SOCKETS`], or no thread could be started.
pub(crate) fn open(
    id: f64,
    doc_url: String,
    url: String,
    protocols: Vec<String>,
) -> Result<Socket, String> {
    let live = Live::take().ok_or_else(|| {
        format!("too many WebSockets open in this browser (limit {MAX_LIVE_SOCKETS})")
    })?;
    let out = Arc::new(Outbox::default());
    let (ev_tx, events) = sync_channel(EVENT_QUEUE);
    let buffered = Arc::new(AtomicUsize::new(0));
    let inbox = Arc::new(AtomicUsize::new(0));
    let (queue, unsent, unread) = (out.clone(), buffered.clone(), inbox.clone());
    std::thread::Builder::new()
        .name("meow-websocket".into())
        .spawn(move || {
            let _live = live;
            run(&doc_url, &url, &protocols, &queue, &ev_tx, &unsent, &unread);
        })
        .map_err(|_| "could not start the socket".to_owned())?;
    Ok(Socket {
        id,
        out,
        events,
        buffered,
        inbox,
    })
}

/// The socket thread: connect, then alternate between the page's sends and the server's messages
/// until either side ends the connection or the page goes away.
fn run(
    doc_url: &str,
    url: &str,
    protocols: &[String],
    out: &Outbox,
    events: &SyncSender<SocketEvent>,
    buffered: &AtomicUsize,
    inbox: &AtomicUsize,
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
    // A write the server does not take within the write timeout fails the socket, as a broken
    // connection does: the frame left in the library's write buffer must not grow it, and the
    // page hears error and an unclean close.
    let failed = || {
        let _ = events.send(SocketEvent::Error);
        let _ = events.send(SocketEvent::Closed(1006, String::new(), false));
    };
    loop {
        loop {
            // The page is gone, or failed the socket: say so to the server and end.
            if out.gone.load(Ordering::Acquire) {
                sock.close(1001, "");
                return;
            }
            let Some(message) = out.pop() else { break };
            let (len, sent) = match message {
                Outgoing::Text(text) => (text.len(), sock.send_text(text)),
                Outgoing::Binary(bytes) => (bytes.len(), sock.send_binary(bytes)),
                Outgoing::Close(code, reason) => {
                    sock.close(code, &reason);
                    continue;
                }
            };
            buffered.fetch_sub(len, Ordering::Relaxed);
            if sent.is_err() {
                failed();
                return;
            }
        }
        // The page has not taken what was handed over yet (a background tab does not poll): leave
        // the server's messages in TCP until it has.
        if inbox.load(Ordering::Acquire) >= MAX_INBOX {
            std::thread::sleep(POLL);
            continue;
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
        let len = match &event {
            SocketEvent::Text(text) => text.len(),
            SocketEvent::Binary(bytes) => bytes.len(),
            _ => 0,
        };
        inbox.fetch_add(len, Ordering::AcqRel);
        if events.send(event).is_err() {
            sock.close(1001, "");
            return;
        }
    }
}
