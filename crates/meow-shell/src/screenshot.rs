//! Ctrl+Shift+S: render the frame on screen to a PNG under `~/Pictures` (D57).
//!
//! The render is the window's own: `blitz_paint::paint_scene` pushes the document's drawing commands
//! into anyrender_vello's offscreen image renderer, which is the same painter blitz-shell feeds the
//! window surface with (`blitz_shell::window`, both of its `paint_scene` calls) — so the file is the
//! frame, not a second interpretation of the page.

use std::cell::Cell;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyrender_vello::VelloImageRenderer;
use blitz_dom::BaseDocument;

thread_local! {
    /// Set while [`contain`] runs on this thread, so the shell's panic hook lets the panic unwind to it
    /// instead of exiting the process (P2-9).
    static CONTAINED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the current thread is inside [`contain`]. The panic hook asks, and only reports then.
pub fn contained() -> bool {
    CONTAINED.with(Cell::get)
}

/// Run `f`, turning a panic inside it into an `Err` with its message. anyrender_vello panics (`expect`)
/// when no wgpu device exists, and the shell's panic hook exits the process on any panic, so a
/// screenshot on a machine without one would end the browser (P2-9). Needs the hook to check
/// [`contained`].
pub fn contain<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    CONTAINED.with(|c| c.set(true));
    let result = catch_unwind(AssertUnwindSafe(f));
    CONTAINED.with(|c| c.set(false));
    result.map_err(|payload| {
        let message = payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("panicked");
        format!("the renderer failed: {message}")
    })
}

/// Where a screenshot goes: `~/Pictures`. `None` when `$HOME` is unset, relative or empty (S1), which
/// a window started from a service can have — and which would otherwise name `Pictures` in the working
/// directory.
pub fn pictures_dir() -> Option<PathBuf> {
    crate::store::dir_from(None, std::env::var_os("HOME"), "Pictures")
}

/// `dir/meowrust-<UTC time>.png`. The time is `YYYYMMDDTHHMMSSZ`: it sorts as text, is the same on
/// every machine regardless of locale, and holds nothing a filesystem or a shell minds.
pub fn path_for(dir: &Path, at: SystemTime) -> PathBuf {
    dir.join(format!("meowrust-{}.png", stamp(at)))
}

/// `at` as `YYYYMMDDTHHMMSSZ`, from the seconds since the epoch.
fn stamp(at: SystemTime) -> String {
    let secs = match at.duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    };
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let rest = secs.rem_euclid(86_400);
    let (hour, minute, second) = (rest / 3600, rest % 3600 / 60, rest % 60);
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

/// The civil date of a day number (days since 1970-01-01): Howard Hinnant's `civil_from_days`, the
/// inverse of the `days_from_civil` libc and every other date library use. It needs no dependency and
/// is exact for every day a `SystemTime` can hold, leap years and centuries included.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Render `doc` at its viewport size, as PNG bytes. Every pixel is composited over white, so a page
/// that paints no background is a white page rather than a transparent (black in most viewers) one.
pub fn png(doc: &mut BaseDocument) -> Result<Vec<u8>, String> {
    let (width, height) = doc.viewport().window_size;
    if width == 0 || height == 0 {
        return Err("the viewport has no size".to_owned());
    }
    let scale = doc.viewport().scale_f64();
    let rgba = contain(|| {
        anyrender::render_to_buffer::<VelloImageRenderer, _>(
            |scene| blitz_paint::paint_scene(scene, doc, scale, width, height, 0, 0),
            width,
            height,
        )
    })?;
    encode_png(width, height, &rgba)
}

/// `rgba` (straight alpha, the order anyrender_vello writes) over white, as PNG bytes.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(format!(
            "a {width}x{height} image needs {expected} RGBA bytes, got {}",
            rgba.len()
        ));
    }
    let mut over_white = Vec::with_capacity(expected);
    for px in rgba.as_chunks::<4>().0 {
        let alpha = u32::from(px[3]);
        let over = |channel: u8| ((u32::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
        over_white.extend_from_slice(&[over(px[0]), over(px[1]), over(px[2]), 255]);
    }
    let image = image::RgbaImage::from_raw(width, height, over_white)
        .ok_or_else(|| "the pixel buffer does not match the viewport".to_owned())?;
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|err| format!("could not encode the PNG: {err}"))?;
    Ok(bytes)
}

/// Render `doc` and write it to `path`, creating its directory. A file already at `path` is never
/// replaced: the shot goes to `name-1.png`, `name-2.png`, … instead (P2-9). Returns the path written.
pub fn save(doc: &mut BaseDocument, path: &Path) -> Result<PathBuf, String> {
    let bytes = png(doc)?;
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)
            .map_err(|err| format!("could not create {}: {err}", dir.display()))?;
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().map(|e| e.to_string_lossy());
    for n in 0..1000 {
        let target = if n == 0 {
            path.to_path_buf()
        } else {
            let name = match &ext {
                Some(ext) => format!("{stem}-{n}.{ext}"),
                None => format!("{stem}-{n}"),
            };
            path.with_file_name(name)
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(mut file) => {
                return file
                    .write_all(&bytes)
                    .map(|()| target.clone())
                    .map_err(|err| format!("could not write {}: {err}", target.display()));
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(format!("could not write {}: {err}", target.display())),
        }
    }
    Err(format!(
        "too many screenshots named like {}",
        path.display()
    ))
}
