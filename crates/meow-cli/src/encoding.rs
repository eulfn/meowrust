//! Picks the document's encoding (R22) and decodes the bytes before html5ever, which only accepts
//! already-decoded text.
//!
//! The order is the Encoding Standard's: a BOM wins, then the transport layer's label (the HTTP
//! `Content-Type` charset), then a `<meta>` declaration in the first 1024 bytes, then UTF-8.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252, X_USER_DEFINED};

/// The Standard only looks for a declaration in the first 1024 bytes.
const PRESCAN_LIMIT: usize = 1024;

/// Decodes `bytes` with the document's declared encoding and returns the text and the name of the
/// encoding actually used. `transport` is the label the server sent, if any; an unknown one is
/// ignored. Malformed input becomes U+FFFD, the same policy html5ever applies.
pub(crate) fn decode(bytes: &[u8], transport: Option<&str>) -> (String, &'static str) {
    let encoding = Encoding::for_bom(bytes)
        .map(|(encoding, _)| encoding)
        .or_else(|| transport.and_then(|label| Encoding::for_label(label.as_bytes())))
        .or_else(|| prescan(bytes))
        .unwrap_or(UTF_8);
    let (text, used, _) = encoding.decode(bytes);
    (text.into_owned(), used.name())
}

/// Scans the first `PRESCAN_LIMIT` bytes for a `<meta>` declaration. `None` means nothing usable
/// was found, not an error: an unknown label is ignored like any other unknown markup.
fn prescan(bytes: &[u8]) -> Option<&'static Encoding> {
    let window = &bytes[..bytes.len().min(PRESCAN_LIMIT)];
    let mut pos = 0;

    while let Some(offset) = window[pos..].iter().position(|&b| b == b'<') {
        pos += offset + 1;

        if window[pos..].starts_with(b"!--") {
            let end = window[pos..].windows(3).position(|w| w == b"-->")?;
            pos += end + 3;
            continue;
        }
        if window[pos..].starts_with(b"!") || window[pos..].starts_with(b"?") {
            // Doctype or bogus comment: skip to its `>`. With none in the window, nothing usable
            // can follow inside it.
            let end = window[pos..].iter().position(|&b| b == b'>')?;
            pos += end + 1;
            continue;
        }
        // An end tag is read past like any other tag, but its attributes never declare anything.
        let end_tag = window.get(pos) == Some(&b'/');
        if end_tag {
            pos += 1;
        }

        match read_tag(window, pos) {
            Tag::Truncated => return None,
            // Not a tag: only the `<` is consumed, so a `<` right after it (`<<meta`) still counts.
            Tag::NotATagStart => {}
            Tag::Complete { name, attrs, end } => {
                pos = end;
                if !end_tag
                    && name.eq_ignore_ascii_case(b"meta")
                    && let Some(encoding) = encoding_from_meta(&attrs)
                {
                    return Some(rewrite(encoding));
                }
            }
        }
    }

    None
}

enum Tag<'a> {
    Complete {
        name: &'a [u8],
        attrs: Vec<(&'a [u8], &'a [u8])>,
        end: usize,
    },
    NotATagStart,
    Truncated,
}

/// Reads the tag starting at `start` (just past its `<`). Attributes are returned as raw slices;
/// character references are not decoded here, exactly as the Standard's prescan does.
fn read_tag(window: &[u8], start: usize) -> Tag<'_> {
    let mut pos = start;
    while window.get(pos).is_some_and(u8::is_ascii_alphabetic) {
        pos += 1;
    }
    let name = &window[start..pos];
    // A `<` not followed by a letter (`1 < 2`) is text; read as a tag it would swallow what follows.
    if name.is_empty() {
        return Tag::NotATagStart;
    }

    // `<meta` followed by anything but whitespace, `/` or `>` is not a real tag start.
    match window.get(pos) {
        None => return Tag::Truncated,
        Some(&b) if !b.is_ascii_whitespace() && b != b'/' && b != b'>' => {
            return Tag::NotATagStart;
        }
        Some(_) => {}
    }

    let mut attrs = Vec::new();
    loop {
        while window.get(pos).is_some_and(u8::is_ascii_whitespace) {
            pos += 1;
        }
        match window.get(pos) {
            None => return Tag::Truncated,
            Some(&b'>') => {
                return Tag::Complete {
                    name,
                    attrs,
                    end: pos + 1,
                };
            }
            Some(&b'/') => {
                pos += 1;
                if window.get(pos) == Some(&b'>') {
                    return Tag::Complete {
                        name,
                        attrs,
                        end: pos + 1,
                    };
                }
            }
            Some(_) => {
                let name_start = pos;
                while window
                    .get(pos)
                    .is_some_and(|&b| !b.is_ascii_whitespace() && !matches!(b, b'=' | b'>' | b'/'))
                {
                    pos += 1;
                }
                let attr_name = &window[name_start..pos];
                if attr_name.is_empty() {
                    pos += 1;
                    continue;
                }

                while window.get(pos).is_some_and(u8::is_ascii_whitespace) {
                    pos += 1;
                }
                let mut value = &b""[..];
                if window.get(pos) == Some(&b'=') {
                    pos += 1;
                    while window.get(pos).is_some_and(u8::is_ascii_whitespace) {
                        pos += 1;
                    }
                    match window.get(pos) {
                        None => return Tag::Truncated,
                        Some(&b) if b == b'"' || b == b'\'' => {
                            let quote = b;
                            pos += 1;
                            let value_start = pos;
                            while window.get(pos).is_some_and(|&b| b != quote) {
                                pos += 1;
                            }
                            if pos == window.len() {
                                return Tag::Truncated;
                            }
                            value = &window[value_start..pos];
                            pos += 1;
                        }
                        Some(_) => {
                            let value_start = pos;
                            while window
                                .get(pos)
                                .is_some_and(|&b| !b.is_ascii_whitespace() && b != b'>')
                            {
                                pos += 1;
                            }
                            value = &window[value_start..pos];
                        }
                    }
                }
                attrs.push((attr_name, value));
            }
        }
    }
}

/// The Standard's "extract a character encoding from a meta element".
fn encoding_from_meta(attrs: &[(&[u8], &[u8])]) -> Option<&'static Encoding> {
    let mut got_pragma = false;
    let mut charset = None;
    let mut need_pragma = None;
    let mut seen: Vec<&[u8]> = Vec::new();

    for &(name, value) in attrs {
        // The Standard keeps the first of two attributes with the same name, as the parser does.
        if seen
            .iter()
            .any(|earlier| earlier.eq_ignore_ascii_case(name))
        {
            continue;
        }
        seen.push(name);

        if name.eq_ignore_ascii_case(b"http-equiv") {
            if value.eq_ignore_ascii_case(b"content-type") {
                got_pragma = true;
            }
        } else if name.eq_ignore_ascii_case(b"content") {
            // Only while charset is still unset: a `charset` attribute outranks `content`.
            if need_pragma.is_none()
                && let Some(encoding) = label_from_content(value)
            {
                charset = Some(encoding);
                need_pragma = Some(true);
            }
        } else if name.eq_ignore_ascii_case(b"charset") {
            // An unknown label still counts as a `charset` attribute: it voids the declaration.
            charset = Encoding::for_label(value);
            need_pragma = Some(false);
        }
    }

    // A bare `charset` needs no pragma; a `content` value only counts with the content-type one.
    match (need_pragma, got_pragma) {
        (Some(false), _) | (Some(true), true) => charset,
        _ => None,
    }
}

/// The Standard's "algorithm for extracting a character encoding from a meta element", applied to
/// a `content` attribute value.
fn label_from_content(value: &[u8]) -> Option<&'static Encoding> {
    let mut pos = 0;
    loop {
        loop {
            let candidate = value.get(pos..pos + 7)?;
            if candidate.eq_ignore_ascii_case(b"charset") {
                break;
            }
            pos += 1;
        }
        pos += 7;

        while value.get(pos).is_some_and(u8::is_ascii_whitespace) {
            pos += 1;
        }
        if value.get(pos) == Some(&b'=') {
            break;
        }
    }
    pos += 1;
    while value.get(pos).is_some_and(u8::is_ascii_whitespace) {
        pos += 1;
    }

    let label = match value.get(pos)? {
        &b'"' | &b'\'' => {
            let quote = value[pos];
            let length = value[pos + 1..].iter().position(|&b| b == quote)?;
            &value[pos + 1..pos + 1 + length]
        }
        _ => {
            let length = value[pos..]
                .iter()
                .position(|b| b.is_ascii_whitespace() || *b == b';')
                .unwrap_or(value.len() - pos);
            &value[pos..pos + length]
        }
    };
    Encoding::for_label(label)
}

/// The Standard rewrites a declared UTF-16 encoding to UTF-8 and `x-user-defined` to windows-1252.
/// A BOM is not rewritten: it names the bytes on the wire directly.
fn rewrite(encoding: &'static Encoding) -> &'static Encoding {
    if encoding == UTF_16BE || encoding == UTF_16LE {
        UTF_8
    } else if encoding == X_USER_DEFINED {
        WINDOWS_1252
    } else {
        encoding
    }
}

#[cfg(test)]
mod tests {
    /// A file, or a response without a charset: no transport label.
    fn decode(bytes: &[u8]) -> (String, &'static str) {
        super::decode(bytes, None)
    }

    #[test]
    fn a_transport_label_decides_when_there_is_no_bom() {
        let (text, used) = super::decode(b"<p>caf\xE9</p>", Some("windows-1252"));
        assert_eq!(used, "windows-1252");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn a_transport_label_wins_over_a_disagreeing_meta() {
        let page = b"<meta charset=\"utf-8\"><p>caf\xE9</p>";
        assert_eq!(super::decode(page, Some("windows-1252")).1, "windows-1252");
    }

    #[test]
    fn a_bom_wins_over_a_disagreeing_transport_label() {
        let (text, used) = super::decode(b"\xEF\xBB\xBFcaf\xC3\xA9", Some("windows-1252"));
        assert_eq!(used, "UTF-8");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn an_unknown_transport_label_falls_back_to_the_meta() {
        let page = b"<meta charset=\"windows-1252\"><p>caf\xE9</p>";
        assert_eq!(super::decode(page, Some("frobnicate")).1, "windows-1252");
    }

    #[test]
    fn a_meta_charset_decodes_windows_1252() {
        let (text, used) = decode(b"<meta charset=\"windows-1252\"><p>caf\xE9</p>");
        assert_eq!(used, "windows-1252");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn undeclared_windows_1252_bytes_are_utf8_and_become_replacement_characters() {
        let (text, used) = decode(b"<p>caf\xE9</p>");
        assert_eq!(used, "UTF-8");
        assert!(text.contains("caf\u{FFFD}"), "text: {text}");
    }

    #[test]
    fn a_utf8_bom_wins_over_a_disagreeing_meta() {
        let (text, used) = decode(b"\xEF\xBB\xBF<meta charset=\"windows-1252\"><p>caf\xC3\xA9</p>");
        assert_eq!(used, "UTF-8");
        assert!(text.starts_with("<meta"), "the BOM is stripped: {text:?}");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn a_utf16le_bom_wins_over_a_disagreeing_meta() {
        let doc = "<meta charset=\"windows-1252\"><p>café</p>";
        let mut bytes = vec![0xFF, 0xFE];
        for unit in doc.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let (text, used) = decode(&bytes);
        assert_eq!(used, "UTF-16LE");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn a_utf16be_bom_wins_over_a_disagreeing_meta() {
        let doc = "<meta charset=\"windows-1252\"><p>café</p>";
        let mut bytes = vec![0xFE, 0xFF];
        for unit in doc.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        let (text, used) = decode(&bytes);
        assert_eq!(used, "UTF-16BE");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn a_meta_after_the_prescan_window_is_ignored() {
        let mut page = b"<p>".to_vec();
        page.extend(std::iter::repeat_n(b'a', 1024));
        page.extend_from_slice(b"<meta charset=\"windows-1252\">caf\xE9</p>");

        let (text, used) = decode(&page);
        assert_eq!(used, "UTF-8");
        assert!(text.contains("caf\u{FFFD}"), "text: {text}");
    }

    #[test]
    fn no_bom_and_no_declaration_is_utf8() {
        assert_eq!(decode(b"<html><body>hi</body></html>").1, "UTF-8");
    }

    #[test]
    fn a_charset_inside_a_comment_is_ignored() {
        let (text, used) = decode(b"<!-- <meta charset=\"windows-1252\"> --><p>caf\xE9</p>");
        assert_eq!(used, "UTF-8");
        assert!(text.contains("caf\u{FFFD}"), "text: {text}");
    }

    #[test]
    fn an_unknown_label_falls_back_to_utf8() {
        let (text, used) = decode(b"<meta charset=\"frobnicate\"><p>caf\xE9</p>");
        assert_eq!(used, "UTF-8");
        assert!(text.contains("caf\u{FFFD}"), "text: {text}");
    }

    #[test]
    fn meta_attribute_syntax_variants_all_parse() {
        for page in [
            &b"<meta charset='windows-1252'>"[..],
            &b"<meta charset=\"windows-1252\">"[..],
            &b"<meta charset=windows-1252>"[..],
            &b"<meta charset = \"windows-1252\">"[..],
            &b"<META CHARSET=WINDOWS-1252>"[..],
            &b"<meta charset = 'windows-1252' />"[..],
        ] {
            assert_eq!(
                decode(page).1,
                "windows-1252",
                "page: {}",
                String::from_utf8_lossy(page)
            );
        }
    }

    #[test]
    fn a_content_type_pragma_is_honoured() {
        assert_eq!(
            decode(
                b"<meta http-equiv=\"content-type\" content=\"text/html; charset=windows-1252\">"
            )
            .1,
            "windows-1252"
        );
    }

    #[test]
    fn a_content_charset_without_the_pragma_is_ignored() {
        assert_eq!(
            decode(b"<meta content=\"text/html; charset=windows-1252\">").1,
            "UTF-8"
        );
    }

    #[test]
    fn a_content_charset_does_not_override_an_earlier_charset_attribute() {
        let page = b"<meta charset=\"utf-8\" http-equiv=\"content-type\" \
                     content=\"text/html; charset=windows-1252\"><p>caf\xC3\xA9</p>";
        let (text, used) = decode(page);
        assert_eq!(used, "UTF-8");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn an_unknown_charset_attribute_voids_the_content_charset() {
        let page =
            b"<meta http-equiv=\"content-type\" content=\"text/html; charset=windows-1252\" \
                     charset=\"frobnicate\">";
        assert_eq!(decode(page).1, "UTF-8");
    }

    #[test]
    fn the_first_of_two_charset_attributes_wins() {
        let (text, used) =
            decode(b"<meta charset=\"windows-1252\" charset=\"utf-8\"><p>caf\xE9</p>");
        assert_eq!(used, "windows-1252");
        assert!(text.contains("café"), "text: {text}");
    }

    #[test]
    fn a_charset_on_an_end_tag_is_ignored() {
        assert_eq!(
            decode(b"</meta charset=\"windows-1252\"><p>caf\xC3\xA9</p>").1,
            "UTF-8"
        );
    }

    #[test]
    fn a_less_than_sign_in_text_does_not_hide_a_later_meta() {
        for page in [
            &b"<p>1 < 2 <meta charset=\"windows-1252\"> caf\xE9</p>"[..],
            &b"<<meta charset=\"windows-1252\">caf\xE9"[..],
        ] {
            assert_eq!(
                decode(page).1,
                "windows-1252",
                "page: {}",
                String::from_utf8_lossy(page)
            );
        }
    }

    #[test]
    fn declared_utf16_labels_are_rewritten_to_utf8() {
        assert_eq!(decode(b"<meta charset=\"utf-16le\">").1, "UTF-8");
        assert_eq!(decode(b"<meta charset=\"utf-16be\">").1, "UTF-8");
    }

    #[test]
    fn a_declared_x_user_defined_label_becomes_windows_1252() {
        assert_eq!(
            decode(b"<meta charset=\"x-user-defined\">").1,
            "windows-1252"
        );
    }
}
