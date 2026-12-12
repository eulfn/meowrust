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

/// An image descriptor followed by real LZW data: minimum code size, one data byte, end of blocks.
fn frame_with_data(w: u16, h: u16) -> Vec<u8> {
    let mut d = frame(w, h);
    d.extend_from_slice(&[0x02, 0x01, 0x01, 0x00]);
    d
}

#[test]
fn a_huge_later_frame_after_a_full_first_frame_is_refused() {
    // ab37a88 reads every frame's declared size, but its two-frame test gives the first frame no
    // image data. A real first frame has LZW sub-blocks (and often an extension before it) that the
    // walk must skip before it can reach the next descriptor; the huge frame also has a local table.
    let mut blocks = EXTENSION.to_vec();
    blocks.extend(frame_with_data(2, 2));
    blocks.extend(EXTENSION.to_vec());
    let mut huge = frame(60_000, 60_000);
    huge[9] = 0x80; // local colour table of two colours
    huge.extend_from_slice(&[0, 0, 0, 255, 255, 255]);
    blocks.extend(huge);
    assert_eq!(
        oversized_image(&gif((1, 1), &blocks)),
        Some((60_000, 60_000))
    );

    // A complete two-frame animation under the limit is still left to the decoder.
    let mut small = frame_with_data(2, 2);
    small.extend(frame_with_data(3, 3));
    assert_eq!(oversized_image(&gif((4, 4), &small)), None);
}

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
