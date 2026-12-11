//! The GIF size check reads the first frame as well as the logical screen (review of fef01ea, item 1):
//! the decoder sizes its buffer by the frame, so a 1x1 screen with a huge frame must be refused.

use meow_net::oversized_image;

/// A GIF header with a two-colour global table, then `blocks`.
fn gif(screen: (u16, u16), blocks: &[u8]) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend_from_slice(&screen.0.to_le_bytes());
    b.extend_from_slice(&screen.1.to_le_bytes());
    b.extend_from_slice(&[0x80, 0, 0]); // global table of 2 colours, background, aspect
    b.extend_from_slice(&[0, 0, 0, 255, 255, 255]);
    b.extend_from_slice(blocks);
    b
}

/// An image descriptor of `w` x `h`.
fn frame(w: u16, h: u16) -> Vec<u8> {
    let mut d = vec![0x2C, 0, 0, 0, 0];
    d.extend_from_slice(&w.to_le_bytes());
    d.extend_from_slice(&h.to_le_bytes());
    d.push(0);
    d
}

/// A graphic control extension, the block real GIFs put before the first frame.
const EXTENSION: [u8; 8] = [0x21, 0xF9, 0x04, 0, 0, 0, 0, 0];

#[test]
fn a_tiny_screen_with_a_huge_frame_is_refused() {
    let plain = gif((1, 1), &frame(60_000, 60_000));
    assert_eq!(oversized_image(&plain), Some((60_000, 60_000)));
    // The same behind an extension block, which the walk must skip.
    let mut blocks = EXTENSION.to_vec();
    blocks.extend(frame(60_000, 60_000));
    assert_eq!(
        oversized_image(&gif((1, 1), &blocks)),
        Some((60_000, 60_000))
    );
}

#[test]
fn a_normal_gif_and_an_oversized_screen_behave_as_before() {
    let mut blocks = EXTENSION.to_vec();
    blocks.extend(frame(2, 2));
    assert_eq!(oversized_image(&gif((2, 2), &blocks)), None);
    // The screen alone can still be the oversized part.
    assert_eq!(
        oversized_image(&gif((60_000, 60_000), &frame(1, 1))),
        Some((60_000, 60_000))
    );
}

#[test]
fn a_truncated_or_odd_gif_never_panics() {
    let mut blocks = EXTENSION.to_vec();
    blocks.extend(frame(60_000, 60_000));
    let full = gif((1, 1), &blocks);
    for len in 0..=full.len() {
        let _ = oversized_image(&full[..len]);
    }
    // A sub-block that claims more bytes than the file has, an unknown block, and a trailer.
    for odd in [
        vec![0x21, 0xF9, 0xFF, 1, 2],
        vec![0x21],
        vec![0x99, 1, 2, 3],
        vec![0x3B],
    ] {
        let _ = oversized_image(&gif((1, 1), &odd));
    }
}
