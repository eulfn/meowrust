//! Blitz's sub-resource loader (R32, D15): stylesheets, images and fonts reach the document through
//! a [`NetProvider`], which this implements on top of [`crate::get_final`] and
//! [`crate::read_file_limited`].

use blitz_traits::net::{Bytes, Method, NetHandler, NetProvider, Request};
use std::sync::mpsc::channel;
use std::thread;

use crate::{MAX_BODY_BYTES, NetError};

/// GETs `http(s)://` URLs through the shared agent, reads `file://` URLs off disk and decodes
/// `data:` URLs. Every request runs on its own thread so the caller (Blitz's document) never blocks
/// on the network.
pub struct MeowNetProvider {
    limit: usize,
    /// `file://` sub-resources are served only for a document that is itself a local file, so a
    /// remote page cannot name `file:///etc/...`.
    allow_file: bool,
    /// The document's URL: sub-resources on its site use the cookie jar, others do not (D30).
    doc_url: Option<String>,
}

impl MeowNetProvider {
    /// A provider for a document at `doc_url` (the URL string the document's `base_url` is built
    /// from): `file://` sub-resources are served only if `doc_url` is itself `file://`.
    pub fn new_for(doc_url: &str) -> Self {
        Self {
            limit: MAX_BODY_BYTES,
            allow_file: has_scheme(doc_url, "file"),
            doc_url: Some(doc_url.to_owned()),
        }
    }

    /// A provider with no document: `file://` sub-resources are refused. Use
    /// [`new_for`](Self::new_for) for a page that may load local sub-resources.
    pub fn new() -> Self {
        Self {
            limit: MAX_BODY_BYTES,
            allow_file: false,
            doc_url: None,
        }
    }

    /// Like [`new_for`](Self::new_for) with the body cap set to `limit`, so a test can prove the cap
    /// without a 32 MiB body. Production always uses [`MAX_BODY_BYTES`].
    pub fn with_limit(doc_url: &str, limit: usize) -> Self {
        Self {
            limit,
            ..Self::new_for(doc_url)
        }
    }
}

impl Default for MeowNetProvider {
    fn default() -> Self {
        Self::new()
    }
}

fn has_scheme(url: &str, scheme: &str) -> bool {
    url.split_once(':')
        .is_some_and(|(s, _)| s.eq_ignore_ascii_case(scheme))
}

impl NetProvider for MeowNetProvider {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let (limit, allow_file) = (self.limit, self.allow_file);
        let doc_url = self.doc_url.clone();
        let url = request.url.to_string();
        // The thread is created first and gets the handler over a channel, so a failed spawn still
        // leaves the handler in hand: Blitz waits on `bytes`/`error` for critical resources.
        let (tx, rx) = channel::<Box<dyn NetHandler>>();
        // shortcut: one OS thread per request with no pool or concurrency cap, so a page with
        // hundreds of sub-resources spawns hundreds of threads; replace with a bounded worker pool
        // (or async) when a real page shows it.
        let spawned = thread::Builder::new()
            .name("meow-net".into())
            .spawn(move || {
                let Ok(handler) = rx.recv() else { return };
                match fetch_one(&request, limit, allow_file, doc_url.as_deref()) {
                    Ok((final_url, bytes)) => handler.bytes(final_url, Bytes::from(bytes)),
                    Err(err) => fail(handler, request.url.to_string(), err.to_string()),
                }
            });
        match spawned {
            Ok(_) => {
                if let Err(unsent) = tx.send(handler) {
                    fail(unsent.0, url, "worker thread ended early".into());
                }
            }
            Err(err) => fail(handler, url, format!("cannot spawn a thread: {err}")),
        }
    }
}

/// Logs one line naming the URL and tells the handler, so Blitz stops waiting on it.
fn fail(handler: Box<dyn NetHandler>, url: String, why: String) {
    eprintln!("meow-net: dropped {url}: {why}");
    handler.error(url, why);
}

/// The `Accept` for a sub-resource. A value the caller already put on the request is what it can do
/// with the bytes — Blitz marks a stylesheet request with `text/css,*/*;q=0.1` — so it is forwarded
/// rather than replaced; anything else is classified by the URL (D52).
fn request_accept<'a>(request: &'a Request, url: &'a str) -> &'a str {
    match request
        .headers
        .get("accept")
        .and_then(|value| value.to_str().ok())
    {
        Some(set) => set,
        None => crate::accept_for_url(url).value(),
    }
}

/// Returns the URL the bytes came from (the final one after redirects) and the bytes.
fn fetch_one(
    request: &Request,
    limit: usize,
    allow_file: bool,
    doc_url: Option<&str>,
) -> Result<(String, Vec<u8>), NetError> {
    let url = &request.url;
    // shortcut: only GET with no body or abort signal (the one header read is `Accept`, which Blitz
    // sets for the kinds it knows); forms and fetch() arrive in M5.
    if request.method != Method::GET {
        return Err(crate::refused(
            url.as_str(),
            format!("method {} is not supported yet", request.method),
        ));
    }
    match url.scheme() {
        "http" | "https" => {
            // First-party sub-resources share the cookie jar; third-party ones get none (D30). `send`
            // re-picks this for every redirect hop and re-checks mixed content on each (S5, D73).
            let first_party =
                doc_url.is_some_and(|doc| crate::site::same_site(Some(doc), url.as_str()));
            let route = match doc_url {
                Some(doc) => crate::Route::for_document(doc),
                None => crate::Route::isolated(),
            };
            let accept = request_accept(request, url.as_str());
            crate::get_final(
                crate::agent(),
                url.as_str(),
                limit,
                Some(first_party),
                accept,
                route,
            )
            .map(|(loaded, final_url)| (final_url, loaded.bytes))
        }
        "file" if allow_file => {
            let path = url
                .to_file_path()
                .map_err(|()| crate::refused(url.as_str(), "not a local file path".into()))?;
            crate::read_file_limited(&path.to_string_lossy(), limit)
                .map(|bytes| (url.to_string(), bytes))
        }
        "file" => Err(crate::refused(
            url.as_str(),
            "file:// sub-resource refused: the document is not a local file".into(),
        )),
        "data" => decode_data_url(url.as_str(), limit).map(|bytes| (url.to_string(), bytes)),
        other => Err(crate::refused(
            url.as_str(),
            format!("unsupported scheme {other}"),
        )),
    }
}

/// Decodes `data:[<mediatype>][;base64],<data>` (RFC 2397): percent-decoding, then base64 if the
/// media type ends in `;base64`. The decoded size is held to `limit`.
fn decode_data_url(url: &str, limit: usize) -> Result<Vec<u8>, NetError> {
    let bad = |why: &str| crate::refused(url, format!("bad data: URL: {why}"));
    let rest = &url["data:".len()..];
    let rest = rest.split('#').next().unwrap_or(rest);
    let (meta, data) = rest.split_once(',').ok_or_else(|| bad("no comma"))?;
    let raw = percent_decode(data);
    let bytes = if meta.to_ascii_lowercase().ends_with(";base64") {
        base64_decode(&raw).ok_or_else(|| bad("invalid base64"))?
    } else {
        raw
    };
    if bytes.len() > limit {
        return Err(NetError::BodyTooLarge {
            url: url.chars().take(64).collect(),
            limit,
        });
    }
    Ok(bytes)
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let (Some(&h), Some(&l)) = (b.get(i + 1), b.get(i + 2))
            && let (Some(h), Some(l)) = (hex(h), hex(l))
        {
            out.push(h << 4 | l);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// Standard-alphabet base64, ASCII whitespace ignored, padding optional.
fn base64_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    let mut padding = false;
    for &c in input {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                padding = true;
                continue;
            }
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        if padding {
            return None; // data after `=`
        }
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (bits < 6).then_some(out) // a lone trailing sextet is not a whole byte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_percent_decode() {
        assert_eq!(base64_decode(b"aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode(b"aGVs bG8").unwrap(), b"hello");
        assert_eq!(base64_decode(b"aGVsbG8=x"), None);
        assert_eq!(base64_decode(b"a"), None);
        assert_eq!(percent_decode("a%20b%zz%4"), b"a b%zz%4");
    }
}
