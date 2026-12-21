//! One table for the sub-resource kinds Blitz hands the provider: each kind is judged by its own
//! directive, so a decision that treats one kind like another shows up as a row (S13). The
//! end-to-end proof that the provider is wired to the document's header is `crates/meow-shell`'s
//! tests; these rows pin what the provider itself does with each request shape Blitz sends.

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request, Url};
use meow_net::{MeowNetProvider, ScriptPolicy};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

struct Probe(Sender<Result<(String, Bytes), (String, String)>>);

impl NetHandler for Probe {
    fn bytes(self: Box<Self>, url: String, bytes: Bytes) {
        self.0.send(Ok((url, bytes))).unwrap();
    }
    fn error(self: Box<Self>, url: String, error: String) {
        self.0.send(Err((url, error))).unwrap();
    }
}

fn run(provider: &MeowNetProvider, request: Request) -> Result<(String, Bytes), (String, String)> {
    let (tx, rx) = channel();
    provider.fetch(0, request, Box::new(Probe(tx)));
    rx.recv_timeout(Duration::from_secs(10))
        .expect("handler never called")
}

/// Answers every path with a 2 x 2 PNG header, so an image row has a declared size the provider can
/// charge and a font or frame row still has bytes to deliver.
fn serve() -> String {
    const PNG_2X2: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x02";
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                PNG_2X2.len()
            );
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(PNG_2X2).ok();
        }
    });
    base
}

/// The kind of sub-resource request Blitz makes: its URL extension or `data:` media type, and the
/// `Accept` (if any) the element stamps on it.
#[derive(Clone, Copy, Debug)]
enum Kind {
    Image,
    Font,
    Iframe,
    Stylesheet,
}

impl Kind {
    fn path(self) -> &'static str {
        match self {
            Kind::Image => "/i.png",
            Kind::Font => "/f.woff2",
            Kind::Iframe => "/frame.html",
            Kind::Stylesheet => "/s.css",
        }
    }

    /// Blitz sends an image and an iframe with no `Accept`; a font carries the stamp its `@font-face`
    /// request is marked with and a linked stylesheet Fetch's "style" destination accept.
    fn accept(self) -> Option<&'static str> {
        match self {
            Kind::Stylesheet => Some("text/css,*/*;q=0.1"),
            Kind::Font => Some(FONT_ACCEPT),
            _ => None,
        }
    }

    /// A `data:` URL that names its own media type, with bytes of that kind.
    fn typed(self) -> &'static str {
        match self {
            Kind::Image => "data:image/png;base64,AA",
            Kind::Font => "data:font/woff2;base64,AA",
            Kind::Iframe => "data:text/html,%3Cp%3Ehi",
            Kind::Stylesheet => "data:text/css,body%7B%7D",
        }
    }

    /// A `data:` URL with no media type (or an octet-stream), carrying payload bytes of that kind.
    fn untyped(self) -> &'static str {
        match self {
            Kind::Image => "data:application/octet-stream;base64,iVBORw0KGgo=",
            Kind::Font => "data:application/octet-stream;base64,d09GMgABAAA=",
            Kind::Iframe => "data:,%3Cp%3Ehi",
            Kind::Stylesheet => "data:,body%7B%7D",
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum At {
    SameOrigin,
    CrossOrigin,
    DataTyped,
    DataUntyped,
}

#[derive(Clone, Copy, Debug)]
enum Out {
    Loaded,
    Refused(&'static str),
    /// A kind whose directive (`frame-src`) this build does not implement: the row only requires
    /// that `img-src` never refuses it.
    ImgSrcNever,
}

const IMG_SELF: &str = "img-src 'self'";
const DEFAULT_SELF: &str = "default-src 'self'";
const IMG_NONE: &str = "img-src 'none'";
const FONT_SELF: &str = "font-src 'self'";
const FONT_NONE: &str = "font-src 'none'";

/// The `Accept` vendor/blitz-dom stamps on a font request (`font_request`), the only thing that tells
/// a font apart from the page's other sub-resources at the provider.
const FONT_ACCEPT: &str = "font/*,*/*;q=0.8";

/// One row per request kind Blitz sends, per place it comes from, per policy: an image is judged by
/// `img-src` (with the `default-src` fallback), a stylesheet by `style-src`, a font by `font-src`
/// (with the same fallback), and an iframe by a directive this build does not implement yet, so
/// `img-src` must leave it alone.
#[test]
fn every_sub_resource_kind_is_judged_by_its_own_directive() {
    use At::*;
    use Kind::*;
    use Out::*;
    let same = serve();
    let cross = serve();
    let page = format!("{same}/page.html");
    let rows: &[(Kind, At, &str, Out)] = &[
        // img-src 'self': the page's own images load; a cross-origin or data: image is refused.
        (Image, SameOrigin, IMG_SELF, Loaded),
        (Image, CrossOrigin, IMG_SELF, Refused("img-src")),
        (Image, DataTyped, IMG_SELF, Refused("img-src")),
        (Image, DataUntyped, IMG_SELF, Refused("img-src")),
        (Font, SameOrigin, IMG_SELF, Loaded),
        (Font, CrossOrigin, IMG_SELF, Loaded),
        (Font, DataTyped, IMG_SELF, Loaded),
        (Font, DataUntyped, IMG_SELF, Loaded),
        (Iframe, SameOrigin, IMG_SELF, ImgSrcNever),
        (Iframe, CrossOrigin, IMG_SELF, ImgSrcNever),
        (Iframe, DataTyped, IMG_SELF, ImgSrcNever),
        (Iframe, DataUntyped, IMG_SELF, ImgSrcNever),
        (Stylesheet, SameOrigin, IMG_SELF, Loaded),
        (Stylesheet, CrossOrigin, IMG_SELF, Loaded),
        (Stylesheet, DataTyped, IMG_SELF, Loaded),
        (Stylesheet, DataUntyped, IMG_SELF, Loaded),
        // default-src 'self': the image, stylesheet and font lists fall back to it; frames still
        // have no directive here, so the row only pins that img-src does not judge them.
        (Image, SameOrigin, DEFAULT_SELF, Loaded),
        (Image, CrossOrigin, DEFAULT_SELF, Refused("img-src")),
        (Image, DataTyped, DEFAULT_SELF, Refused("img-src")),
        (Image, DataUntyped, DEFAULT_SELF, Refused("img-src")),
        (Font, SameOrigin, DEFAULT_SELF, Loaded),
        (Font, CrossOrigin, DEFAULT_SELF, Refused("font-src")),
        (Font, DataTyped, DEFAULT_SELF, Refused("font-src")),
        (Font, DataUntyped, DEFAULT_SELF, Refused("font-src")),
        (Iframe, SameOrigin, DEFAULT_SELF, ImgSrcNever),
        (Iframe, CrossOrigin, DEFAULT_SELF, ImgSrcNever),
        (Iframe, DataTyped, DEFAULT_SELF, ImgSrcNever),
        (Iframe, DataUntyped, DEFAULT_SELF, ImgSrcNever),
        (Stylesheet, SameOrigin, DEFAULT_SELF, Loaded),
        (Stylesheet, CrossOrigin, DEFAULT_SELF, Refused("style-src")),
        (Stylesheet, DataTyped, DEFAULT_SELF, Refused("style-src")),
        (Stylesheet, DataUntyped, DEFAULT_SELF, Refused("style-src")),
        // img-src 'none': every image is refused; a stylesheet or font is another directive's
        // business, and frames are not images either.
        (Image, SameOrigin, IMG_NONE, Refused("img-src")),
        (Image, CrossOrigin, IMG_NONE, Refused("img-src")),
        (Image, DataTyped, IMG_NONE, Refused("img-src")),
        (Image, DataUntyped, IMG_NONE, Refused("img-src")),
        (Font, SameOrigin, IMG_NONE, Loaded),
        (Font, CrossOrigin, IMG_NONE, Loaded),
        (Font, DataTyped, IMG_NONE, Loaded),
        (Font, DataUntyped, IMG_NONE, Loaded),
        (Iframe, SameOrigin, IMG_NONE, ImgSrcNever),
        (Iframe, CrossOrigin, IMG_NONE, ImgSrcNever),
        (Iframe, DataTyped, IMG_NONE, ImgSrcNever),
        (Iframe, DataUntyped, IMG_NONE, ImgSrcNever),
        (Stylesheet, SameOrigin, IMG_NONE, Loaded),
        (Stylesheet, CrossOrigin, IMG_NONE, Loaded),
        (Stylesheet, DataTyped, IMG_NONE, Loaded),
        (Stylesheet, DataUntyped, IMG_NONE, Loaded),
        // font-src 'self': the page's own font loads; a cross-origin one and a data: URL, typed or
        // not, are refused by font-src.
        (Font, SameOrigin, FONT_SELF, Loaded),
        (Font, CrossOrigin, FONT_SELF, Refused("font-src")),
        (Font, DataTyped, FONT_SELF, Refused("font-src")),
        (Font, DataUntyped, FONT_SELF, Refused("font-src")),
        // font-src 'none': every font is refused, from every place.
        (Font, SameOrigin, FONT_NONE, Refused("font-src")),
        (Font, CrossOrigin, FONT_NONE, Refused("font-src")),
        (Font, DataTyped, FONT_NONE, Refused("font-src")),
        (Font, DataUntyped, FONT_NONE, Refused("font-src")),
    ];

    for (kind, at, policy, out) in rows {
        let url = match at {
            SameOrigin => format!("{same}{}", kind.path()),
            CrossOrigin => format!("{cross}{}", kind.path()),
            DataTyped => kind.typed().to_owned(),
            DataUntyped => kind.untyped().to_owned(),
        };
        let mut request = Request::get(Url::parse(&url).unwrap());
        if let Some(accept) = kind.accept() {
            request.headers.insert("accept", accept.parse().unwrap());
        }
        let provider = MeowNetProvider::with_policy(&page, Some(ScriptPolicy::parse(policy)));
        let result = run(&provider, request);
        let row = format!("{kind:?} at {at:?} under {policy:?}");
        match out {
            Loaded => assert!(result.is_ok(), "{row}: refused: {result:?}"),
            Refused(directive) => {
                let (_, why) = result.expect_err(&format!("{row}: loaded, expected {directive}"));
                assert!(
                    why.contains(directive),
                    "{row}: refused by something else: {why}"
                );
            }
            ImgSrcNever => {
                if let Err((_, why)) = result {
                    assert!(!why.contains("img-src"), "{row}: img-src judged it: {why}");
                }
            }
        }
    }
}
