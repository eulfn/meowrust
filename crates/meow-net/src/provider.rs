//! Blitz's sub-resource loader (R32, D15): stylesheets, images and fonts reach the document through
//! a [`NetProvider`], which this implements on top of [`crate::get_final`] and
//! [`crate::read_file_limited`].

use blitz_traits::net::{Bytes, Method, NetHandler, NetProvider, Request, Url};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use crate::{MAX_BODY_BYTES, NetError, ReferrerPolicy, ScriptPolicy};

/// Most sub-resource requests one document runs at the same time (F4). The rest wait for a slot, so a
/// page with hundreds of `<img>` tags holds at most this many bodies of up to `MAX_BODY_BYTES` at once.
const MAX_CONCURRENT: usize = 8;

/// The most pixels an image may declare (F4): 4096 x 4096. A few KB of PNG can declare 11 000 x 11 000, which
/// decodes to about 480 MB; the header says so before any decoder runs.
pub const MAX_IMAGE_PIXELS: u64 = 4096 * 4096;

/// All the images one document may hold at once (D163): 128 Mpx of RGBA is 512 MiB. Blitz keeps
/// every decoded image for the document's life, keyed by URL, so distinct query strings on one small
/// PNG would otherwise add up to gigabytes.
pub const MAX_IMAGE_PIXELS_PER_DOCUMENT: u64 = 128 * 1024 * 1024;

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
    /// Pixels of images already admitted for this document, never released: Blitz holds each one
    /// in the document's image cache until the document goes away (D163).
    image_pixels: Arc<AtomicU64>,
    image_budget: u64,
    /// `file://` sub-resources are served only for a document that is itself a local file, so a
    /// remote page cannot name `file:///etc/...`.
    allow_file: bool,
    /// The document's URL: sub-resources on its site use the cookie jar, others do not (D30).
    doc_url: Option<String>,
    /// The response's `Content-Security-Policy`, when it carried one: `img-src` holds the images the
    /// document names, `style-src` its linked stylesheets and `font-src` the fonts they name, so a
    /// tracking pixel, a foreign sheet or a font under a `'none'` list is refused before the request.
    policy: Option<ScriptPolicy>,
    /// The concurrency cap for this document's requests.
    slots: Arc<Slots>,
}

impl MeowNetProvider {
    /// A provider for a document at `doc_url` (the URL string the document's `base_url` is built
    /// from): `file://` sub-resources are served only if `doc_url` is itself `file://`.
    pub fn new_for(doc_url: &str) -> Self {
        Self {
            limit: MAX_BODY_BYTES,
            image_pixels: Arc::default(),
            image_budget: MAX_IMAGE_PIXELS_PER_DOCUMENT,
            allow_file: has_scheme(doc_url, "file"),
            doc_url: Some(doc_url.to_owned()),
            policy: None,
            slots: Arc::default(),
        }
    }

    /// [`new_for`](Self::new_for) under the document's `Content-Security-Policy`: `img-src`, `style-src`
    /// and `font-src` (each falling back to `default-src`) then decide which images, linked
    /// stylesheets and fonts the document may fetch.
    pub fn with_policy(doc_url: &str, policy: Option<ScriptPolicy>) -> Self {
        Self {
            policy,
            ..Self::new_for(doc_url)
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

    /// Like [`new_for`](Self::new_for) with the document's image budget set to `budget` pixels, so a
    /// test can prove the cap without loading 128 Mpx of images. Production always uses
    /// [`MAX_IMAGE_PIXELS_PER_DOCUMENT`].
    pub fn with_image_budget(doc_url: &str, budget: u64) -> Self {
        Self {
            image_budget: budget,
            ..Self::new_for(doc_url)
        }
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
        // `img-src`: a refused image is answered here, before a thread or a request, so a tracking
        // pixel never learns the page's address and never carries the site's cookies.
        let image = self.policy.is_some() && is_image_request(&request, &url);
        // `style-src`: a refused stylesheet is answered here too — the other site never learns the
        // page's address and no thread or request is spent on it.
        let sheet = self.policy.is_some() && is_stylesheet_request(&request, &url);
        // `font-src`: a font a stylesheet names is answered here as an image is, so a site the
        // page's policy refuses never learns the page asked for its font.
        let font = self.policy.is_some() && is_font_request(&request, &url);
        // `frame-src`: a refused `<iframe>` document is answered here too — the other site never
        // learns the page's address and no thread or request is spent on it.
        let frame = self.policy.is_some() && is_frame_request(&request, &url);
        if let Some(policy) = self.policy.as_ref()
            && image
            && !policy.allows_image(self.doc_url.as_deref().unwrap_or_default(), &url)
        {
            fail(handler, url, "refused by the page's img-src".into());
            return;
        }
        if let Some(policy) = self.policy.as_ref()
            && sheet
            && !policy.allows_stylesheet(self.doc_url.as_deref().unwrap_or_default(), &url)
        {
            fail(handler, url, "refused by the page's style-src".into());
            return;
        }
        if let Some(policy) = self.policy.as_ref()
            && font
            && !policy.allows_font(self.doc_url.as_deref().unwrap_or_default(), &url)
        {
            fail(handler, url, "refused by the page's font-src".into());
            return;
        }
        if let Some(policy) = self.policy.as_ref()
            && frame
            && !policy.allows_frame(self.doc_url.as_deref().unwrap_or_default(), &url)
        {
            fail(handler, url, "refused by the page's frame-src".into());
            return;
        }
        // The policy travels with the image, stylesheet, font or frame request so every redirect hop
        // can be judged too.
        let image_policy = self.policy.clone().filter(|_| image);
        let style_policy = self.policy.clone().filter(|_| sheet);
        let font_policy = self.policy.clone().filter(|_| font);
        let frame_policy = self.policy.clone().filter(|_| frame);
        let referrer = self
            .policy
            .as_ref()
            .map_or_else(ReferrerPolicy::default, ScriptPolicy::referrer);
        let slots = Arc::clone(&self.slots);
        let image_pixels = Arc::clone(&self.image_pixels);
        let image_budget = self.image_budget;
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
                // The policies are borrowed here, inside the thread that owns them, so every redirect
                // hop below is judged by the page's own `img-src`, `style-src`, `font-src` or
                // `frame-src`.
                let hops = Hops {
                    image: image_policy.as_ref(),
                    style: style_policy.as_ref(),
                    font: font_policy.as_ref(),
                    frame: frame_policy.as_ref(),
                    referrer,
                };
                // The URL the page named is what gets fetched, so a path proxy keeps its request. A
                // stylesheet's root-path absolute URL — `url(/https://static.files.bbci.co.uk/…/x.woff2)`
                // — reaches BBC's server as `https://www.bbc.com/https://static…` and 404s there, so a
                // 404 from the named URL retries the URL inside its path. The fallback is a compatibility
                // repair, not a policy: it grants nothing the page could not ask for by naming that URL
                // outright, and every later step (cookies, mixed content, HSTS, redirects) runs on
                // whichever URL the request it answers went to.
                let mut result = fetch_one(
                    &request,
                    &request.url,
                    limit,
                    allow_file,
                    doc_url.as_deref(),
                    hops,
                );
                if matches!(result, Err(NetError::Status { status: 404, .. }))
                    && let Some(inner) = repair_root_absolute(&request.url)
                {
                    result = fetch_one(
                        &request,
                        &inner,
                        limit,
                        allow_file,
                        doc_url.as_deref(),
                        hops,
                    );
                }
                match result {
                    Ok((final_url, bytes)) => match image_size(&bytes) {
                        Some((w, h)) => {
                            let pixels = u64::from(w) * u64::from(h);
                            if pixels > MAX_IMAGE_PIXELS {
                                fail(
                                    handler,
                                    final_url,
                                    format!(
                                        "image is {w} x {h} pixels, over the {MAX_IMAGE_PIXELS} pixel limit"
                                    ),
                                );
                            } else if admit_image(&image_pixels, image_budget, pixels) {
                                handler.bytes(final_url, Bytes::from(bytes));
                            } else {
                                fail(
                                    handler,
                                    final_url,
                                    format!(
                                        "image is {w} x {h} pixels, over the document's {image_budget} pixel budget"
                                    ),
                                );
                            }
                        }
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

/// Charges one admitted image to the document. Fails without charging when the sum would pass the
/// budget; the compare-exchange keeps concurrent requests from both spending the same pixels.
fn admit_image(used: &AtomicU64, budget: u64, pixels: u64) -> bool {
    let mut current = used.load(Ordering::Relaxed);
    loop {
        if current.saturating_add(pixels) > budget {
            return false;
        }
        match used.compare_exchange_weak(
            current,
            current + pixels,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return true,
            Err(seen) => current = seen,
        }
    }
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// The declared size only when one image is over [`MAX_IMAGE_PIXELS`] (D105); kept for the format
/// tests. The provider uses [`image_size`] directly so it can also charge the document budget.
pub fn oversized_image(bytes: &[u8]) -> Option<(u32, u32)> {
    let (w, h) = image_size(bytes)?;
    (u64::from(w) * u64::from(h) > MAX_IMAGE_PIXELS).then_some((w, h))
}

/// The declared size of a PNG, GIF, JPEG or WebP from its header alone, before any decoder
/// allocates for it. `None` for anything else, including a header too short to hold a size.
pub fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() >= 24 && b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(&b[16..20]), be32(&b[20..24])));
    }
    if b.len() >= 10 && (b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        return gif_size(b);
    }
    // WebP has three chunk kinds. VP8X stores 24-bit dim-1 values at 24/27; VP8L packs two
    // 14-bit dim-1 values into a u32 after its 0x2F signature; VP8 (lossy) puts two 14-bit
    // dimensions after the 0x9d 0x01 0x2a start code. All three can be declared by a tiny file,
    // so read them before the decoder allocates (D105, image::Limits default is 512 MiB).
    // An animated WebP needs no per-frame read, unlike a GIF: its ANMF frames must lie inside the
    // VP8X canvas this reads, or `image-webp` refuses the file (`FrameOutsideImage`,
    // image-webp-0.2.5 `decoder.rs:780-781`), so the canvas covers every frame's own buffer.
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

/// The largest frame the GIF declares, or its logical screen, whichever holds more pixels, from the
/// structure alone. A frame that matches the screen is decoded into the screen-sized buffer, but a
/// frame that does not (`image` `codecs/gif.rs:164-176`) gets its own buffer of `frame.width` times
/// `frame.height` times four bytes, and `image` builds this decoder with `Limits::no_limits`, so the
/// frame dimensions must be read here or a tiny file can ask for gigabytes. Walks past the logical
/// screen descriptor, the global colour table and one block at a time (image descriptors 0x2C,
/// extensions 0x21, trailer 0x3B), each block's sub-blocks skipped by their length bytes; a
/// malformed tail stops the walk and leaves what was found.
fn gif_size(b: &[u8]) -> Option<(u32, u32)> {
    let dim = |at: usize| u32::from(u16::from_le_bytes([b[at], b[at + 1]]));
    let mut best = (dim(6), dim(8)); // the logical screen, at 6/8 after the 6-byte header
    if b.len() < 13 {
        return Some(best);
    }
    // Past the logical screen descriptor (13) and the global colour table, when the flag at 10 says
    // there is one: `3 * 2^(size+1)` bytes.
    let mut at = 13;
    if b[10] & 0x80 != 0 {
        at += 3 * (1usize << ((b[10] & 0x07) + 1));
    }
    while at < b.len() {
        match b[at] {
            // Image descriptor: left, top, width, height (8), packed (1), then the frame's LZW data.
            0x2C if at + 10 <= b.len() => {
                let frame = (dim(at + 5), dim(at + 7));
                if u64::from(frame.0) * u64::from(frame.1) > u64::from(best.0) * u64::from(best.1) {
                    best = frame;
                }
                let packed = b[at + 9];
                let mut next = at + 10;
                if packed & 0x80 != 0 {
                    next += 3 * (1usize << ((packed & 0x07) + 1));
                }
                next += 1; // LZW minimum code size
                at = skip_sub_blocks(b, next);
            }
            // An extension, then its label byte, then sub-blocks.
            0x21 if at + 2 <= b.len() => at = skip_sub_blocks(b, at + 2),
            0x3B => break, // trailer
            _ => break,    // padding, block terminator or malformed: nothing more to read
        }
    }
    Some(best)
}

/// Past the GIF sub-blocks that start at `at` (a length byte, its data, …) and the terminating 0x00.
/// `b.len()` when the last block is truncated, so the caller's walk simply ends.
fn skip_sub_blocks(b: &[u8], mut at: usize) -> usize {
    while at < b.len() {
        let len = usize::from(b[at]);
        if len == 0 {
            return at + 1;
        }
        match at.checked_add(1 + len) {
            Some(end) if end <= b.len() => at = end,
            _ => return b.len(),
        }
    }
    at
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

/// Logs one line naming the URL and tells the handler, so Blitz stops waiting on it. A `data:` URL
/// carries its payload in the URL itself, so the line names a prefix of it: a refusal must not be
/// the one place a page can put arbitrary bytes into the shell's stderr.
fn fail(handler: Box<dyn NetHandler>, url: String, why: String) {
    eprintln!("meow-net: dropped {}: {why}", shown_url(&url));
    handler.error(url, why);
}

/// The URL a log line may show: a `data:` URL by its first [`SHOWN_DATA_URL_CHARS`] characters, every
/// other URL whole.
fn shown_url(url: &str) -> String {
    if has_scheme(url, "data") {
        url.chars().take(SHOWN_DATA_URL_CHARS).collect()
    } else {
        url.to_owned()
    }
}

/// How much of a `data:` URL a log line names; the same prefix `decode_data_url`'s errors carry.
const SHOWN_DATA_URL_CHARS: usize = 64;

/// Whether a sub-resource request is an image. The vendored blitz-dom marks every request an `<img>`
/// or a CSS image makes with an image `Accept` (The image requests are marked as images), so any URL
/// such a request names, a `data:` URL of any media type included, faces `img-src`. A request without
/// that mark falls back to the extension or the `data:image/` media type, through the same
/// `request_accept` the request itself is sent with, and an untyped `data:` URL to what its payload
/// sniffs as: an inlined font or iframe does not sniff as an image.
fn is_image_request(request: &Request, url: &str) -> bool {
    let accept = request_accept(request, url);
    url.get(..11)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:image/"))
        || accept.starts_with("image/")
        || (accept == "*/*" && has_scheme(url, "data") && data_payload_is_image(url))
}

/// The `Accept` blitz-dom 0.3.0-beta.7 stamps on a `<link rel=stylesheet>` (or an `@import`) request:
/// Fetch's default for a request with the "style" destination, and the only thing that tells a
/// stylesheet apart from the page's other sub-resources at the provider.
const STYLESHEET_ACCEPT: &str = "text/css,*/*;q=0.1";

/// Whether a sub-resource request is a linked stylesheet: Blitz marks one with
/// [`STYLESHEET_ACCEPT`], read through the same `request_accept` the request is sent with.
fn is_stylesheet_request(request: &Request, url: &str) -> bool {
    request_accept(request, url) == STYLESHEET_ACCEPT
}

/// The `Accept` vendor/blitz-dom stamps on a request for an `@font-face`'s font
/// (`font_request`): Fetch's default for a request with the "font" destination, and the only thing
/// that tells a font apart from an image, a stylesheet or any other sub-resource at the provider. A
/// font whose URL names no extension (a CDN's `/abc`), or a `data:font/…` face, is a font here
/// because Blitz marked it, not because the URL looks like one.
const FONT_ACCEPT: &str = "font/*,*/*;q=0.8";

/// Whether a sub-resource request is a font a stylesheet names: Blitz marks one with
/// [`FONT_ACCEPT`], read through the same `request_accept` the request is sent with.
fn is_font_request(request: &Request, url: &str) -> bool {
    request_accept(request, url) == FONT_ACCEPT
}

/// The `Accept` vendor/blitz-dom stamps on an `<iframe>`'s document request (`frame_request`):
/// Fetch's default for a request with the "frame" destination, and the only thing that tells a frame
/// apart from an image, a font, a stylesheet or another sub-resource at the provider. A frame served
/// from a path with no extension is a frame here because Blitz marked it, not because the URL looks
/// like one.
const FRAME_ACCEPT: &str = "text/html,*/*;q=0.8";

/// Whether a sub-resource request is an `<iframe>`'s document: Blitz marks one with [`FRAME_ACCEPT`],
/// read through the same `request_accept` the request is sent with.
fn is_frame_request(request: &Request, url: &str) -> bool {
    request_accept(request, url) == FRAME_ACCEPT
}

/// Whether a `data:` URL that declares no image type carries an image, decided by the payload's
/// first bytes the way a browser sniffs a response. Blitz's image decoder sniffs the bytes, not the
/// declared media type, so a `text/plain` PNG still renders as an image and must face `img-src`. An
/// iframe's `text/html` and a font's `font/*` are not images whatever their bytes, so they stay out.
fn data_payload_is_image(url: &str) -> bool {
    let rest = url.get("data:".len()..).unwrap_or_default();
    let rest = rest.split('#').next().unwrap_or(rest);
    let Some((meta, payload)) = rest.split_once(',') else {
        return false;
    };
    let media = meta
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if media.starts_with("font/") || media == "text/html" || media == "application/xhtml+xml" {
        return false;
    }
    sniffs_as_image(&payload_head(meta, payload))
}

/// How much of a `data:` payload is decoded for the sniff: the base64 branch reads the payload until
/// it has 24 base64 characters (18 bytes), however much whitespace or percent-escaping precedes them;
/// the raw branch reads up to 48 percent-encoded bytes after any leading whitespace. A page's payload
/// can be megabytes, and the signature is at the front.
const SNIFF_BASE64_CHARS: usize = 24;
const SNIFF_RAW_BYTES: usize = 48;

/// The decoded first bytes of a `data:` payload, sliced as bytes so no truncation can land inside a
/// character. The payload is percent-decoded as `decode_data_url` does it, one byte at a time and
/// only as far as the window needs: a `%69`-escaped PNG must sniff the same here as it renders
/// there, and a page's multi-megabyte payload must not be copied whole on the caller's thread.
/// Leading whitespace is skipped before the raw window fills, because the decoder ignores it and
/// `sniffs_as_image` trims it: padding must not push the signature out of what the sniff sees. A
/// prefix that fails to decode is empty, and so sniffs as no image: Blitz could not have decoded it
/// as one either.
fn payload_head(meta: &str, payload: &str) -> Vec<u8> {
    let bytes = payload.as_bytes();
    if meta.to_ascii_lowercase().ends_with(";base64") {
        let mut chars = Vec::with_capacity(SNIFF_BASE64_CHARS);
        let mut at = 0;
        while at < bytes.len() && chars.len() < SNIFF_BASE64_CHARS {
            let (byte, used) = percent_byte(&bytes[at..]);
            at += used;
            if !byte.is_ascii_whitespace() {
                chars.push(byte);
            }
        }
        let whole = chars.len() - chars.len() % 4;
        base64_decode(&chars[..whole]).unwrap_or_default()
    } else {
        // Leading whitespace may outlast the fixed window, so it is skipped rather than kept; one space
        // stands in for all of it, so a magic number behind it does not sniff as one (the decoder sees
        // the whitespace) while a text shape (`<svg`) still does.
        let mut head = Vec::with_capacity(SNIFF_RAW_BYTES + 1);
        let mut at = 0;
        let mut skipped = false;
        while at < bytes.len() && head.len() < SNIFF_RAW_BYTES {
            let (byte, used) = percent_byte(&bytes[at..]);
            at += used;
            if head.is_empty() && byte.is_ascii_whitespace() {
                skipped = true;
                continue;
            }
            head.push(byte);
        }
        if skipped {
            head.insert(0, b' ');
        }
        head
    }
}

/// The signatures that make bytes an image when nothing declares a type: PNG, JPEG, GIF, BMP, ICO,
/// WebP, AVIF, and the text shapes only an image decoder reads. A woff2 (`wOF2`) or an HTML
/// fragment (`<p>`) is not one.
fn sniffs_as_image(head: &[u8]) -> bool {
    let magic = |signature: &[u8]| head.starts_with(signature);
    let text = head.trim_ascii_start();
    magic(b"\x89PNG")
        || magic(b"\xFF\xD8\xFF")
        || magic(b"GIF8")
        || magic(b"BM")
        || magic(b"\0\0\x01\0")
        || (head.len() >= 12 && magic(b"RIFF") && &head[8..12] == b"WEBP")
        || (head.len() >= 8 && &head[4..8] == b"ftyp")
        || text.starts_with(b"<svg")
        || text.starts_with(b"<?xml")
        || text.starts_with(b"<!--")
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

/// The page's policies for the sub-resource kinds whose every redirect hop is judged: `img-src`,
/// `style-src`, `font-src` and `frame-src`. A `None` is a page that named no directive of that kind,
/// or a request of another kind.
#[derive(Clone, Copy, Default)]
struct Hops<'a> {
    image: Option<&'a ScriptPolicy>,
    style: Option<&'a ScriptPolicy>,
    font: Option<&'a ScriptPolicy>,
    frame: Option<&'a ScriptPolicy>,
    /// The page's `Referrer-Policy`, for a request of any kind.
    referrer: ReferrerPolicy,
}

/// Returns the URL the bytes came from (the final one after redirects) and the bytes. An image request
/// carries the page's `img-src` policy, a linked stylesheet its `style-src`, a font its `font-src` and
/// a frame its `frame-src`, judged on every redirect hop.
fn fetch_one(
    request: &Request,
    url: &Url,
    limit: usize,
    allow_file: bool,
    doc_url: Option<&str>,
    hops: Hops<'_>,
) -> Result<(String, Vec<u8>), NetError> {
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
            let mut route = match doc_url {
                Some(doc) => crate::Route::for_document(doc),
                None => crate::Route::isolated(),
            };
            if let Some(policy) = hops.image
                && let Some(doc) = doc_url
            {
                // An image is judged by `img-src` on every hop, so a redirect cannot carry it to a
                // URL the page could not have named.
                route = crate::Route::for_image(doc, policy);
            } else if let Some(policy) = hops.style
                && let Some(doc) = doc_url
            {
                // A linked stylesheet is judged by `style-src` on every hop in the same way; Blitz's
                // stylesheet `Accept` is neither an image's nor `*/*`, so a request is one or the other.
                route = crate::Route::for_stylesheet(doc, policy);
            } else if let Some(policy) = hops.font
                && let Some(doc) = doc_url
            {
                // A font is judged by `font-src` on every hop in the same way, so a redirect cannot
                // carry it to a URL the page could not have named.
                route = crate::Route::for_font(doc, policy);
            } else if let Some(policy) = hops.frame
                && let Some(doc) = doc_url
            {
                // A frame is judged by `frame-src` on every hop in the same way, so a redirect cannot
                // carry it to a URL the page could not have named.
                route = crate::Route::for_frame(doc, policy);
            }
            route.referrer_policy = hops.referrer;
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

/// `Some(inner)` when `url` is a root path whose first segment is itself an absolute `http(s)` URL —
/// `/https://host/x` → `https://host/x` — the shape a broken stylesheet ships. The query moves to the
/// inner URL when the inner one has none of its own; a fragment on the outer URL is dropped by the
/// parse, as it never names the resource. `None` for every other URL, so the common path is untouched.
pub fn repair_root_absolute(url: &Url) -> Option<Url> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let inner = url.path().strip_prefix('/')?;
    if !(inner.starts_with("http://") || inner.starts_with("https://")) {
        return None;
    }
    let mut fixed = Url::parse(inner).ok()?;
    if fixed.query().is_none() {
        fixed.set_query(url.query());
    }
    Some(fixed)
}

/// Decodes `data:[<mediatype>][;base64],<data>` (RFC 2397): percent-decoding, then base64 if the
/// media type ends in `;base64`. The decoded size is held to `limit`, and the encoded length is
/// checked against it first, so an oversized body is refused without being decoded. Public because
/// the shell's document loader reads a `data:` document through this same decoder, with the same cap.
pub fn decode_data_url(url: &str, limit: usize) -> Result<Vec<u8>, NetError> {
    // The error names a prefix of the URL, not the whole one: a data: URL carries its payload in it.
    let bad = |why: &str| {
        crate::refused(
            &url.chars().take(64).collect::<String>(),
            format!("bad data: URL: {why}"),
        )
    };
    let too_large = || NetError::BodyTooLarge {
        url: url.chars().take(64).collect(),
        limit,
    };
    let rest = &url["data:".len()..];
    let rest = rest.split('#').next().unwrap_or(rest);
    let (meta, data) = rest.split_once(',').ok_or_else(|| bad("no comma"))?;
    // Base64 turns four characters into at most three bytes; percent-decoding never grows a byte,
    // so these are the sizes the decoders can produce. Refusing from them keeps a huge body from
    // being copied only to be thrown away. The bound is strict: an escaped body whose decoded size
    // would fit is refused too, which is the safe side.
    let base64 = meta.to_ascii_lowercase().ends_with(";base64");
    let bound = if base64 {
        data.len() / 4 * 3
    } else {
        data.len()
    };
    if bound > limit {
        return Err(too_large());
    }
    let raw = percent_decode(data.as_bytes());
    let bytes = if base64 {
        base64_decode(&raw).ok_or_else(|| bad("invalid base64"))?
    } else {
        raw
    };
    if bytes.len() > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

fn percent_decode(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut at = 0;
    while at < b.len() {
        let (byte, used) = percent_byte(&b[at..]);
        out.push(byte);
        at += used;
    }
    out
}

/// One decoded byte and how many input bytes it used: a valid `%XX` is three, anything else one.
fn percent_byte(b: &[u8]) -> (u8, usize) {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    if b[0] == b'%'
        && let (Some(&h), Some(&l)) = (b.get(1), b.get(2))
        && let (Some(h), Some(l)) = (hex(h), hex(l))
    {
        return (h << 4 | l, 3);
    }
    (b[0], 1)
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
        assert_eq!(percent_decode(b"a%20b%zz%4"), b"a b%zz%4");
    }

    /// The body's limit is judged from its encoded length, before the decode: a body whose escapes
    /// make it longer than the limit is refused even when the bytes it decodes to would fit, so a
    /// huge `data:` URL is never copied whole just to be thrown away. The payload's own length is
    /// the bound for percent-encoding and three quarters of it for base64.
    #[test]
    fn an_over_limit_data_body_is_refused_from_its_encoded_length() {
        // Two bytes decode, six are encoded: over a limit of four that the decoded body fits.
        assert!(matches!(
            decode_data_url("data:,%41%42", 4),
            Err(NetError::BodyTooLarge { .. })
        ));
        // A big percent body is refused off its length, not after decoding a megabyte of it.
        let body = "%41".repeat(1 << 20);
        assert!(matches!(
            decode_data_url(&format!("data:,{body}"), 1 << 20),
            Err(NetError::BodyTooLarge { .. })
        ));
        // Base64 decodes four characters to three bytes, so a body of four over a limit of two is
        // refused before the decode.
        assert!(matches!(
            decode_data_url("data:;base64,QUJD", 2),
            Err(NetError::BodyTooLarge { .. })
        ));
        // Whitespace is part of the encoded length too: a padded body over the limit is refused
        // from its length even though it decodes to three bytes.
        let padded = format!("data:;base64,{}{}", " ".repeat(100), "QUJD");
        assert!(matches!(
            decode_data_url(&padded, 10),
            Err(NetError::BodyTooLarge { .. })
        ));
    }

    /// The image shapes a browser sniffs out of bytes that name no type, and the ones that are not
    /// images: a woff2 header and an HTML fragment are what an inlined font and iframe carry.
    #[test]
    fn the_sniff_names_the_image_shapes() {
        for head in [
            &b"\x89PNG\r\n\x1a\n"[..],
            b"\xFF\xD8\xFF\xE0",
            b"GIF89a",
            b"BM\0\0",
            b"\0\0\x01\0",
            b"RIFF\0\0\0\0WEBPVP8 ",
            b"\0\0\0\0ftypavif",
            b" \r\n<svg xmlns=",
            b"<?xml version=",
            b"<!-- script -->",
        ] {
            assert!(sniffs_as_image(head), "{head:?}");
        }
        for head in [&b"wOF2\0\x01\0\0"[..], b"<p>hi", b"body{}", b""] {
            assert!(!sniffs_as_image(head), "{head:?}");
        }
    }

    /// The sniff and the decoder that feeds Blitz must answer the same question for a `data:` URL:
    /// `img-src` is judged on the sniff, and Blitz renders what `decode_data_url` hands it, so the two
    /// may never disagree. Padding in front of the signature is the shape that hides an image from one
    /// and not the other, because the decoder skips whitespace and percent-escapes and the sniff reads
    /// a prefix. Every row here is a URL whose payload the decoder turns into an image (or does not).
    #[test]
    fn the_sniff_matches_the_decoder_through_padding() {
        for url in [
            "data:;base64,iVBORw0KGgo=".to_owned(),
            format!("data:;base64,{}iVBORw0KGgo=", " ".repeat(48)),
            format!("data:;base64,{}iVBORw0KGgo=", "%20".repeat(16)),
            format!("data:;base64,{}iVBORw0KGgo=", "%0A".repeat(16)),
            format!(
                "data:;base64,{}{}iVBORw0KGgo=",
                " ".repeat(30),
                "%20".repeat(20)
            ),
            "data:;base64,%69VBORw0KGgo=".to_owned(),
            format!("data:text/plain;base64,{}R0lGODlh", "%20".repeat(16)),
            "data:text/plain,%89PNG%0D%0A%1A%0A".to_owned(),
            "data:text/plain,%0A%0A<svg xmlns=\"http://www.w3.org/2000/svg\">".to_owned(),
            "data:,<svg xmlns=\"http://www.w3.org/2000/svg\">".to_owned(),
            // Whitespace in front of the SVG outlasts the sniff's fixed window: the decoder skips
            // all of it, so the sniff must too, or `img-src` never sees the image.
            format!(
                "data:,{}<svg xmlns=\"http://www.w3.org/2000/svg\">",
                " ".repeat(48)
            ),
            format!(
                "data:,{}<svg xmlns=\"http://www.w3.org/2000/svg\">",
                "%20".repeat(16)
            ),
            "data:text/html,%3Cp%3Ehi".to_owned(),
            // A magic number behind whitespace is not one: the decoded bytes start with the space, so
            // no image decoder takes them, and the sniff must not call them an image either.
            "data:, BM6%00%00%00%00".to_owned(),
            "data:,%20%89PNG%0D%0A%1A%0A".to_owned(),
        ] {
            let decoded = decode_data_url(&url, usize::MAX).unwrap();
            assert_eq!(
                data_payload_is_image(&url),
                sniffs_as_image(&decoded),
                "{url}: the decoder gave {decoded:?}"
            );
        }
    }

    /// A `data:` URL is logged by its prefix only: its payload is in the URL, and a refusal line must
    /// stay one bounded line whatever the page put there.
    #[test]
    fn a_data_url_is_logged_by_its_prefix_only() {
        let long = format!("data:;base64,{}", "A".repeat(4096));
        assert_eq!(shown_url(&long), long[..SHOWN_DATA_URL_CHARS].to_owned());
        assert_eq!(shown_url("https://a.test/i.png"), "https://a.test/i.png");
    }

    /// The BBC stylesheet shape: an absolute URL behind a root path. A plain URL is left alone, and a
    /// root path that is not an http(s) URL (or that parses to nothing) is not repaired either.
    #[test]
    fn a_root_path_naming_an_absolute_url_is_repaired() {
        let parse = |s: &str| Url::parse(s).unwrap();
        let fixed = |s: &str| repair_root_absolute(&parse(s)).map(|u| u.to_string());
        assert_eq!(
            fixed("https://www.bbc.com/https://static.test/f.woff2").as_deref(),
            Some("https://static.test/f.woff2")
        );
        assert_eq!(
            fixed("http://a.test/http://b.test:8080/f.woff2?k=1").as_deref(),
            Some("http://b.test:8080/f.woff2?k=1")
        );
        // The outer query moves to the inner URL only when the inner one has none.
        assert_eq!(
            fixed("http://a.test/http://b.test/f?v=2").as_deref(),
            Some("http://b.test/f?v=2")
        );
        assert_eq!(
            fixed("http://a.test/https://b.test/f?outer=1").as_deref(),
            Some("https://b.test/f?outer=1")
        );
        assert_eq!(fixed("https://a.test/x.css"), None);
        assert_eq!(fixed("https://a.test/xx:https://b.test/f"), None);
        assert_eq!(fixed("file:///https://b.test/f"), None);
        assert_eq!(fixed("https://a.test/https://[::1/f"), None);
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

    fn gif_frame(width: u16, height: u16) -> Vec<u8> {
        let mut b = vec![0x2C]; // image descriptor
        b.extend_from_slice(&0u16.to_le_bytes()); // left
        b.extend_from_slice(&0u16.to_le_bytes()); // top
        b.extend_from_slice(&width.to_le_bytes());
        b.extend_from_slice(&height.to_le_bytes());
        b.push(0x00); // no local colour table
        b.push(0x02); // LZW minimum code size
        b.push(0x00); // no data sub-blocks
        b
    }

    fn gif_with_screen_and_frames(screen: (u16, u16), frames: &[(u16, u16)]) -> Vec<u8> {
        let mut b = b"GIF89a".to_vec();
        b.extend_from_slice(&screen.0.to_le_bytes());
        b.extend_from_slice(&screen.1.to_le_bytes());
        b.extend_from_slice(&[0x00, 0x00, 0x00]); // no global colour table
        for &(w, h) in frames {
            b.extend_from_slice(&gif_frame(w, h));
        }
        b.push(0x3B); // trailer
        b
    }

    /// The logical screen is tiny, so the header-only check used to think this was fine, but the
    /// first frame declares 3.6e9 pixels. `image` allocates `frame.width * frame.height * 4` for a
    /// frame that does not match the screen (`codecs/gif.rs:164-176`), 512 MiB of `Limits` at most,
    /// so it must be refused from the structure before the decoder runs.
    #[test]
    fn a_gif_frame_larger_than_its_screen_is_refused() {
        let b = gif_with_screen_and_frames((2, 2), &[(60_000, 60_000)]);
        assert_eq!(oversized_image(&b), Some((60_000, 60_000)));
    }

    /// The first frame fits; a later one does not. The scan must reach every image descriptor, or
    /// the decoder still allocates for the later frame.
    #[test]
    fn a_later_gif_frame_larger_than_the_screen_is_refused() {
        let b = gif_with_screen_and_frames((2, 2), &[(2, 2), (60_000, 60_000)]);
        assert_eq!(oversized_image(&b), Some((60_000, 60_000)));
    }

    /// A frame that fits the limit, in a file whose screen also fits, is left to the decoder.
    #[test]
    fn gif_frames_within_the_limit_are_not_refused() {
        let b = gif_with_screen_and_frames((2, 2), &[(2, 2), (16, 16)]);
        assert_eq!(oversized_image(&b), None);
    }

    /// Two frames of 100x100 are well inside the 4096x4096 limit, and bigger than the screen, so the
    /// walk does return them; nothing may be refused for that.
    #[test]
    fn two_frames_of_a_hundred_squared_are_not_refused() {
        let b = gif_with_screen_and_frames((16, 16), &[(100, 100), (100, 100)]);
        assert_eq!(oversized_image(&b), None);
    }

    /// A GIF cut off inside an image descriptor leaves the logical screen: every read is guarded, so
    /// the walk stops at the malformed tail instead of indexing past the end or looping, and a file
    /// the decoder cannot follow is judged by the screen it declares.
    #[test]
    fn a_truncated_gif_frame_leaves_the_logical_screen() {
        let full = gif_with_screen_and_frames((2, 2), &[(60_000, 60_000)]);
        // The header is 13 bytes; the descriptor's left/top are the next 4, and the width starts at
        // 18, so 17 bytes end inside the descriptor with no size to read.
        let cut = &full[..17];
        assert_eq!(
            gif_size(cut),
            Some((2, 2)),
            "a frame it cannot read is not counted"
        );
        assert_eq!(oversized_image(cut), None);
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
