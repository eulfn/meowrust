//! The `view-source:` page: the response bytes decoded and shown as escaped, line-numbered text, with
//! no scripts and no sub-resources of its own.

use meow_nav::view::{BUILT_IN_STYLE, escape};

/// The most response text one source page shows. The body is already fetched under the navigation's
/// own byte cap; this display cap keeps the generated document small, and past it the page says how
/// much was left out instead of dropping it silently.
pub const SOURCE_BYTES: usize = 1 << 20;

/// The page for `url`'s response `bytes`, decoded with the response's declared `charset` (or its BOM
/// or `<meta>` when it declared none), and the encoding that decoding used. Every byte of the text
/// goes through the same escape as the other generated pages; the source is never parsed.
pub fn source_page(url: &str, bytes: &[u8], charset: Option<&str>) -> (String, &'static str) {
    let cut = bytes.len() > SOURCE_BYTES;
    let shown = &bytes[..bytes.len().min(SOURCE_BYTES)];
    let (text, encoding) = meow_net::decode(shown, charset);
    let title = escape(&format!("view-source:{url}"));
    let mut lines = String::new();
    for (i, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        lines.push_str(&format!("{:>5}  {}\n", i + 1, escape(line)));
    }
    if cut {
        lines.push_str(&format!(
            "\n----- source cut at {SOURCE_BYTES} of {} bytes; the rest was not shown -----\n",
            bytes.len()
        ));
    }
    (
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>{BUILT_IN_STYLE}</head>\
             <body style=\"margin:0;background:#ffffff\">\
             <pre style=\"margin:16px;font-family:monospace;white-space:pre-wrap\">{lines}</pre></body></html>"
        ),
        encoding,
    )
}
