//! Download decisions, file naming and writes for top-level responses. The bytes and headers
//! come from `meow_net::load_document`, so the existing body cap and timeouts apply here
//! unchanged; this module only decides *whether* to save and *where*.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use url::Url;

/// A top-level response is saved rather than rendered when it declares `attachment`, or when
/// its media type is neither HTML nor a `text/*` or `image/*` type. A missing `Content-Type`
/// stays renderable: treating it as a download would turn header-less loopback pages into files.
/// Takes the two headers it reads, so the decision is the same before the body is fetched as after
/// it: `meow_net::document_from` hands them over with the body still on the wire.
pub fn should_download(content_type: Option<&str>, content_disposition: Option<&str>) -> bool {
    let attachment = content_disposition.is_some_and(|value| {
        value
            .split(';')
            .any(|part| part.trim().eq_ignore_ascii_case("attachment"))
    });
    if attachment {
        return true;
    }
    let Some(value) = content_type else {
        return false;
    };
    let essence = value
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if essence == "application/xhtml+xml" {
        return false;
    }
    let Some((kind, _)) = essence.split_once('/') else {
        return true;
    };
    !matches!(kind, "text" | "image")
}

/// `~/Downloads`, from the environment; `None` when `HOME` is unset or is not an absolute path, so a
/// browser started by a service or a sandbox with no home never writes a page's bytes into whatever
/// directory it was started from (S1: the rule `settings.rs` follows for its file).
pub fn downloads_dir() -> Option<PathBuf> {
    downloads_in(std::env::var_os("HOME"))
}

/// [`downloads_dir`]'s decision without the environment, so a test can drive every case: a home that is
/// not absolute names no place the user chose, so it counts as no home at all.
fn downloads_in(home: Option<OsString>) -> Option<PathBuf> {
    let home = PathBuf::from(home?);
    home.is_absolute().then(|| home.join("Downloads"))
}

/// The name to save: `filename` from Content-Disposition (or `filename*`), then the last URL
/// path segment, then `download`. Only ASCII letters, digits, space, `.`, `-`, `_`, `(` and `)`
/// survive, so a header cannot name a path or a dotfile. A name longer than [`MAX_NAME_BYTES`] is
/// cut, keeping its extension (S12: a 300-character name used to fail with ENAMETOOLONG).
pub fn file_name(disposition: Option<&str>, url: &Url) -> String {
    let name = match disposition
        .and_then(header_filename)
        .map(|name| sanitize(&name))
        .filter(|name| !name.is_empty())
    {
        Some(name) => name,
        None => {
            let last = url
                .path_segments()
                .and_then(|mut segments| segments.next_back())
                .unwrap_or("");
            match sanitize(last) {
                name if name.is_empty() => "download".to_owned(),
                name => name,
            }
        }
    };
    truncate(name)
}

/// The longest name handed to the filesystem. Linux allows 255 bytes; `save` also inserts
/// ` (n)` between a stem and its extension for a repeat download, and the download directory is
/// shared with filesystems that are stricter, so 200 leaves room for both.
const MAX_NAME_BYTES: usize = 200;

/// `name` cut to [`MAX_NAME_BYTES`] bytes while keeping its extension, so a header cannot make the
/// save fail: `nnnn…nn.desktop` rather than nothing at all.
fn truncate(name: String) -> String {
    if name.len() <= MAX_NAME_BYTES {
        return name;
    }
    let (stem, extension) = match name.rfind('.') {
        // A dot in the last 16 bytes names an extension; anything further back is part of the name.
        Some(dot) if dot > 0 && name.len() - dot <= 16 => (&name[..dot], &name[dot..]),
        _ => (name.as_str(), ""),
    };
    let mut keep = MAX_NAME_BYTES.saturating_sub(extension.len()).max(1);
    while keep > 0 && !stem.is_char_boundary(keep) {
        keep -= 1;
    }
    let mut out = String::with_capacity(keep + extension.len());
    out.push_str(&stem[..keep]);
    out.push_str(extension);
    out
}

/// `filename*` when it is a usable RFC 5987 ext-value, else the first non-empty `filename`. RFC 6266
/// 4.3: when both are present `filename*` names the file, whatever order the server wrote them in; a
/// malformed `filename*` is ignored and `filename` is used.
fn header_filename(value: &str) -> Option<String> {
    let mut plain = None;
    for part in value.split(';').skip(1) {
        let part = part.trim();
        if let Some(rest) = part
            .strip_prefix("filename*=")
            .or_else(|| part.strip_prefix("filename* ="))
            && let Some(name) = ext_value(rest.trim().trim_matches('"'))
        {
            return Some(name);
        }
        if plain.is_none()
            && let Some(rest) = part.strip_prefix("filename=")
        {
            let rest = rest.trim().trim_matches('"');
            if !rest.is_empty() {
                plain = Some(rest.to_owned());
            }
        }
    }
    plain
}

/// An RFC 5987 ext-value's decoded payload: the `charset''` prefix (an empty language) followed by
/// percent-encoded UTF-8. `None` when the shape is wrong or the encoding is not valid, so a malformed
/// `filename*` falls back to `filename` instead of naming the file from garbage.
fn ext_value(value: &str) -> Option<String> {
    let (charset, encoded) = value.split_once("''")?;
    if charset.is_empty() || !encoded.is_ascii() {
        return None;
    }
    let decoded = percent_decode(encoded)?;
    (!decoded.is_empty()).then_some(decoded)
}

/// The bytes an all-ASCII ext-value payload spells; `None` when a `%` is not followed by two hex digits.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let (Some(&high), Some(&low)) = (bytes.get(i + 1), bytes.get(i + 2)) else {
                return None;
            };
            let (Some(high), Some(low)) = (hex(high), hex(low)) else {
                return None;
            };
            out.push(high << 4 | low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

fn sanitize(raw: &str) -> String {
    let raw = raw.trim();
    let raw = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .collect();
    while out.starts_with('.') {
        out.remove(0);
    }
    out.trim().to_owned()
}

/// Why a download wrote no file: the directory or the temporary file beside the target could not be
/// made, renamed or removed, or the `fill` that wrote the body failed (a fetch, a body cap, a write).
#[derive(Debug)]
pub enum SaveError<E> {
    Io(io::Error),
    Fill(E),
}

impl<E: std::fmt::Display> std::fmt::Display for SaveError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Io(err) => write!(f, "{err}"),
            SaveError::Fill(err) => write!(f, "{err}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for SaveError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SaveError::Io(err) => Some(err),
            SaveError::Fill(err) => Some(err),
        }
    }
}

/// Writes `bytes` into `dir`, never replacing an existing file: later writes get
/// `name (1).ext`, `name (2).ext`, and so on. `create_new` makes the check race-free.
pub fn save(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    save_stream(dir, name, |file| file.write_all(bytes)).map_err(|err| match err {
        SaveError::Io(err) | SaveError::Fill(err) => err,
    })
}

/// Writes a download into `dir` from `fill`, which is handed a temporary file beside the target and
/// writes the body into it as it arrives — so a body is never held in memory whole. The final name is
/// taken the old way (`name (n).ext`, never replacing a file) and the temporary renamed onto it only
/// once `fill` succeeded; a failed or short write leaves neither the target nor the temporary.
pub fn save_stream<E>(
    dir: &Path,
    name: &str,
    fill: impl FnOnce(&mut std::fs::File) -> Result<(), E>,
) -> Result<PathBuf, SaveError<E>> {
    std::fs::create_dir_all(dir).map_err(SaveError::Io)?;
    // FR9: the bytes are written under a temporary name first, so a failed write (a full disk) leaves no
    // partial file under the final one; the final name is then taken the old way and the temporary file
    // renamed onto it.
    static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);
    let temp = dir.join(format!(
        ".meow-{}-{}.part",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
    {
        Ok(file) => file,
        Err(err) => return Err(SaveError::Io(err)),
    };
    if let Err(err) = fill(&mut file) {
        drop(file);
        let _ = std::fs::remove_file(&temp);
        return Err(SaveError::Fill(err));
    }
    drop(file);
    for n in 0.. {
        let path = dir.join(if n == 0 {
            name.to_owned()
        } else {
            numbered(name, n)
        });
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => {
                return match std::fs::rename(&temp, &path) {
                    Ok(()) => Ok(path),
                    Err(err) => {
                        let _ = std::fs::remove_file(&path);
                        let _ = std::fs::remove_file(&temp);
                        Err(SaveError::Io(err))
                    }
                };
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                let _ = std::fs::remove_file(&temp);
                return Err(SaveError::Io(err));
            }
        }
    }
    unreachable!("the loop above always returns or errors")
}

fn numbered(name: &str, n: usize) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{} ({n}).{}", &name[..dot], &name[dot + 1..]),
        _ => format!("{name} ({n})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_non_renderable_types_and_attachments_are_downloaded() {
        assert!(should_download(Some("application/pdf"), None));
        assert!(should_download(
            Some("APPLICATION/ZIP; charset=binary"),
            None
        ));
        assert!(should_download(Some("application/octet-stream"), None));
        assert!(should_download(
            None,
            Some("attachment; filename=\"a.pdf\"")
        ));
        assert!(!should_download(Some("text/html; charset=utf-8"), None));
        assert!(!should_download(Some("image/png"), None));
        assert!(!should_download(Some("application/xhtml+xml"), None));
        assert!(!should_download(None, None));
        assert!(!should_download(
            Some("text/html"),
            Some("inline; filename=a.html")
        ));
    }

    #[test]
    fn names_come_from_the_header_then_the_url_and_are_sanitized() {
        let url = Url::parse("http://host/dir/report.pdf?q=1").unwrap();
        assert_eq!(
            file_name(Some("attachment; filename=\"../../evil?.pdf\""), &url),
            "evil_.pdf"
        );
        assert_eq!(
            file_name(Some("attachment; filename*=UTF-8''my%20file.pdf"), &url),
            "my file.pdf"
        );
        assert_eq!(file_name(None, &url), "report.pdf");
        assert_eq!(
            file_name(None, &Url::parse("http://host/").unwrap()),
            "download"
        );
    }

    /// RFC 6266 4.3: when both `filename` and `filename*` are present, `filename*` names the file
    /// wherever it appears — not whichever the server wrote first. A malformed ext-value is ignored and
    /// `filename` is used.
    #[test]
    fn filename_star_wins_over_filename_in_either_order() {
        let url = Url::parse("http://host/dir/report.pdf").unwrap();
        assert_eq!(
            file_name(
                Some("attachment; filename=\"a.pdf\"; filename*=UTF-8''b%20c.pdf"),
                &url
            ),
            "b c.pdf"
        );
        assert_eq!(
            file_name(
                Some("attachment; filename*=UTF-8''b%20c.pdf; filename=\"a.pdf\""),
                &url
            ),
            "b c.pdf"
        );
        assert_eq!(
            file_name(
                Some("attachment; filename=\"a.pdf\"; filename*=UTF-8''b%2"),
                &url
            ),
            "a.pdf"
        );
    }

    #[test]
    fn a_long_name_is_cut_keeping_its_extension() {
        let url = Url::parse("http://host/run.desktop").unwrap();
        let long = format!("{}.desktop", "n".repeat(290));
        let name = file_name(Some(&format!("attachment; filename=\"{long}\"")), &url);
        assert_eq!(name.len(), MAX_NAME_BYTES, "{name}");
        assert!(name.ends_with(".desktop"), "{name}");
        assert!(name.starts_with("nnnn"), "{name}");

        // With no extension there is nothing to keep: a plain cut.
        let long = "m".repeat(300);
        let name = file_name(Some(&format!("attachment; filename=\"{long}\"")), &url);
        assert_eq!(name.len(), MAX_NAME_BYTES);
        assert!(name.chars().all(|c| c == 'm'), "{name}");

        // A name that fits is not touched, and the URL's own name is cut too.
        let fits = format!("{}.txt", "f".repeat(195));
        assert_eq!(
            file_name(Some(&format!("attachment; filename=\"{fits}\"")), &url),
            fits
        );
        let long_url = Url::parse(&format!("http://host/{}.pdf", "u".repeat(280))).unwrap();
        let name = file_name(None, &long_url);
        assert_eq!(name.len(), MAX_NAME_BYTES);
        assert!(name.ends_with(".pdf"), "{name}");
    }

    #[test]
    fn saving_never_overwrites_and_numbers_before_the_extension() {
        let dir = std::env::temp_dir().join(format!("meow-download-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = save(&dir, "a.pdf", b"one").unwrap();
        let second = save(&dir, "a.pdf", b"two").unwrap();
        let third = save(&dir, "a.pdf", b"three").unwrap();
        assert_eq!(first.file_name().unwrap(), "a.pdf");
        assert_eq!(second.file_name().unwrap(), "a (1).pdf");
        assert_eq!(third.file_name().unwrap(), "a (2).pdf");
        assert_eq!(std::fs::read(&first).unwrap(), b"one");
        assert_eq!(std::fs::read(&second).unwrap(), b"two");
        assert_eq!(std::fs::read(&third).unwrap(), b"three");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_save_leaves_no_temporary_file_and_a_failed_one_leaves_nothing() {
        // FR9: only the final names are in the directory afterwards.
        let dir = std::env::temp_dir().join(format!("meow-download-part-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        save(&dir, "a.pdf", b"one").unwrap();
        save(&dir, "a.pdf", b"two").unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["a (1).pdf", "a.pdf"]);
        // A directory that cannot be made (its parent is a file) is an error with nothing written.
        let blocked = dir.join("a.pdf").join("inside");
        assert!(save(&blocked, "b.pdf", b"x").is_err());
        assert!(!blocked.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// S1: a browser started by a service or a sandbox has no `HOME`, and it must not write a page's
    /// bytes into whatever directory it was started from. A relative home is no home: `./Downloads`
    /// names a place the user never chose.
    #[test]
    fn a_downloads_directory_needs_an_absolute_home() {
        assert_eq!(
            downloads_in(None),
            None,
            "no HOME must not mean ./Downloads"
        );
        assert_eq!(downloads_in(Some("relative".into())), None);
        assert_eq!(downloads_in(Some("".into())), None);
        assert_eq!(
            downloads_in(Some("/home/u".into())),
            Some(PathBuf::from("/home/u/Downloads"))
        );
    }
}
