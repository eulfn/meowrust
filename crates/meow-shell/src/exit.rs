//! Going quiet before the process leaves (F011 failure 1).
//!
//! The survey's first failure: `meow-shell` printed its frame line and died with SIGABRT, exit 134,
//! once in 100 page runs. The core dump showed the main thread in `__run_exit_handlers` → `_dl_fini` →
//! libEGL's finaliser while a worker thread was mid-rustls-handshake, with aws-lc-rs aborting inside its
//! entropy setup. It is a signal, not a Rust panic, so the crash report of D54 never sees it.

use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Duration;

use meow_net::wait_until_quiet;

/// How long the exit path gives the network to go quiet.
///
/// Two seconds: long enough for the handshake the survey caught (a fresh connection on a working link
/// completes in well under that), short enough that a window the user closed does not appear to hang.
/// A request that outlives it is almost certainly stuck against its own timeout
/// (`meow_net`'s `TOTAL_TIMEOUT` is 30 s), and the exit step reports it rather than waiting it out.
pub const EXIT_WAIT: Duration = Duration::from_secs(2);

/// Before the shell returns, give requests that are still in the network a bounded chance to finish.
///
/// `None` means the network went quiet and the process can leave with no thread inside a handshake.
/// `Some(n)` means `n` requests were still in flight when `deadline` passed: they keep running as the
/// process leaves, so the caller says so rather than pretending the exit was clean.
pub fn quiet_before_exit(deadline: Duration) -> Option<usize> {
    if wait_until_quiet(deadline) {
        return None;
    }
    Some(meow_net::inflight())
}

/// A requested winit exit can return Ok even when the renderer failed.
#[derive(Default)]
pub struct WindowExit {
    failure: OnceLock<&'static str>,
}

impl WindowExit {
    /// Stop before counting a failed frame. Only the first failure requests shutdown.
    pub fn after_present(&self, result: Result<(), &'static str>, stop: impl FnOnce()) -> bool {
        if let Err(reason) = result
            && self.failure.set(reason).is_ok()
        {
            stop();
        }
        self.failure.get().is_none()
    }

    /// Drain the network even when winit itself failed. Prefer the original frame error
    /// if the compositor also disconnected while the window was closing.
    pub fn finish(&self, result: Result<(), String>) -> ExitCode {
        let pending = quiet_before_exit(EXIT_WAIT);
        meow_net::save_cookies_now();
        if let Some(reason) = self.failure.get() {
            eprintln!("meow-shell: present failed: {reason}");
            return ExitCode::FAILURE;
        }
        if let Err(error) = result {
            eprintln!("meow-shell: compositor lost: {error}");
            return ExitCode::FAILURE;
        }
        if let Some(in_flight) = pending {
            eprintln!("meow-shell: exiting with {in_flight} requests still in flight");
        }
        ExitCode::SUCCESS
    }
}
