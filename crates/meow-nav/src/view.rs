//! How a top-level response that is not an HTML page is shown: an image centered on a grey page, or
//! plain text in a `<pre>`. The choice comes from the response's `Content-Type`; when there is none
//! (a file read from disk, which has no headers), from the name's extension.

use url::Url;

/// The one stylesheet every page this browser generates for itself carries, so the built-in pages
/// (errors, downloads, bookmarks, history, the start page, an image or a text file) follow the
/// desktop colour scheme too (D67). It is inline, so a generated page still fetches nothing.
///
/// The dark rules are `!important` because these pages set their colours as inline `style`
/// attributes, which an author stylesheet otherwise loses to; the scheme itself comes from the
/// document's viewport (`prefers-color-scheme`), which the shell sets from the portal / `GTK_THEME`.
pub const BUILT_IN_STYLE: &str = "<style>\
@media (prefers-color-scheme: dark){\
html,body{background:#1b1b1b!important;color:#e8e8e8!important}\
a{color:#6cb6ff}a:visited{color:#c58af9}\
code,small{color:#b9b9b9}\
input,button{background:#2a2a2a!important;color:#e8e8e8!important;border:1px solid #5a5a5a}\
}</style>";

/// What a top-level response is, as far as showing it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A page: parse the body as HTML.
    Page,
    /// An image: show it, centered, on a grey page.
    Image,
    /// Text: show it in a `<pre>`.
    Text,
}

/// Image media types, and the extensions that stand in for them on a file.
const IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// The extensions that stand in for `text/*` on a file.
const TEXT_EXTENSIONS: [&str; 3] = ["txt", "text", "md"];

/// The kind of a response: its `Content-Type`'s essence decides, or, without one, the URL's name.
///
/// T9 (batch 6): a type that is neither HTML nor XHTML nor an image is shown as text, the way a browser
/// shows JSON and XML. Parsing it as HTML with scripts on turns every API that reflects a parameter into
/// an XSS: the shell used to do that for `application/json`, `application/xml` and
/// `application/octet-stream` alike. A `Content-Disposition: attachment` is a download before this
/// question is asked, so an attachment is unaffected.
pub fn kind(url: &Url, content_type: Option<&str>) -> Kind {
    match content_type.map(essence).filter(|type_| !type_.is_empty()) {
        Some(type_) if type_ == "text/html" || type_ == "application/xhtml+xml" => Kind::Page,
        Some(type_) if IMAGE_TYPES.contains(&type_.as_str()) => Kind::Image,
        Some(_) => Kind::Text,
        None => match extension(url).as_str() {
            ext if IMAGE_EXTENSIONS.contains(&ext) => Kind::Image,
            ext if TEXT_EXTENSIONS.contains(&ext) => Kind::Text,
            _ => Kind::Page,
        },
    }
}

/// The page shown for an image: grey, with the image centered and never larger than the window. The
/// `src` is the URL the body came from, so Blitz fetches the same URL the tab loaded (twice: the
/// top-level load already read the bytes).
pub fn image_page(url: &Url) -> String {
    let name = escape(&title(url));
    format!(
        "<!doctype html><html><head><title>{name}</title>{BUILT_IN_STYLE}</head>\
         <body style=\"margin:0;background:#3b3b3b;display:flex;align-items:center;\
         justify-content:center;min-height:100vh\">\
         <img src=\"{src}\" alt=\"{name}\" style=\"max-width:100%;max-height:100%\"></body></html>",
        src = escape(url.as_str())
    )
}

/// The page shown for a text response: the text, escaped, in a `<pre>` that wraps long lines.
pub fn text_page(url: &Url, text: &str) -> String {
    format!(
        "<!doctype html><html><head><title>{}</title>{BUILT_IN_STYLE}</head>\
         <body style=\"margin:0;background:#ffffff\">\
         <pre style=\"margin:16px;font-family:monospace;white-space:pre-wrap\">{}</pre></body></html>",
        escape(&title(url)),
        escape(text)
    )
}

/// `text/html; charset=utf-8` -> `text/html`.
fn essence(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// The last path segment, which is the name a browser puts in the title.
fn title(url: &Url) -> String {
    let name = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or("");
    if name.is_empty() {
        url.host_str().unwrap_or("").to_owned()
    } else {
        name.to_owned()
    }
}

/// The lowercase extension of the last path segment, `""` when there is none.
fn extension(url: &Url) -> String {
    match title(url).rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// `&`, `<`, `>`, `"` and `'` as entities, so a URL or a body cannot leave the attribute or the text
/// it was put in.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn the_content_type_decides_and_outranks_the_name() {
        for type_ in ["image/png", "image/jpeg", "image/gif", "image/webp"] {
            assert_eq!(kind(&url("http://host/photo"), Some(type_)), Kind::Image);
            assert_eq!(
                kind(
                    &url("http://host/photo"),
                    Some(&format!("{type_}; charset=binary"))
                ),
                Kind::Image
            );
        }
        assert_eq!(
            kind(&url("http://host/note"), Some("text/plain")),
            Kind::Text
        );
        assert_eq!(
            kind(&url("http://host/a.css"), Some("text/css")),
            Kind::Text
        );
        assert_eq!(
            kind(&url("http://host/p.html"), Some("text/html")),
            Kind::Page
        );
        assert_eq!(
            kind(&url("http://host/p"), Some("application/xhtml+xml")),
            Kind::Page
        );
        // A page named .png is still a page. T9: a PDF, JSON or XML has no page of its own and is shown
        // as text — parsing it as HTML is what made a reflecting API an XSS.
        assert_eq!(
            kind(&url("http://host/p.png"), Some("text/html")),
            Kind::Page
        );
        for type_ in ["application/pdf", "application/json", "application/xml"] {
            assert_eq!(
                kind(&url("http://host/p"), Some(type_)),
                Kind::Text,
                "{type_}"
            );
        }
    }

    #[test]
    fn without_a_content_type_the_name_decides() {
        for name in [
            "photo.png",
            "photo.JPG",
            "photo.jpeg",
            "photo.gif",
            "photo.webp",
        ] {
            let u = url(&format!("file:///tmp/{name}"));
            assert_eq!(kind(&u, None), Kind::Image, "{name}");
        }
        assert_eq!(kind(&url("file:///tmp/note.txt"), None), Kind::Text);
        assert_eq!(kind(&url("file:///tmp/page.html"), None), Kind::Page);
        assert_eq!(kind(&url("file:///tmp/no-extension"), None), Kind::Page);
        assert_eq!(kind(&url("file:///tmp/.png"), None), Kind::Page);
        assert_eq!(kind(&url("http://host/a?q=.png"), None), Kind::Page);
    }

    #[test]
    fn the_image_page_centers_the_image_on_a_grey_background() {
        let html = image_page(&url("http://host/dir/photo.png"));
        assert!(html.contains("<title>photo.png</title>"), "{html}");
        assert!(
            html.contains("<img src=\"http://host/dir/photo.png\""),
            "{html}"
        );
        assert!(html.contains("background:#3b3b3b"), "{html}");
        assert!(html.contains("align-items:center"), "{html}");
        assert!(html.contains("justify-content:center"), "{html}");
        assert!(html.contains("max-width:100%"), "{html}");
    }

    #[test]
    fn the_url_is_escaped_into_the_img_src() {
        // The url crate leaves `&` in a query alone, so it must be escaped to stay in the attribute.
        let html = image_page(&url("http://host/a.png?x=1&y=2"));
        assert!(
            html.contains("src=\"http://host/a.png?x=1&amp;y=2\""),
            "{html}"
        );
    }

    #[test]
    fn the_text_page_escapes_the_body_and_shows_a_title() {
        let html = text_page(&url("http://host/note.txt"), "line one\n<b>&two</b>");
        assert!(html.contains("<title>note.txt</title>"), "{html}");
        assert!(html.contains("<pre"), "{html}");
        assert!(
            html.contains("line one\n&lt;b&gt;&amp;two&lt;/b&gt;"),
            "{html}"
        );
        assert!(!html.contains("<b>"), "{html}");
    }
}
