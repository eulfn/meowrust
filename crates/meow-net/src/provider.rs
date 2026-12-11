//! Blitz's sub-resource loader (R32, D15): stylesheets, images and fonts reach the document through
//! a [`NetProvider`], which this implements on top of [`crate::get_final`] and
//! [`crate::read_file_limited`].

use blitz_traits::net::{Bytes, Method, NetHandler, NetProvider, Request};
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use crate::{MAX_BODY_BYTES, NetError};

/// Most sub-resource requests one document runs at the same time (F4). The rest wait for a slot, so a
/// page with hundreds of `<img>` tags holds at most this many bodies of up to `MAX_BODY_BYTES` at once.
const MAX_CONCURRENT: usize = 8;

/// The most pixels an image may declare (F4): 4096 x 4096. A few KB of PNG can declare 11 000 x 11 000, which
/// decodes to about 480 MB; the header says so before any decoder runs.
pub const MAX_IMAGE_PIXELS: u64 = 4096 * 4096;

/// A counting semaphore: [`Slots::acquire`] blocks while [`MAX_CONCURRENT`] permits are out.
#[derive(Default)]
struct Slots {
    used: Mutex<usize>,
    freed: Condvar,
}

/// A held slot; dropping it frees the slot for the next waiting request.
struct Permit(Arc<Slots>);

impl Slots {
    fn acquire(slots: &Arc<Self>) -> Permit {
        let mut used = slots.used.lock().unwrap_or_else(|e| e.into_inner());
        while *used >= MAX_CONCURRENT {
            used = slots.freed.wait(used).unwrap_or_else(|e| e.into_inner());
        }
        *used += 1;
        Permit(Arc::clone(slots))
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut used = self.0.used.lock().unwrap_or_else(|e| e.into_inner());
        *used -= 1;
        self.0.freed.notify_one();
    }
}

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
    /// The concurrency cap for this document's requests.
    slots: Arc<Slots>,
}

impl MeowNetProvider {
    /// A provider for a document at `doc_url` (the URL string the document's `base_url` is built
    /// from): `file://` sub-resources are served only if `doc_url` is itself `file://`.
    pub fn new_for(doc_url: &str) -> Self {
        Self {
            limit: MAX_BODY_BYTES,
            allow_file: has_scheme(doc_url, "file"),
            doc_url: Some(doc_url.to_owned()),
            slots: Arc::default(),
        }
    }

    /// A provider with no document: `file://` sub-resources are refused. Use
    /// [`new_for`](Self::new_for) for a page that may load local sub-resources.
    pub fn new() -> Self {
        Self {
            limit: MAX_BODY_BYTES,
            allow_file: false,
            doc_url: None,
            slots: Arc::default(),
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
        let slots = Arc::clone(&self.slots);
        // The thread is created first and gets the handler over a channel, so a failed spawn still
        // leaves the handler in hand: Blitz waits on `bytes`/`error` for critical resources.
        let (tx, rx) = channel::<Box<dyn NetHandler>>();
        // shortcut: one OS thread per request, so a page with hundreds of sub-resources still spawns
        // hundreds of threads; they wait on `slots` (F4) before fetching, so only `MAX_CONCURRENT` hold a
        // body at a time. Replace with a bounded worker pool when thread count itself shows up.
        let spawned = thread::Builder::new()
            .name("meow-net".into())
            .spawn(move || {
                let Ok(handler) = rx.recv() else { return };
                // Held until the handler has the bytes, so the cap covers the body in memory too.
                let _slot = Slots::acquire(&slots);
                match fetch_one(&request, limit, allow_file, doc_url.as_deref()) {
                    Ok((final_url, bytes)) => match oversized_image(&bytes) {
                        Some((w, h)) => fail(
                            handler,
                            final_url,
                            format!(
                                "image is {w} x {h} pixels, over the {MAX_IMAGE_PIXELS} pixel limit"
                            ),
                        ),
                        None => handler.bytes(final_url, Bytes::from(bytes)),
                    },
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

/// The declared size of a PNG, GIF, JPEG or WebP (VP8X, VP8L or VP8) when it is over
/// [`MAX_IMAGE_PIXELS`], read from the header alone, before any decoder allocates for it. `None` for
/// anything else, including an image whose header is too short to hold a size.
pub fn oversized_image(bytes: &[u8]) -> Option<(u32, u32)> {
    let (w, h) = image_size(bytes)?;
    (u64::from(w) * u64::from(h) > MAX_IMAGE_PIXELS).then_some((w, h))
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() >= 24 && b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(&b[16..20]), be32(&b[20..24])));
    }
    if b.len() >= 10 && (b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        return Some(gif_size(b));
    }
    // WebP has three chunk kinds. VP8X stores 24-bit dim-1 values at 24/27; VP8L packs two
    // 14-bit dim-1 values into a u32 after its 0x2F signature; VP8 (lossy) puts two 14-bit
    // dimensions after the 0x9d 0x01 0x2a start code. All three can be declared by a tiny file,
    // so read them before the decoder allocates (D105, image::Limits default is 512 MiB).
    if b.len() >= 16 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        match &b[12..16] {
            b"VP8X" if b.len() >= 30 => {
                let dim = |i: usize| 1 + u32::from_le_bytes([b[i], b[i + 1], b[i + 2], 0]);
                return Some((dim(24), dim(27)));
            }
            b"VP8L" if b.len() >= 25 && b[20] == 0x2F => {
                let packed = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
                return Some(((packed & 0x3FFF) + 1, ((packed >> 14) & 0x3FFF) + 1));
            }
            b"VP8 " if b.len() >= 30 && b[23..26] == [0x9D, 0x01, 0x2A] => {
                let dim = |i: usize| u32::from(u16::from_le_bytes([b[i], b[i + 1]])) & 0x3FFF;
                return Some((dim(26), dim(28)));
            }
            _ => {}
        }
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        return jpeg_size(b);
    }
    None
}

/// The size a GIF will allocate for: the larger, by area, of its logical screen and its first image's
/// frame. image 0.25's decoder sizes its buffer by the frame, so a 1x1 screen with a 65535x65535 frame
/// would otherwise pass the header check. Walks the blocks after the header (global colour table,
/// extensions and their sub-blocks) to the first image descriptor `0x2C`, never indexing past the end;
/// anything it cannot follow leaves the screen size, which is what the decoder will see for a bad file.
fn gif_size(b: &[u8]) -> (u32, u32) {
    let le = |i: usize| u32::from(u16::from_le_bytes([b[i], b[i + 1]]));
    let screen = (le(6), le(8));
    let frame = first_gif_frame(b);
    match frame {
        Some((w, h)) if u64::from(w) * u64::from(h) > u64::from(screen.0) * u64::from(screen.1) => {
            (w, h)
        }
        _ => screen,
    }
}

/// The width and height in the first image descriptor of the GIF in `b` (at least 10 bytes, GIF header).
fn first_gif_frame(b: &[u8]) -> Option<(u32, u32)> {
    let packed = *b.get(10)?;
    let mut i = 13;
    if packed & 0x80 != 0 {
        i += 3 << ((packed & 7) + 1);
    }
    while let Some(&block) = b.get(i) {
        match block {
            0x2C => {
                let d = b.get(i + 5..i + 9)?;
                let w = u32::from(u16::from_le_bytes([d[0], d[1]]));
                let h = u32::from(u16::from_le_bytes([d[2], d[3]]));
                return Some((w, h));
            }
            0x21 => {
                // Extension: introducer, label, then sub-blocks (length byte, data) up to a zero length.
                i += 2;
                loop {
                    let len = usize::from(*b.get(i)?);
                    i += 1 + len;
                    if len == 0 {
                        break;
                    }
                }
            }
            _ => return None,
        }
    }
    None
}

/// Walks the JPEG's marker segments to the first start-of-frame, which holds the height and width.
fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = b[i + 1];
        match marker {
            0xFF => i += 1,
            // Standalone markers carry no length.
            0x01 | 0xD0..=0xD8 => i += 2,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                let frame = b.get(i + 5..i + 9)?;
                let height = u32::from(u16::from_be_bytes([frame[0], frame[1]]));
                let width = u32::from(u16::from_be_bytes([frame[2], frame[3]]));
                return Some((width, height));
            }
            _ => {
                let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
                if len < 2 {
                    return None;
                }
                i += 2 + len;
            }
        }
    }
    None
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

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend_from_slice(&width.to_be_bytes());
        b.extend_from_slice(&height.to_be_bytes());
        b
    }

    #[test]
    fn a_header_that_declares_too_many_pixels_is_refused_before_decoding() {
        assert_eq!(
            oversized_image(&png(11_000, 11_000)),
            Some((11_000, 11_000))
        );
        assert_eq!(
            oversized_image(&png(4096, 4096)),
            None,
            "the limit itself is allowed"
        );
        assert_eq!(oversized_image(&png(100, 100)), None);

        let gif = |w: u16, h: u16| {
            let mut b = b"GIF89a".to_vec();
            b.extend_from_slice(&w.to_le_bytes());
            b.extend_from_slice(&h.to_le_bytes());
            b
        };
        assert_eq!(
            oversized_image(&gif(60_000, 60_000)),
            Some((60_000, 60_000))
        );
        assert_eq!(oversized_image(&gif(16, 16)), None);

        // A JPEG: SOI, an APP0 segment to skip, then SOF0 with height 9000 and width 9000.
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00];
        jpeg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        jpeg.extend_from_slice(&9000u16.to_be_bytes());
        jpeg.extend_from_slice(&9000u16.to_be_bytes());
        jpeg.extend_from_slice(&[0x01, 0x01, 0x11, 0x00]);
        assert_eq!(oversized_image(&jpeg), Some((9000, 9000)));

        // Not an image, and a truncated one, are left alone for the decoder to judge.
        assert_eq!(oversized_image(b"<html>"), None);
        assert_eq!(oversized_image(&png(1, 1)[..10]), None);
        assert_eq!(oversized_image(&[0xFF, 0xD8, 0xFF]), None);
    }

    #[test]
    fn a_ninth_request_waits_for_a_slot() {
        let slots = Arc::new(Slots::default());
        let held: Vec<Permit> = (0..MAX_CONCURRENT)
            .map(|_| Slots::acquire(&slots))
            .collect();
        let (tx, rx) = channel();
        let waiter = {
            let slots = Arc::clone(&slots);
            thread::spawn(move || {
                let _slot = Slots::acquire(&slots);
                tx.send(()).unwrap();
            })
        };
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(200))
                .is_err(),
            "the ninth request ran while eight were out"
        );
        drop(held);
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .expect("a freed slot lets it run");
        waiter.join().unwrap();
    }
}
