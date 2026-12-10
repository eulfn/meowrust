//! Blitz's sub-resource loader (R32, D15): stylesheets, images and fonts reach the document through
//! a [`NetProvider`], which this implements on top of [`crate::get`] and [`crate::read_file`].

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use std::thread;

use crate::{MAX_BODY_BYTES, NetError};

/// GETs `http(s)://` URLs through the shared agent and reads `file://` URLs off disk. Every
/// request runs on its own thread so the caller (Blitz's document) never blocks on the network.
pub struct MeowNetProvider {
    limit: usize,
}

impl MeowNetProvider {
    pub fn new() -> Self {
        Self::with_limit(MAX_BODY_BYTES)
    }

    /// Like [`new`](Self::new) with the body cap set to `limit`, so a test can prove the cap without
    /// a 32 MiB body. Production always uses [`MAX_BODY_BYTES`].
    pub fn with_limit(limit: usize) -> Self {
        Self { limit }
    }
}

impl Default for MeowNetProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl NetProvider for MeowNetProvider {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let limit = self.limit;
        let url = request.url.to_string();
        // shortcut: one OS thread per request with no pool or concurrency cap, so a page with
        // hundreds of sub-resources spawns hundreds of threads; replace with a bounded worker pool
        // (or async) when a real page shows it.
        let spawned = thread::Builder::new().name("meow-net".into()).spawn({
            let url = url.clone();
            move || match fetch_one(&request, limit) {
                Ok(bytes) => handler.bytes(url, Bytes::from(bytes)),
                Err(err) => {
                    eprintln!("meow-net: dropped {url}: {err}");
                    handler.error(url, err.to_string());
                }
            }
        });
        if let Err(err) = spawned {
            // The handler moved into the closure that never ran, so only the log is left.
            eprintln!("meow-net: dropped {url}: cannot spawn a thread: {err}");
        }
    }
}

fn fetch_one(request: &Request, limit: usize) -> Result<Vec<u8>, NetError> {
    let url = &request.url;
    match url.scheme() {
        "http" | "https" => crate::get(crate::agent(), url.as_str(), limit).map(|l| l.bytes),
        "file" => {
            let path = url.to_file_path().map_err(|()| NetError::Io {
                path: url.to_string(),
                source: std::io::Error::other("not a local file path"),
            })?;
            let path = path.to_string_lossy();
            let size = std::fs::metadata(&*path).map(|m| m.len());
            if size.is_ok_and(|n| n > limit as u64) {
                return Err(NetError::BodyTooLarge {
                    url: url.to_string(),
                    limit,
                });
            }
            crate::read_file(&path)
        }
        other => Err(NetError::Io {
            path: url.to_string(),
            source: std::io::Error::other(format!("unsupported scheme {other}")),
        }),
    }
}
