//! One browser on a profile at a time: two would write over each other's cookies. A second start hands its address to the
//! browser that runs, and ends. Ours, not servoshell's.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, unbounded};
use log::warn;
use meow_profile::session::lock;
use servo::EventLoopWaker;
use url::Url;

const SOCKET: &str = "socket";
const TAKEN: &str = "taken";

pub(crate) struct Profile {
    /// Where second starts call.
    listener: Option<UnixListener>,
    /// Ours for as long as the browser runs. `None` on a file system without locks.
    _lock: Option<File>,
}

impl Profile {
    /// `None` when another browser has the profile in `dir`.
    pub(crate) fn claim(dir: &Path) -> Option<Self> {
        let lock = match lock(&dir.join("lock")) {
            Ok(lock) => Some(lock?),
            Err(reason) => {
                warn!("Another browser may use this profile too: {reason}");
                None
            },
        };
        let listener = lock.as_ref().and_then(|_| {
            let socket = dir.join(SOCKET);
            // The last run's. It stays behind.
            let _ = fs::remove_file(&socket);
            UnixListener::bind(&socket)
                .inspect_err(|error| warn!("A second start will not reach this one: {error}"))
                .ok()
        });
        Some(Self {
            listener,
            _lock: lock,
        })
    }

    /// What later starts were to open: an address, or `None` for just the browser.
    pub(crate) fn later_starts(
        &mut self,
        waker: Box<dyn EventLoopWaker>,
    ) -> Option<Receiver<Option<Url>>> {
        let listener = self.listener.take()?;
        let (sender, receiver) = unbounded();
        thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                // One that says nothing does not hold up the next.
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let mut address = String::new();
                if stream.read_to_string(&mut address).is_err() {
                    continue;
                }
                if sender.send(Url::parse(&address).ok()).is_err() {
                    return;
                }
                waker.wake();
                let _ = stream.write_all(TAKEN.as_bytes());
            }
        });
        Some(receiver)
    }
}

/// Gives `address` to the browser that has the profile in `dir`. An error when it does not take it: it may be starting or
/// ending just now.
pub(crate) fn hand_over(dir: &Path, address: Option<&Url>) -> io::Result<()> {
    let mut stream = UnixStream::connect(dir.join(SOCKET))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(address.map_or("", Url::as_str).as_bytes())?;
    stream.shutdown(Shutdown::Write)?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    if answer != TAKEN {
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    Ok(())
}
