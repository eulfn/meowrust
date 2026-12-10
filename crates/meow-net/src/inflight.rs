//! How many requests are inside the network right now, so a shell can wait for them before it exits
//! (F011 failure 1).
//!
//! The survey saw `meow-shell` print its frame line and then die with SIGABRT, exit 134: the main
//! thread was in `__run_exit_handlers` → `_dl_fini` → libEGL's finaliser while a worker thread was in a
//! rustls handshake, and aws-lc-rs aborted installing its entropy source during that teardown. A thread
//! that is inside a request here is exactly that window, so the shell waits on this counter before it
//! lets the process go.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Requests inside the network. One process-wide count; `QUIET` is notified whenever it drops.
static COUNT: Mutex<usize> = Mutex::new(0);
static QUIET: Condvar = Condvar::new();

/// One request's claim on the network: counted from [`enter`](InFlight::enter) until it is dropped,
/// however the request ends — a body, an error or a timeout.
pub(crate) struct InFlight(());

impl InFlight {
    /// Count one request as in flight: its whole life, the TLS handshake included, is inside the guard.
    pub(crate) fn enter() -> Self {
        let mut count = COUNT.lock().unwrap_or_else(|e| e.into_inner());
        *count += 1;
        InFlight(())
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut count = COUNT.lock().unwrap_or_else(|e| e.into_inner());
        *count -= 1;
        if *count == 0 {
            QUIET.notify_all();
        }
    }
}

/// How many requests are inside the network right now.
pub fn inflight() -> usize {
    *COUNT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Wait until no request is in the network, or until `timeout` has passed. `true` means the network
/// went quiet; `false` means the deadline came first and at least one request is still in flight. A
/// request cannot be interrupted (a blocking handshake has no cancel), so the wait is bounded and the
/// caller decides what to do with what is left.
pub fn wait_until_quiet(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let mut count = COUNT.lock().unwrap_or_else(|e| e.into_inner());
    while *count > 0 {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        let (guard, _waited) = QUIET
            .wait_timeout(count, left)
            .unwrap_or_else(|e| e.into_inner());
        count = guard;
    }
    true
}
