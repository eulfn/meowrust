//! A navigation running off the UI thread (D94): the window keeps painting while a server stalls, Esc
//! can abandon it, and its page is shown only if it was not stopped.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

use crate::nav::{Completed, Load};

/// One request in flight. The thread is detached: a stop only drops the result when the request
/// returns, because a blocking fetch has no cancel of its own; the window and history are untouched
/// in the meantime.
pub struct Loading {
    rx: Receiver<Completed>,
    stop: Arc<AtomicBool>,
    url: String,
}

impl Loading {
    /// Start `load` on a thread of its own; `wake` is called after the result is queued (the shell
    /// passes the event-loop proxy, so the UI thread comes back to collect it). `None` when the thread
    /// cannot be started — the caller then has no page to show.
    pub fn start(load: Load, wake: impl Fn() + Send + 'static) -> Option<Self> {
        let url = load.url().to_string();
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        // FR5: the load itself sees the flag, so Esc keeps a download from being saved, not only shown.
        let load = load.with_stop(Arc::clone(&stop));
        std::thread::Builder::new()
            .name("meow-load".to_owned())
            .spawn(move || {
                let done = load.run();
                if !flag.load(Ordering::Relaxed) && tx.send(done).is_ok() {
                    wake();
                }
            })
            .ok()?;
        Some(Self { rx, stop, url })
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

    /// Stop: the result is dropped when the request returns, and `wake` is not called.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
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
