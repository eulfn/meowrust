//! Ctrl+Shift+S (D57): the file name is `~/Pictures/meowrust-<UTC time>.png` whatever the locale, and
//! what lands in it is a PNG the size of the document's viewport — rendered through the same painter
//! the window uses, so this needs no window and no interactive session.
//!
//! The render needs a Vulkan adapter (anyrender_vello's offscreen renderer builds its own device, no
//! surface), so the last test is the one that fails where there is no usable GPU at all; `--frames`'s
//! headless proof is the same requirement under a compositor.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use blitz_traits::time::Timestamp;
use meow_shell::screenshot;
use meow_shell::{build_page, page::PageDoc};

/// A fixed instant: `secs` after the epoch.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn name(at: SystemTime) -> String {
    screenshot::path_for(Path::new("/home/u/Pictures"), at)
        .file_name()
        .expect("a file name")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn the_name_is_the_utc_time_in_a_png() {
    assert_eq!(name(at(0)), "meowrust-19700101T000000Z.png");
    // 2026-12-10T00:00:00Z, the day this was written.
    assert_eq!(name(at(1_796_860_800)), "meowrust-20261210T000000Z.png");
    // A leap day, 2024-02-29T12:34:56Z, so a 28-day February cannot pass.
    assert_eq!(name(at(1_709_210_096)), "meowrust-20240229T123456Z.png");
    // One second before a new year, then the new year: the rollover is the calendar's, not a modulo.
    assert_eq!(name(at(1_735_689_599)), "meowrust-20241231T235959Z.png");
    assert_eq!(name(at(1_735_689_600)), "meowrust-20250101T000000Z.png");
    // 2100 is not a leap year (a century that is not a multiple of 400): February ends on the 28th.
    assert_eq!(name(at(4_107_456_000)), "meowrust-21000228T000000Z.png");
    assert_eq!(name(at(4_107_542_400)), "meowrust-21000301T000000Z.png");
}

#[test]
fn the_path_is_pictures_of_the_home_the_shell_was_given() {
    let path = screenshot::path_for(Path::new("/home/u/Pictures"), at(0));
    assert_eq!(
        path,
        Path::new("/home/u/Pictures/meowrust-19700101T000000Z.png")
    );
    // The directory a real run uses is `$HOME/Pictures`; `$HOME` coming from the environment is the
    // one thing this cannot do without, so an unset one is `None` rather than a path in the root.
    match screenshot::pictures_dir() {
        Some(dir) => assert_eq!(dir.file_name().unwrap(), "Pictures"),
        None => assert!(std::env::var_os("HOME").is_none()),
    }
}

#[test]
fn a_png_is_encoded_over_white_at_the_size_asked_for() {
    // 2x2: transparent, half-transparent red, opaque blue, opaque white. Straight (not premultiplied)
    // alpha, which is what anyrender_vello writes.
    let rgba = [
        0, 0, 0, 0, 255, 0, 0, 128, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    let bytes = screenshot::encode_png(2, 2, &rgba).expect("encoded");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    let image = image::load_from_memory(&bytes).expect("decodes").to_rgba8();
    assert_eq!(image.dimensions(), (2, 2));
    // Nothing everywhere a page painted nothing: white, not transparent black.
    assert_eq!(image.get_pixel(0, 0).0, [255, 255, 255, 255]);
    // Half-covering red over white is (255, 127, 127, 255) — white is 255, so the half that is not
    // covered contributes 255*127/255 — and not the premultiplied (128, 0, 0).
    assert_eq!(image.get_pixel(1, 0).0, [255, 127, 127, 255]);
    assert_eq!(image.get_pixel(0, 1).0, [0, 0, 255, 255]);
    assert_eq!(image.get_pixel(1, 1).0, [255, 255, 255, 255]);
}

#[test]
fn a_wrong_buffer_size_is_an_error_rather_than_a_short_image() {
    let why = screenshot::encode_png(2, 2, &[0; 12]).unwrap_err();
    assert!(why.contains("16 RGBA bytes"), "{why}");
}

#[test]
fn saving_writes_the_frame_at_the_viewport_size() {
    let mut page = page("<body style=\"margin:0\"><h1>Screenshot</h1></body>");
    let (width, height) = page.viewport().window_size;
    assert!(width > 0 && height > 0);
    let dir = std::env::temp_dir().join(format!("meowrust-shot-{}", std::process::id()));
    let path = screenshot::path_for(&dir, at(0));

    screenshot::save(&mut page, &path).expect("saved");

    let saved = std::fs::read(&path).expect("the file is there");
    assert_eq!(&saved[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    let image = image::load_from_memory(&saved).expect("decodes").to_rgba8();
    assert_eq!(
        image.dimensions(),
        (width, height),
        "the PNG is the viewport, not the page's full height"
    );
    // The heading is painted: at least one pixel is not the white the rest of the page is.
    let painted = image.pixels().any(|px| px.0 != [255, 255, 255, 255]);
    assert!(painted, "the frame has content, not just the background");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_panic_in_the_renderer_is_an_error_not_the_end_of_the_process() {
    let failed = screenshot::contain(|| -> u8 { panic!("No compatible device found") });
    let message = failed.expect_err("the panic comes back as an error");
    assert!(message.contains("No compatible device found"), "{message}");
    assert!(!screenshot::contained(), "the flag is cleared afterwards");
    assert_eq!(screenshot::contain(|| 7), Ok(7));
}

#[test]
fn a_second_shot_in_the_same_second_gets_its_own_file() {
    let mut page = page("<body style=\"margin:0\"><h1>Twice</h1></body>");
    let dir = std::env::temp_dir().join(format!("meowrust-shot-twice-{}", std::process::id()));
    let path = screenshot::path_for(&dir, at(5));

    let first = screenshot::save(&mut page, &path).expect("first");
    let before = std::fs::read(&first).expect("first file");
    let second = screenshot::save(&mut page, &path).expect("second");
    let third = screenshot::save(&mut page, &path).expect("third");

    assert_eq!(first, path);
    assert_ne!(second, first);
    assert_ne!(third, second);
    assert!(second.to_string_lossy().ends_with("-1.png"), "{second:?}");
    assert_eq!(
        std::fs::read(&first).unwrap(),
        before,
        "the first is untouched"
    );
    std::fs::remove_dir_all(&dir).ok();
}

fn page(html: &str) -> PageDoc {
    let mut page = build_page(
        &format!("<!doctype html><meta charset=utf-8>{html}"),
        "file:///tmp/screenshot.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);
    page
}
