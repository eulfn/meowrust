//! D19: the three photograph formats an ordinary page runs into. A 2x2 JPEG, GIF and WebP must
//! arrive through the same file:// provider path as PNG and lay out at their natural size; a broken
//! or oversized-declared file must not panic or hang the document (D105).

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use blitz_dom::BaseDocument;
use blitz_dom::node::ImageData;
use blitz_traits::time::Timestamp;
use meow_shell::build_document;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

fn page(names: &[(&str, &str)]) -> String {
    let tags: String = names
        .iter()
        .map(|(id, file)| format!("<img id={id} src='file://{DIR}/{file}'>"))
        .collect();
    format!("<html><body>{tags}</body></html>")
}

fn size(doc: &BaseDocument, id: &str) -> Option<(u32, u32)> {
    let node = doc.query_selector(&format!("#{id}")).ok()??;
    doc.get_node(node)
        .and_then(|n| n.element_data())
        .and_then(|e| e.image_data())
        .and_then(|image| match image {
            ImageData::Raster(r) => Some((r.width, r.height)),
            _ => None,
        })
}

/// Resolve until every wanted image has its data, or the deadline passes.
fn poll_until(doc: &mut BaseDocument, ids: &[&str], secs: u64) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        doc.resolve_frame(Timestamp::from_duration(START.elapsed()));
        if ids.iter().all(|id| size(doc, id).is_some()) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn jpeg_gif_and_webp_lay_out_at_their_natural_size() {
    let html = page(&[
        ("jpg", "pixel.jpg"),
        ("gif", "pixel.gif"),
        ("webp", "pixel.webp"),
    ]);
    let mut doc = build_document(
        &html,
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/x.html"),
        None,
    );
    assert!(
        poll_until(&mut doc, &["jpg", "gif", "webp"], 10),
        "one of the three formats never decoded: jpg={:?} gif={:?} webp={:?}",
        size(&doc, "jpg"),
        size(&doc, "gif"),
        size(&doc, "webp")
    );
    assert_eq!(size(&doc, "jpg"), Some((2, 2)));
    assert_eq!(size(&doc, "gif"), Some((2, 2)));
    assert_eq!(size(&doc, "webp"), Some((2, 2)));
}

#[test]
fn a_truncated_image_does_not_panic_or_block_a_good_one() {
    let html = page(&[("bad", "truncated.jpg"), ("good", "pixel.png")]);
    let mut doc = build_document(
        &html,
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/x.html"),
        None,
    );
    assert!(
        poll_until(&mut doc, &["good"], 10),
        "a broken image blocked the good one"
    );
    assert_eq!(size(&doc, "good"), Some((1, 1)));
    assert_eq!(size(&doc, "bad"), None, "a truncated JPEG must not decode");
}

#[test]
fn an_oversized_declared_image_is_refused_without_a_panic() {
    let html = page(&[("big", "oversized.webp"), ("good", "pixel.png")]);
    let mut doc = build_document(
        &html,
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/x.html"),
        None,
    );
    assert!(
        poll_until(&mut doc, &["good"], 10),
        "a refused image blocked the good one"
    );
    assert_eq!(size(&doc, "good"), Some((1, 1)));
    assert_eq!(
        size(&doc, "big"),
        None,
        "a 9000 x 9000 WebP must be refused"
    );
}

/// A 25-byte lossless WebP can declare 16 000 x 16 000 (the 14-bit field's maximum is 16 384):
/// the VP8L header must be read before the decoder is allowed to allocate for it.
#[test]
fn a_lossless_webp_declared_size_is_refused_before_decode() {
    // VP8L stores dim-1 in 14 bits, so both dimensions must fit below 16 384.
    let width: u32 = 16_000 - 1;
    let height: u32 = 16_000 - 1;
    let packed = width | (height << 14);
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&22u32.to_le_bytes());
    b.extend_from_slice(b"WEBPVP8L");
    b.extend_from_slice(&10u32.to_le_bytes());
    b.push(0x2F); // VP8L signature
    b.extend_from_slice(&packed.to_le_bytes());
    assert_eq!(b.len(), 25);
    assert_eq!(
        meow_net::oversized_image(&b),
        Some((16_000, 16_000)),
        "a tiny lossless WebP must be refused from its declared size"
    );
}
