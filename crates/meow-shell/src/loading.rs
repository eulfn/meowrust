//! A navigation running off the UI thread (D94): the window keeps painting while a server stalls, Esc
//! can abandon it, and its page is shown only if it was not stopped.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

use crate::nav::{Completed, Load};

/// How many fetch threads a page may leave running after it abandoned them (F4). A stop only drops the
/// result — a blocking fetch has no cancel — so each abandoned thread lives until its fetch returns or
/// its 30 s timeout fires, and a page that navigates from a timer to a server that never answers would
/// otherwise start one per wake without bound.
pub const MAX_ABANDONED: usize = 8;

/// Whether a page's own navigation must be refused now: the cap, read from the window's
/// [`Abandoned`] count. A user's own navigation is never put to this question.
pub fn script_load_refused(abandoned: &Abandoned) -> bool {
    abandoned.count() >= MAX_ABANDONED
}

/// Fetch threads still running after the load that started them was abandoned, shared by every load in
/// the window: [`Loading::stop`] takes a slot when its thread is still in flight and the thread gives it
/// back when it ends.
#[derive(Clone, Default)]
pub struct Abandoned {
    count: Arc<AtomicUsize>,
}

impl Abandoned {
    /// Abandoned loads whose fetch thread has not returned yet.
    pub fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

/// One request in flight. The thread is detached: a stop only drops the result when the request
/// returns, because a blocking fetch has no cancel of its own; the window and history are untouched
/// in the meantime.
pub struct Loading {
    rx: Receiver<Completed>,
    stop: Arc<AtomicBool>,
    /// Set by the thread just before it decides whether to give back its slot, so a stop that arrives
    /// after the fetch returned counts nothing.
    ended: Arc<AtomicBool>,
    /// Claimed once, by whichever of the two sides gets there second: the stop and the thread's exit
    /// both try to give the slot back, and exactly one of them does.
    released: Arc<AtomicBool>,
    abandoned: Abandoned,
    url: String,
}

impl Loading {
    /// Start `load` on a thread of its own; `wake` is called after the result is queued (the shell
    /// passes the event-loop proxy, so the UI thread comes back to collect it). `abandoned` is the
    /// window's count, taken when a stop leaves the thread running. `None` when the thread cannot be
    /// started — the caller then has no page to show.
    pub fn start(
        load: Load,
        wake: impl Fn() + Send + 'static,
        abandoned: Abandoned,
    ) -> Option<Self> {
        let url = load.url().to_string();
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let ended = Arc::new(AtomicBool::new(false));
        let finish = Arc::clone(&ended);
        let released = Arc::new(AtomicBool::new(false));
        let claim = Arc::clone(&released);
        let slot = abandoned.clone();
        // FR5: the load itself sees the flag, so Esc keeps a download from being saved, not only shown.
        let load = load.with_stop(Arc::clone(&stop));
        std::thread::Builder::new()
            .name("meow-load".to_owned())
            .spawn(move || {
                let done = load.run();
                // F4: `ended` is stored before the stop flag is read and `stop` stores its flag before
                // reading `ended`, so at least one side sees the other: a slot a stop took is always
                // given back once, and only by the side that gets there second.
                finish.store(true, Ordering::SeqCst);
                let stopped = flag.load(Ordering::SeqCst);
                if stopped && !claim.swap(true, Ordering::SeqCst) {
                    slot.count.fetch_sub(1, Ordering::SeqCst);
                }
                if !stopped && tx.send(done).is_ok() {
                    wake();
                }
            })
            .ok()?;
        Some(Self {
            rx,
            stop,
            ended,
            released,
            abandoned,
            url,
        })
    }

    /// The URL being loaded, for the title.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The finished request, once; `None` while it is in flight and after a stop (a stopped load's
    /// result is dropped with the sender, which reads as disconnected).
    pub fn poll(&self) -> Option<Completed> {
        self.rx.try_recv().ok()
    }

    /// Stop: the result is dropped when the request returns, and `wake` is not called. A thread still in
    /// flight is counted as abandoned until it ends (F4), so a page cannot keep piling them up.
    pub fn stop(&self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return; // already stopped, so its slot is already taken
        }
        self.abandoned.count.fetch_add(1, Ordering::SeqCst);
        // The thread may have returned between the flag and the count; it could not give back a slot it
        // did not know about, so this side does, and the claim keeps the other side from doing it twice.
        if self.ended.load(Ordering::SeqCst) && !self.released.swap(true, Ordering::SeqCst) {
            self.abandoned.count.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// The window title while `url` loads: one line, from a page-controlled URL. Whitespace (including a
/// newline in the address) becomes a space so the title bar stays one line, control characters are
/// escaped ([`meow_js::sanitize`]), and the URL is capped like a tab label. The tab's own title returns
/// when the load lands, fails, or is stopped.
pub fn title(url: &str) -> String {
    let clean: String = meow_js::sanitize(url)
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .take(64)
        .collect();
    format!("Loading {clean} …")
}
