//! S13: a response's `Content-Security-Policy` decides which of the document's scripts run. Window-free:
//! each page is fetched from a loopback server that sends the header, then built the way the shell builds
//! it, so the policy travels the path it travels in the browser — header → `Loaded` → `Fetched`/`Page` →
//! `build_page_with_policy` — rather than being handed to the engine directly.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{Document, NodeId};
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use keyboard_types::Modifiers;
use meow_shell::page::PageDoc;

type Log = Arc<Mutex<Vec<String>>>;

/// A loopback server: every `*.js` path answers with `script`, everything else with `body`, both under
/// `headers`. It records the paths it was asked for, so a `<script src>` the policy refused is a request
/// that never happened rather than an error the page could hide.
fn serve(headers: &str, body: String, script: String) -> (String, Log) {
    serve_with(|_| headers.to_owned(), body, script)
}

/// [`serve`] for a header that has to name the port the listener got — a `connect-src` path source does:
/// the closure runs once the socket is bound and sees its port.
fn serve_with(header: impl Fn(u16) -> String, body: String, script: String) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let base = format!("http://{addr}");
    let log: Log = Arc::default();
    let record = log.clone();
    let headers = header(addr.port());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 2048];
            let read = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            record.lock().unwrap().push(path.clone());
            let (content_type, reply) = if path.ends_with(".js") {
                ("text/javascript", script.as_str())
            } else {
                ("text/html", body.as_str())
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n{headers}\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, log)
}

/// A loopback server on `ip` that answers every request with `reply(path)` and records the paths it
/// saw: two of them put the submitting document and a redirect target on different origins.
fn serve_reply(ip: &str, reply: impl Fn(&str) -> String + Send + 'static) -> (String, Log) {
    let listener = TcpListener::bind(format!("{ip}:0")).expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let log: Log = Arc::default();
    let record = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 4096];
            let read = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            record.lock().unwrap().push(path.clone());
            let _ = stream.write_all(reply(&path).as_bytes());
        }
    });
    (base, log)
}

/// [`serve_reply`] with the whole request head given to `reply`, so a test can answer a conditional
/// request (its `If-None-Match`) differently; records every request head it saw.
fn serve_head(ip: &str, reply: impl Fn(&str) -> String + Send + 'static) -> (String, Log) {
    let listener = TcpListener::bind(format!("{ip}:0")).expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let log: Log = Arc::default();
    let record = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 4096];
            let read = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..read]).into_owned();
            record.lock().unwrap().push(head.clone());
            let _ = stream.write_all(reply(&head).as_bytes());
        }
    });
    (base, log)
}

/// An HTTP/1.1 response with a body and the headers a test needs.
fn response(status: &str, extra: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The document `url` serves, built the way the shell builds it: the response's policy goes to the
/// engine with the page.
fn page(url: &str) -> PageDoc {
    let fetched = meow_shell::nav::fetch_page(url).expect("the page loads");
    let mut doc = meow_shell::build_page_with_policy(
        &fetched.html,
        &fetched.final_url,
        None,
        fetched.script_policy.as_ref(),
    );
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

fn text(doc: &PageDoc, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("the log element");
    doc.get_node(node).expect("node").text_content()
}

fn asked(log: &Log, path: &str) -> bool {
    log.lock().unwrap().iter().any(|seen| seen == path)
}

const INLINE: &str = "<script>document.getElementById('log').textContent += 'inline;';</script>";

fn width(doc: &PageDoc, id: &str) -> f64 {
    let node = doc.get_element_by_id(id).expect("the element");
    doc.get_client_bounding_rect(node)
        .expect("a laid out box")
        .width
}

/// A page whose own `<style>` asks for a 123px box; without the sheet a block fills the viewport.
const STYLED_BOX: &str = "<style>#box{width:123px}</style><div id=box>x</div>";

/// `style-src` is enforced for the document's own `<style>` blocks: a header that refuses inline style
/// must leave the block without effect, where a script-only policy used to let it through.
#[test]
fn style_src_none_refuses_a_style_block() {
    let (base, _log) = serve(
        "Content-Security-Policy: style-src 'none'\r\n",
        STYLED_BOX.to_owned(),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    let got = width(&doc, "box");
    assert!(
        got > 200.0,
        "a <style> under style-src 'none' set the box to {got}px"
    );
}

#[test]
fn unsafe_inline_applies_the_style_block() {
    let (base, _log) = serve(
        "Content-Security-Policy: style-src 'unsafe-inline'\r\n",
        STYLED_BOX.to_owned(),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(width(&doc, "box"), 123.0, "the allowed style did not apply");
}

/// A style a script adds after the parse is held to the same policy as one the parser found: under
/// `style-src 'none'` the timer's `style=` write, its `innerHTML` markup and the `<style>` element it
/// appends must all apply nothing, and under `'unsafe-inline'` all three still work.
#[test]
fn a_style_a_script_adds_is_held_to_the_policy() {
    let script = "<script>\
        setTimeout(function () {\
          document.getElementById('box').setAttribute('style', 'width:123px');\
          document.getElementById('inner').innerHTML = '<div id=sp style=\"width:77px\">y</div>';\
          var sheet = document.createElement('style');\
          sheet.textContent = '#box2{width:55px}';\
          document.head.appendChild(sheet);\
        }, 0);</script>";
    let body = format!(
        "<div id=box>x</div><div id=inner></div><div id=box2>x</div><p id=log></p>{script}"
    );
    for (policy, applied) in [
        ("style-src 'none'", false),
        ("style-src 'unsafe-inline'", true),
    ] {
        let (base, _served) = serve(
            &format!("Content-Security-Policy: {policy}\r\n"),
            body.clone(),
            String::new(),
        );
        let mut doc = page(&format!("{base}/page"));
        assert!(
            doc.tick(Instant::now() + Duration::from_millis(10)),
            "{policy}: the timer did not run"
        );
        doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
        for (id, styled) in [("box", 123.0), ("sp", 77.0), ("box2", 55.0)] {
            let got = width(&doc, id);
            if applied {
                assert_eq!(
                    got, styled,
                    "{policy}: the style the script added to #{id} did not apply"
                );
            } else {
                assert!(
                    got > 200.0,
                    "{policy}: a style the script added to #{id} set {got}px"
                );
            }
        }
    }
}

/// A whole `style` block is inline CSS: `style.cssText` is held to `style-src-attr` like a `style=`
/// attribute, so `style-src 'none'` drops the write and `'unsafe-inline'` applies it. A
/// single-property CSSOM write is not the block (see the next test), as a browser has it.
#[test]
fn a_css_text_write_is_held_to_the_style_attribute_policy() {
    let script = "<script>setTimeout(function () {\
        document.getElementById('box').style.cssText = 'width:123px';\
      }, 0);</script>";
    let body = format!("<div id=box>x</div>{script}");
    for (policy, applied) in [
        ("style-src 'none'", false),
        ("style-src 'unsafe-inline'", true),
    ] {
        let (base, _served) = serve(
            &format!("Content-Security-Policy: {policy}\r\n"),
            body.clone(),
            String::new(),
        );
        let mut doc = page(&format!("{base}/page"));
        assert!(
            doc.tick(Instant::now() + Duration::from_millis(10)),
            "{policy}: the timer did not run"
        );
        doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
        let got = width(&doc, "box");
        if applied {
            assert_eq!(got, 123.0, "{policy}: the cssText write did not apply");
        } else {
            assert!(
                got > 200.0,
                "{policy}: a cssText write applied under a policy that refuses the attribute: {got}px"
            );
        }
    }
}

/// A single property is CSSOM, not the declaration block: `style.width = …` still applies under
/// `style-src 'none'`, which polices the block and the attribute only.
#[test]
fn a_style_property_write_survives_a_style_none_policy() {
    let script = "<script>setTimeout(function () {\
        document.getElementById('box').style.width = '123px';\
      }, 0);</script>";
    let body = format!("<div id=box>x</div>{script}");
    let (base, _served) = serve(
        "Content-Security-Policy: style-src 'none'\r\n",
        body,
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    assert!(
        doc.tick(Instant::now() + Duration::from_millis(10)),
        "the timer did not run"
    );
    doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
    assert_eq!(
        width(&doc, "box"),
        123.0,
        "a single-property CSSOM write was scrubbed"
    );
}

/// A fragment a page inserts is inline CSS like the markup the parser read at load, so
/// `style-src-attr` judges a `style=` attribute inside it, and the rule the load path applies is the
/// one here too: the attribute is dropped, the rest of the markup still lands. `innerHTML`, the
/// `outerHTML` setter and `insertAdjacentHTML` all build their nodes through that one fragment parse.
#[test]
fn a_style_attribute_in_an_inserted_fragment_is_held_to_the_policy() {
    let script = "<script>setTimeout(function () {\
        document.getElementById('a').innerHTML = '<div id=k style=\"width:123px\">x</div>';\
        document.getElementById('b').outerHTML = '<div id=b style=\"width:123px\">x</div>';\
        document.getElementById('c').insertAdjacentHTML('afterend', '<div id=d style=\"width:123px\">x</div>');\
      }, 0);</script>";
    let body = format!("<div id=a>x</div><div id=b>x</div><div id=c>x</div>{script}");
    for (policy, applied) in [
        ("style-src 'none'", false),
        ("style-src 'unsafe-inline'", true),
    ] {
        let (base, _served) = serve(
            &format!("Content-Security-Policy: {policy}\r\n"),
            body.clone(),
            String::new(),
        );
        let mut doc = page(&format!("{base}/page"));
        assert!(
            doc.tick(Instant::now() + Duration::from_millis(10)),
            "{policy}: the timer did not run"
        );
        doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
        for (id, route) in [
            ("k", "innerHTML"),
            ("b", "outerHTML"),
            ("d", "insertAdjacentHTML"),
        ] {
            let got = width(&doc, id);
            if applied {
                assert_eq!(
                    got, 123.0,
                    "{policy}: {route}'s style attribute did not apply"
                );
            } else {
                assert!(
                    got > 200.0,
                    "{policy}: {route} applied a style attribute the policy refuses: {got}px"
                );
            }
        }
    }
}

/// `document.write` inserts its markup through that same fragment parse (a write appends here, no
/// implicit `document.open`), so a `style=` attribute it carries is judged the same way.
#[test]
fn a_style_attribute_in_a_written_fragment_is_held_to_the_policy() {
    let script = "<script>setTimeout(function () {\
        document.write('<div id=w style=\"width:123px\">x</div>');\
      }, 0);</script>";
    let body = format!("<p id=log>x</p>{script}");
    for (policy, applied) in [
        ("style-src 'none'", false),
        ("style-src 'unsafe-inline'", true),
    ] {
        let (base, _served) = serve(
            &format!("Content-Security-Policy: {policy}\r\n"),
            body.clone(),
            String::new(),
        );
        let mut doc = page(&format!("{base}/page"));
        assert!(
            doc.tick(Instant::now() + Duration::from_millis(10)),
            "{policy}: the timer did not run"
        );
        doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
        let got = width(&doc, "w");
        if applied {
            assert_eq!(
                got, 123.0,
                "{policy}: the written style attribute did not apply"
            );
        } else {
            assert!(
                got > 200.0,
                "{policy}: document.write applied a style attribute the policy refuses: {got}px"
            );
        }
    }
}

/// The other attribute-level routes a review named carry no write in this DOM subset, so a page cannot
/// reach the `style` attribute through them: `setAttributeNS`, `setAttributeNode`, `setNamedItem` and
/// `createAttribute` are absent (a call is a `TypeError`) and `attributes` is a read-only snapshot.
/// What does exist stays untouched by the policy: a non-style `setAttribute` writes, and a
/// single-property CSSOM change still applies (the block and the attribute are what it polices).
#[test]
fn no_attribute_member_carries_a_style_write_past_the_policy() {
    let script = "<script>setTimeout(function () {\
        var el = document.getElementById('box');\
        var out = [];\
        out.push(typeof el.setAttributeNS, typeof el.setAttributeNode, typeof el.setNamedItem,\
                 typeof document.createAttribute, typeof el.attributes.setNamedItem);\
        try { el.attributes.setNamedItem(null); out.push('named-set'); }\
        catch (e) { out.push('named:' + e.name); }\
        el.setAttribute('data-x', 'v');\
        el.style.width = '123px';\
        out.push(el.getAttribute('data-x'));\
        document.getElementById('out').textContent = out.join('|');\
      }, 0);</script>";
    let body = format!("<div id=box>x</div><p id=out></p>{script}");
    let (base, _served) = serve(
        "Content-Security-Policy: style-src 'none'\r\n",
        body,
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    assert!(
        doc.tick(Instant::now() + Duration::from_millis(10)),
        "the timer did not run"
    );
    assert_eq!(
        text(&doc, "out"),
        "undefined|undefined|undefined|undefined|undefined|named:TypeError|v"
    );
    doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
    assert_eq!(
        width(&doc, "box"),
        123.0,
        "a single-property CSSOM write was scrubbed"
    );
}

/// A CSSOM clear is a real removal: `cssText = ''` and `removeProperty` must drop the parsed
/// declaration, not leave the old style block in place. A modal that hides itself with an inline
/// `display:none` and later clears `cssText` must show again.
#[test]
fn clearing_a_style_through_cssom_removes_the_declaration() {
    for script in [
        "<script>setTimeout(function () {\
           document.getElementById('box').style.cssText = '';\
         }, 0);</script>"
            .to_owned(),
        "<script>setTimeout(function () {\
           document.getElementById('box').style.removeProperty('width');\
         }, 0);</script>"
            .to_owned(),
    ] {
        let body = format!("<div id=box style=\"width:50px\">x</div>{script}");
        let (base, _served) = serve("", body, String::new());
        let mut doc = page(&format!("{base}/page"));
        assert!(
            doc.tick(Instant::now() + Duration::from_millis(10)),
            "the timer did not run"
        );
        doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
        let got = width(&doc, "box");
        assert!(
            got > 200.0,
            "a cleared width declaration stayed in the style block: {got}px"
        );
    }
}

/// Wait up to `wait` for the server to have been asked for `path`, so a refused request and a
/// slow one are told apart without a blind sleep.
fn asked_within(log: &Log, path: &str, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        if asked(log, path) {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    asked(log, path)
}

/// `img-src` (falling back to `default-src`) holds the images a page names: a refused one is never
/// fetched, so a tracking pixel cannot report the visit.
#[test]
fn img_src_none_never_fetches_the_pages_images() {
    for (policy, fetched) in [
        ("img-src 'none'", false),
        ("img-src 'self'", true),
        ("default-src 'none'", false),
    ] {
        let (base, log) = serve(
            &format!("Content-Security-Policy: {policy}\r\n"),
            "<img src=\"/i.png\"><div id=box>x</div>".to_owned(),
            String::new(),
        );
        let doc = page(&format!("{base}/page"));
        let seen = asked_within(&log, "/i.png", Duration::from_millis(500));
        assert_eq!(seen, fetched, "{policy}: /i.png was requested={seen}");
        assert!(
            width(&doc, "box") > 200.0,
            "{policy}: the page did not lay out"
        );
    }
}

/// The directive decides a `data:` image whose URL names no media type too: refused, its bytes are
/// never decoded; allowed, the same bytes are. Blitz asks for an image without an `Accept`, so the
/// `data:` URL itself is all there is to classify.
#[test]
fn img_src_none_never_decodes_a_data_url_that_names_no_media_type() {
    const PIXEL: &str = "data:;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let body = format!("<img id=pic src=\"{PIXEL}\"><div id=box>x</div>");

    let (base, _) = serve(
        "Content-Security-Policy: img-src 'none'\r\n",
        body.clone(),
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    let pic = doc
        .query_selector("#pic")
        .expect("the query")
        .expect("the image element");
    assert!(
        !poll_decoded(&mut doc, pic),
        "a refused data: image was decoded"
    );
    assert!(width(&doc, "box") > 200.0, "the page did not lay out");

    let (base, _) = serve("", body, String::new());
    let mut doc = page(&format!("{base}/page"));
    let pic = doc
        .query_selector("#pic")
        .expect("the query")
        .expect("the image element");
    assert!(
        poll_decoded(&mut doc, pic),
        "an allowed data: image was never decoded"
    );
}

/// Resolve frames until the image at `id` has decoded, bounded so a refusal cannot hang the test.
fn poll_decoded(doc: &mut PageDoc, id: NodeId) -> bool {
    let start = Instant::now();
    let deadline = start + Duration::from_secs(3);
    while Instant::now() < deadline {
        doc.resolve_frame(Timestamp::from_duration(start.elapsed()));
        let decoded = doc
            .get_node(id)
            .and_then(|n| n.element_data())
            .and_then(|e| e.image_data())
            .is_some();
        if decoded {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

/// The directive decides every image URL, including a `data:` one (decoded, never fetched), and a
/// policy for another resource kind says nothing about images.
#[test]
fn img_src_judges_every_image_url_including_data() {
    let doc = "https://example.test/page";
    let none = meow_net::ScriptPolicy::parse("img-src 'none'");
    assert!(!none.allows_image(doc, "data:image/png;base64,AA"));
    assert!(!none.allows_image(doc, "https://example.test/i.png"));
    let data = meow_net::ScriptPolicy::parse("img-src data:");
    assert!(data.allows_image(doc, "data:image/png;base64,AA"));
    assert!(!data.allows_image(doc, "https://example.test/i.png"));
    let own = meow_net::ScriptPolicy::parse("img-src 'self'");
    assert!(own.allows_image(doc, "https://example.test/i.png"));
    assert!(!own.allows_image(doc, "https://other.test/i.png"));
    assert!(
        !meow_net::ScriptPolicy::parse("default-src 'none'")
            .allows_image(doc, "https://example.test/i.png")
    );
    assert!(
        meow_net::ScriptPolicy::parse("script-src 'none'")
            .allows_image(doc, "https://example.test/i.png")
    );
    assert!(meow_net::ScriptPolicy::parse("").allows_image(doc, "https://example.test/i.png"));
}

/// `font-src` (falling back to `default-src`) holds the fonts a page's stylesheets name: under
/// `font-src 'none'` the font server is never asked, where the same page without the header fetches
/// it.
#[test]
fn font_src_none_never_fetches_the_pages_font() {
    const FACE: &str = "<style>@font-face{font-family:face;src:url(/f.woff2) format('woff2')}\
                         #box{font-family:face}</style><div id=box>x</div>";
    for (header, fetched) in [
        ("Content-Security-Policy: font-src 'none'\r\n", false),
        ("", true),
    ] {
        let (base, log) = serve(header, FACE.to_owned(), String::new());
        let doc = page(&format!("{base}/page"));
        let seen = asked_within(&log, "/f.woff2", Duration::from_millis(500));
        assert_eq!(seen, fetched, "{header:?}: /f.woff2 was requested={seen}");
        assert!(
            width(&doc, "box") > 200.0,
            "{header:?}: the page did not lay out"
        );
    }
}

/// A loopback server for a page and its stylesheet: a `.css` path answers `sheet` as `text/css`,
/// everything else answers `page` as `text/html`, and every path is recorded. `header` is the
/// response header block (the page's `Content-Security-Policy` or nothing).
fn serve_site(header: &str, page: String, sheet: String) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let log: Log = Arc::default();
    let record = log.clone();
    let header = header.to_owned();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 2048];
            let read = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            record.lock().unwrap().push(path.clone());
            let (content_type, reply) = if path.ends_with(".css") {
                ("text/css", sheet.as_str())
            } else {
                ("text/html", page.as_str())
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n{header}\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, log)
}

/// Resolve frames until the element at `id` lays out `want` pixels wide, bounded so a sheet the
/// policy refused cannot hang the test.
fn poll_width(doc: &mut PageDoc, id: &str, want: f64) -> bool {
    let start = Instant::now();
    let deadline = start + Duration::from_secs(3);
    while Instant::now() < deadline {
        doc.resolve_frame(Timestamp::from_duration(start.elapsed()));
        if (width(doc, id) - want).abs() < 0.5 {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

/// `style-src` holds a linked stylesheet the way `img-src` holds an image: a page under
/// `style-src 'self'` never asks another site for its sheet, while its own same-origin sheet still
/// applies; a page with no policy loads the other site's sheet and applies it.
#[test]
fn style_src_self_never_fetches_another_sites_stylesheet() {
    let (other, other_log) = serve_site("", String::new(), "#box{width:321px}".to_owned());
    let html = format!(
        "<!doctype html><html><head><link rel=stylesheet href=\"{other}/x.css\">\
         <link rel=stylesheet href=\"/own.css\"></head><body><div id=box>x</div></body></html>"
    );
    let (base, log) = serve_site(
        "Content-Security-Policy: style-src 'self'\r\n",
        html,
        "#box{width:123px}".to_owned(),
    );
    let mut doc = page(&format!("{base}/page"));
    let seen = asked_within(&other_log, "/x.css", Duration::from_millis(500));
    assert!(
        !seen,
        "style-src 'self' let the page ask another site for its stylesheet"
    );
    assert!(
        asked(&log, "/own.css"),
        "the same-origin sheet was not requested"
    );
    assert!(
        poll_width(&mut doc, "box", 123.0),
        "the same-origin sheet never applied: width {}",
        width(&doc, "box")
    );

    // No policy: the other site's sheet is fetched and applied, as before the directive existed.
    let (other, other_log) = serve_site("", String::new(), "#box{width:321px}".to_owned());
    let html = format!(
        "<!doctype html><html><head><link rel=stylesheet href=\"{other}/x.css\"></head>\
         <body><div id=box>x</div></body></html>"
    );
    let (base, _log) = serve_site("", html, String::new());
    let mut doc = page(&format!("{base}/page"));
    assert!(
        asked_within(&other_log, "/x.css", Duration::from_millis(500)),
        "a page with no policy did not fetch the linked stylesheet"
    );
    assert!(
        poll_width(&mut doc, "box", 321.0),
        "a page with no policy did not apply the linked stylesheet: width {}",
        width(&doc, "box")
    );
}

/// A same-origin stylesheet the policy allows may not be redirected to one it would refuse: every
/// hop is judged, so the other site is never asked. The test above pins the URL the page named;
/// this pins a hop only the first server named.
#[test]
fn a_stylesheet_redirect_is_judged_again_on_each_hop() {
    let (other, other_log) = serve_site("", String::new(), "#box{width:321px}".to_owned());
    let location = format!("{other}/x.css");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let log: Log = Arc::default();
    let record = log.clone();
    let html = "<!doctype html><html><head><link rel=stylesheet href=\"/own.css\"></head>\
                <body><div id=box>x</div></body></html>";
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 2048];
            let read = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            record.lock().unwrap().push(path.clone());
            let response = if path == "/own.css" {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\
                     Connection: close\r\n\r\n"
                )
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\
                     Content-Security-Policy: style-src 'self'\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{html}",
                    html.len()
                )
            };
            stream.write_all(response.as_bytes()).ok();
        }
    });
    let doc = page(&format!("{base}/page"));
    assert!(
        asked_within(&log, "/own.css", Duration::from_millis(500)),
        "the same-origin sheet was not requested"
    );
    assert!(
        !asked_within(&other_log, "/x.css", Duration::from_millis(500)),
        "style-src 'self' let a redirect carry the sheet to another site"
    );
    assert!(
        (width(&doc, "box") - 321.0).abs() > 0.5,
        "the refused stylesheet applied: width {}",
        width(&doc, "box")
    );
}

/// The directive decides a stylesheet URL: `'self'` admits the page's own origin only, `default-src`
/// stands in when `style-src` is absent, a list for another kind says nothing, and a list left with
/// no judgeable source refuses every sheet.
#[test]
fn style_src_judges_a_stylesheet_url() {
    let doc = "https://example.test/page";
    let own = "https://example.test/s.css";
    let other = "https://other.test/s.css";
    let none = meow_net::ScriptPolicy::parse("style-src 'none'");
    assert!(!none.allows_stylesheet(doc, own));
    assert!(!none.allows_stylesheet(doc, other));
    let itself = meow_net::ScriptPolicy::parse("style-src 'self'");
    assert!(itself.allows_stylesheet(doc, own));
    assert!(!itself.allows_stylesheet(doc, other));
    let fallback = meow_net::ScriptPolicy::parse("default-src 'none'");
    assert!(!fallback.allows_stylesheet(doc, own));
    let scripts = meow_net::ScriptPolicy::parse("script-src 'none'");
    assert!(scripts.allows_stylesheet(doc, other));
    assert!(
        !meow_net::ScriptPolicy::parse("style-src 'report-sample'").allows_stylesheet(doc, other),
        "an unjudgeable style-src admitted a sheet"
    );
    assert!(meow_net::ScriptPolicy::parse("").allows_stylesheet(doc, other));
    // A linked sheet cannot carry the element's nonce to the provider, which sees only its URL, so
    // a nonce-only list refuses it: the policy fails closed where it cannot judge.
    let nonce_only = meow_net::ScriptPolicy::parse("style-src 'nonce-AbC+/123'");
    assert!(!nonce_only.allows_stylesheet(doc, own));
}

/// A nonce still admits the `<style>` element a script builds with it under a nonce-only policy.
#[test]
fn a_nonce_lets_a_script_add_its_style_block() {
    let (base, _served) = serve(
        "Content-Security-Policy: style-src 'nonce-AbC+/123'\r\n",
        "<div id=box>x</div><script>\
         setTimeout(function () {\
           var sheet = document.createElement('style');\
           sheet.setAttribute('nonce', 'AbC+/123');\
           sheet.textContent = '#box{width:123px}';\
           document.head.appendChild(sheet);\
         }, 0);</script>"
            .to_owned(),
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    assert!(
        doc.tick(Instant::now() + Duration::from_millis(10)),
        "the timer did not run"
    );
    doc.resolve_frame(Timestamp::from_duration(Duration::from_millis(16)));
    assert_eq!(
        width(&doc, "box"),
        123.0,
        "a nonced <style> the script added was refused"
    );
}

/// `default-src` is the fallback when no `style-src` is named, as it is for scripts.
#[test]
fn default_src_none_refuses_a_style_block() {
    let (base, _log) = serve(
        "Content-Security-Policy: default-src 'none'\r\n",
        STYLED_BOX.to_owned(),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    let got = width(&doc, "box");
    assert!(
        got > 200.0,
        "default-src 'none' let a <style> set the box to {got}px"
    );
}

/// A nonce on the `<style>` element authorises it, the way it does for an inline script.
#[test]
fn a_nonce_allows_its_style_block() {
    let (base, _log) = serve(
        "Content-Security-Policy: style-src 'nonce-AbC+/123'\r\n",
        "<style nonce=\"AbC+/123\">#box{width:123px}</style><div id=box>x</div>".to_owned(),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(width(&doc, "box"), 123.0, "the nonced style did not apply");
}

/// A `style=` attribute is inline style too: refused it is removed, allowed it applies.
#[test]
fn a_style_attribute_follows_the_policy() {
    let body = "<div id=box style=\"width:123px\">x</div>".to_owned();
    for (policy, expected) in [
        ("style-src 'none'", false),
        ("style-src 'unsafe-inline'", true),
    ] {
        let (base, _log) = serve(
            &format!("Content-Security-Policy: {policy}\r\n"),
            body.clone(),
            String::new(),
        );
        let doc = page(&format!("{base}/page"));
        let got = width(&doc, "box");
        if expected {
            assert_eq!(
                got, 123.0,
                "{policy}: the allowed style attribute did not apply"
            );
        } else {
            assert!(
                got > 200.0,
                "{policy}: a refused style attribute set {got}px"
            );
        }
    }
}

/// A page's `<style>` blocks and `style=` attributes are held apart: `style-src-elem` governs the
/// block, `style-src-attr` the attribute, and `style-src` is the fallback for the one that is absent.
#[test]
fn style_src_attr_holds_style_attributes_and_elem_holds_style_blocks() {
    let body = format!("{STYLED_BOX}<div id=attr style=\"width:77px\">y</div>");

    let (base, _log) = serve(
        "Content-Security-Policy: style-src 'unsafe-inline'; style-src-attr 'none'\r\n",
        body.clone(),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        width(&doc, "box"),
        123.0,
        "style-src-attr 'none' refused the style block"
    );
    assert!(
        width(&doc, "attr") > 200.0,
        "a style attribute ran under style-src-attr 'none'"
    );

    let (base, _log) = serve(
        "Content-Security-Policy: style-src-elem 'none'; style-src 'unsafe-inline'\r\n",
        body,
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert!(
        width(&doc, "box") > 200.0,
        "a style block ran under style-src-elem 'none'"
    );
    assert_eq!(
        width(&doc, "attr"),
        77.0,
        "style-src-elem 'none' refused the style attribute"
    );
}

#[test]
fn an_inline_script_does_not_run_under_script_src_none() {
    let (base, _log) = serve(
        "Content-Security-Policy: script-src 'none'\r\n",
        format!("<p id=log></p>{INLINE}"),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "",
        "an inline script ran under script-src 'none'"
    );
}

#[test]
fn self_lets_the_same_hosts_script_run() {
    let (base, log) = serve(
        "Content-Security-Policy: script-src 'self'\r\n",
        "<p id=log></p><script src=\"/s.js\"></script>".to_owned(),
        "document.getElementById('log').textContent += 'self;';".to_owned(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(text(&doc, "log"), "self;", "a same-host script was refused");
    assert!(
        asked(&log, "/s.js"),
        "the same-host script was never fetched"
    );
}

/// CSP3: a hash source admits exactly the inline script whose bytes it digests; the second, unhashed
/// inline script on the same page must not run, and a hash-only policy no longer fails open.
#[test]
fn a_hash_source_runs_only_the_script_it_hashes() {
    let hashed = "document.getElementById('log').textContent += 'hashed;';";
    let (base, _log) = serve(
        "Content-Security-Policy: script-src 'sha256-IS4fWbErauGMAcd+enBfeQVk0Ckh1sNFjAkgEPWrR5w='\r\n",
        format!(
            "<p id=log></p><script>{hashed}</script>\
             <script>document.getElementById('log').textContent += 'plain;';</script>"
        ),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "hashed;",
        "the hashed script did not run, or the unhashed one did"
    );
}

#[test]
fn a_foreign_hosts_script_is_never_fetched() {
    let (foreign, foreign_log) = serve(
        "",
        "<p>x</p>".to_owned(),
        "document.getElementById('log').textContent += 'foreign;';".to_owned(),
    );
    let (base, _log) = serve(
        "Content-Security-Policy: script-src 'self'\r\n",
        format!("<p id=log></p><script src=\"{foreign}/f.js\"></script>"),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "",
        "a script from another origin ran under script-src 'self'"
    );
    assert!(
        !asked(&foreign_log, "/f.js"),
        "the refused script was fetched anyway"
    );
}

#[test]
fn script_src_none_blocks_the_inline_and_the_external_script_alike() {
    let (base, log) = serve(
        "Content-Security-Policy: script-src 'none'\r\n",
        format!("<p id=log></p>{INLINE}<script src=\"/s.js\"></script>"),
        "document.getElementById('log').textContent += 'self;';".to_owned(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(text(&doc, "log"), "", "a script ran under 'none'");
    assert!(!asked(&log, "/s.js"), "the blocked src was fetched anyway");
}

/// A policy declared only in the document's own markup is applied to its scripts: the common shape for
/// a static site, which has no server to send the header.
#[test]
fn a_meta_only_policy_refuses_inline_and_never_fetches_the_external_script() {
    let (base, log) = serve(
        "",
        format!(
            "<meta http-equiv=\"content-security-policy\" content=\"script-src 'none'\">\
             <p id=log></p>{INLINE}<script src=\"/s.js\"></script>"
        ),
        "document.getElementById('log').textContent += 'self;';".to_owned(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "",
        "an inline script ran under the document's meta policy"
    );
    assert!(
        !asked(&log, "/s.js"),
        "the meta-refused script was fetched anyway"
    );
}

/// A page's own meta policy cannot loosen the response header: a script must satisfy both.
#[test]
fn a_meta_unsafe_inline_cannot_reopen_a_header_script_src_none() {
    let (base, _log) = serve(
        "Content-Security-Policy: script-src 'none'\r\n",
        format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'unsafe-inline'\">\
             <p id=log></p>{INLINE}"
        ),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "",
        "a meta policy's 'unsafe-inline' reopened a header's 'none'"
    );
}

/// CSP3 enforces every `<meta http-equiv="Content-Security-Policy">`, not just the first: a later
/// stricter policy must intersect an earlier looser one, or a page could hide its real policy behind
/// a permissive first tag.
#[test]
fn every_meta_policy_is_intersected() {
    let (base, _log) = serve(
        "",
        format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'unsafe-inline'\">\
             <meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'none'\">\
             <p id=log></p>{INLINE}"
        ),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "",
        "the second meta policy was ignored, so its 'none' did not close the first one's 'unsafe-inline'"
    );
}

/// A meta policy that lists only a hash is not unusable: it admits exactly the scripts it hashes, so an
/// inline script it does not hash is refused (CSP3). This is the fail-open the hash work removed.
#[test]
fn a_hash_only_meta_policy_refuses_an_unmatched_inline_script() {
    let (base, _log) = serve(
        "",
        format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'sha256-AAAA'\">\
             <p id=log></p>{INLINE}"
        ),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "",
        "a hash-only meta policy ran an inline script it did not hash"
    );
}

#[test]
fn an_unsafe_inline_page_is_unchanged() {
    let (base, _log) = serve(
        "Content-Security-Policy: script-src 'unsafe-inline'\r\n",
        format!("<p id=log></p>{INLINE}"),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "inline;",
        "a policy with 'unsafe-inline' took the page's own script away"
    );
}

/// A script the page adds with `createElement` is held to the same rule as one the parser found: under
/// `'self' 'nonce-abc'` the creator runs (its nonce is the one the policy names), the inline script it
/// appends does not, and the same-host one it appends does.
#[test]
fn a_script_the_page_adds_is_held_to_the_same_rule() {
    let (base, log) = serve(
        "Content-Security-Policy: script-src 'self' 'nonce-abc'\r\n",
        "<p id=log></p><script nonce=abc>\
         function log(x) { document.getElementById('log').textContent += x; }\
         var inline = document.createElement('script');\
         inline.textContent = \"log('added-inline;')\";\
         document.body.appendChild(inline);\
         var same = document.createElement('script');\
         same.src = '/s.js';\
         document.body.appendChild(same);\
         log('creator;');</script>"
            .to_owned(),
        "log('same-host;');".to_owned(),
    );
    let mut doc = page(&format!("{base}/page"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !text(&doc, "log").contains("same-host;") && Instant::now() < deadline {
        doc.tick(Instant::now());
        thread::sleep(Duration::from_millis(5));
    }
    let seen = text(&doc, "log");
    assert!(
        seen.contains("creator;"),
        "the nonce-protected creator did not run: {seen}"
    );
    assert!(
        !seen.contains("added-inline;"),
        "an inline script the page added ran under 'self': {seen}"
    );
    assert!(
        seen.contains("same-host;"),
        "a same-host script the page added was refused: {seen}"
    );
    assert!(
        asked(&log, "/s.js"),
        "the same-host added script was never fetched"
    );
}

/// 6079b2b review 1, end to end: a nonce is mixed-case base64 in practice, and a policy naming it must
/// let the parser's script through — the parser lowercased the policy's copy, so the page lost its own
/// script while the policy looked right.
#[test]
fn a_mixed_case_nonce_runs_the_script_it_marks() {
    let (base, _log) = serve(
        "Content-Security-Policy: script-src 'nonce-AbC+/123'\r\n",
        "<p id=log></p><script nonce=\"AbC+/123\">\
         document.getElementById('log').textContent += 'nonce;';</script>"
            .to_owned(),
        String::new(),
    );
    let doc = page(&format!("{base}/page"));
    assert_eq!(
        text(&doc, "log"),
        "nonce;",
        "a mixed-case nonce was refused"
    );
}

/// `form-action 'none'` refuses a scripted submit before it is queued: nothing reaches the server, the
/// `LinkNav` the window reads stays empty, and the page stays in place. `'self'` admits the document's
/// own action and refuses one whose origin is another host, and no policy admits everything.
#[test]
fn form_action_refuses_a_submit_the_policy_does_not_allow() {
    let body = |action: &str| {
        format!(
            "<!doctype html><title>f</title><body><form id=f action=\"{action}\" method=post>\
             <input name=x value=1></form><p id=log></p><script>\
             setTimeout(function () {{ document.getElementById('f').submit();\
             document.getElementById('log').textContent = 'submitted'; }}, 0);\
             </script></body>"
        )
    };
    let run = |headers: &str, action: &str| {
        let (base, log) = serve(headers, body(action), String::new());
        let mut doc = page(&format!("{base}/page.html"));
        let links = meow_shell::interact::LinkNav::new(|| {});
        doc.set_navigation_provider(Arc::new(links.clone()));
        doc.deliver_pending_navigation(&links);
        assert!(
            doc.tick(Instant::now() + Duration::from_secs(1)),
            "the timer did not run"
        );
        let queued = links.take_last_for(doc.id()).is_some();
        (queued, text(&doc, "log"), asked(&log, "/save"))
    };

    let (queued, ran, sent) = run("Content-Security-Policy: form-action 'none'\r\n", "/save");
    assert_eq!(ran, "submitted", "the page did not stay in place");
    assert!(!queued, "a submit under form-action 'none' was queued");
    assert!(!sent, "a refused submit still reached the server");

    let (queued, _, _) = run("Content-Security-Policy: form-action 'self'\r\n", "/save");
    assert!(
        queued,
        "form-action 'self' refused the document's own action"
    );

    let (queued, _, _) = run("", "/save");
    assert!(queued, "a page with no policy refused its submit");

    let (queued, _, _) = run(
        "Content-Security-Policy: form-action 'self'\r\n",
        "http://127.0.0.1:9/save",
    );
    assert!(
        !queued,
        "form-action 'self' queued a submit to a foreign origin"
    );
}

/// `form-action` is judged on every redirect hop end to end: a submit the policy allows can answer
/// 302 to an origin it refuses, and that hop must get no request. The refused landing is a page the
/// shell never shows or records, so the document on screen stays — the queue path's no-request
/// refusal, one hop later.
#[test]
fn a_submit_redirected_off_its_form_action_is_refused_and_the_page_stays() {
    let (second, seen) = serve_reply("127.0.0.2", |_| response("200 OK", "", "leaked"));
    let target = format!("{second}/landing");
    let document = "<!doctype html><title>f</title><body>\
        <form id=f action=\"/save\" method=post><input name=x value=1></form></body>";
    let (first, _) = serve_reply("127.0.0.1", move |path| match path {
        "/save" => response("302 Found", &format!("Location: {target}\r\n"), ""),
        _ => response(
            "200 OK",
            "Content-Security-Policy: form-action 'self'\r\n",
            document,
        ),
    });
    let fetched = meow_shell::nav::fetch_page(&format!("{first}/page")).expect("the page loads");
    assert!(
        fetched.script_policy.is_some(),
        "the fixture's form-action did not parse"
    );
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    let page = nav.submit(
        &fetched.final_url,
        format!("{first}/save").parse().unwrap(),
        "application/x-www-form-urlencoded",
        b"x=1",
        fetched.script_policy.as_ref(),
    );
    assert!(page.refused, "the refused redirect landed as a page");
    assert!(
        seen.lock().unwrap().is_empty(),
        "the refused origin was sent the form body: {:?}",
        seen.lock().unwrap()
    );
    assert!(
        nav.back_next().is_none(),
        "a refused submit entered history"
    );
}

/// A GET form is a top-level navigation like a POST: its `form-action` is judged on every redirect
/// hop, so an allowed action that answers 302 to a refused URL never gets the form's query. The
/// refused landing is never shown or recorded, so the document on screen stays.
#[test]
fn a_get_form_redirected_off_its_form_action_is_refused_and_stays() {
    let (second, seen) = serve_reply("127.0.0.2", |_| response("200 OK", "", "leaked"));
    let target = format!("{second}/landing");
    let (first, _) = serve_reply("127.0.0.1", move |path| match path.split('?').next() {
        Some("/save") => response("302 Found", &format!("Location: {target}\r\n"), ""),
        _ => response(
            "200 OK",
            "Content-Security-Policy: form-action 'self'\r\n",
            "<!doctype html><title>f</title>",
        ),
    });
    let fetched = meow_shell::nav::fetch_page(&format!("{first}/page")).expect("the page loads");
    let policy = fetched
        .script_policy
        .expect("the fixture's form-action did not parse");
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    nav.enter(&format!("{first}/page"));
    // The GET form's own navigation: the action is allowed, the 302 hop is not.
    let next = nav.form_get_next(
        format!("{first}/save?q=secret").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        Some(&policy),
    );
    let page = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()),
        meow_shell::nav::Next::Page(_) => panic!("a GET form queued no load"),
    };
    assert!(page.refused, "the refused redirect landed as a page");
    assert!(
        seen.lock().unwrap().is_empty(),
        "the refused origin was sent the form's query: {:?}",
        seen.lock().unwrap()
    );
}

/// A stale copy filed under an allowed action whose bytes came from a redirect to a URL the page's
/// `form-action` refuses is not served to a GET form when the revalidation answers 304: the stored
/// copy is judged at the URL it came from, as a fresh hit is.
#[test]
fn a_get_form_does_not_serve_a_revalidated_copy_from_a_refused_redirect() {
    let (second, _) = serve_reply("127.0.0.2", |path| match path {
        "/landing" => response(
            "200 OK",
            "Cache-Control: no-cache\r\nETag: \"v1\"\r\n",
            "<!doctype html><title>leaked</title>",
        ),
        _ => response("404 Not Found", "", ""),
    });
    let target = format!("{second}/landing");
    let location = target.clone();
    let (first, heads) = serve_head("127.0.0.1", move |head| {
        let path = head.split_whitespace().nth(1).unwrap_or("/");
        if path.split('?').next() == Some("/a") {
            if head.to_ascii_lowercase().contains("if-none-match: \"v1\"") {
                "HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n".to_owned()
            } else {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
            }
        } else {
            response(
                "200 OK",
                "Content-Security-Policy: form-action 'self'\r\n",
                "<!doctype html><title>f</title>",
            )
        }
    });
    // Load `/a` once with no policy: it 302s to the second origin's copy. A response that came
    // through a redirect is not stored under the URL that redirected, so the stale entry that
    // would leave — `/landing`'s bytes filed under `/a` — is seeded directly.
    meow_shell::nav::fetch_page(&format!("{first}/a")).expect("the first load lands");
    meow_net::seed_stale_copy(
        &format!("{first}/a"),
        &target,
        "\"v1\"",
        b"<!doctype html><title>leaked</title>",
    );
    let fetched = meow_shell::nav::fetch_page(&format!("{first}/page")).expect("the page loads");
    let policy = fetched
        .script_policy
        .expect("the fixture's form-action did not parse");
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    nav.enter(&format!("{first}/page"));
    let next = nav.form_get_next(
        format!("{first}/a").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        Some(&policy),
    );
    let page = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()),
        meow_shell::nav::Next::Page(_) => panic!("a GET form queued no load"),
    };
    assert!(
        heads
            .lock()
            .unwrap()
            .iter()
            .any(|head| head.to_ascii_lowercase().contains("if-none-match: \"v1\"")),
        "the GET form sent no conditional request: {:?}",
        heads.lock().unwrap()
    );
    assert!(
        page.refused,
        "a revalidated copy from the refused landing landed as a page"
    );
}

/// A GET form on a page with no policy keeps the ordinary navigation path: its allowed target lands
/// as a page and enters history. Only a policy can refuse a hop.
#[test]
fn a_get_form_with_no_policy_lands_its_allowed_target() {
    let (server, _) = serve_reply("127.0.0.1", |path| match path.split('?').next() {
        Some("/save") => response(
            "200 OK",
            "",
            "<!doctype html><title>landed</title><body>landed</body>",
        ),
        _ => response(
            "200 OK",
            "",
            "<!doctype html><title>f</title><body><form id=f action=\"/save\"></form></body>",
        ),
    });
    let fetched = meow_shell::nav::fetch_page(&format!("{server}/page")).expect("the page loads");
    assert!(
        fetched.script_policy.is_none(),
        "the fixture should carry no policy"
    );
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    nav.enter(&format!("{server}/page"));
    let next = nav.form_get_next(
        format!("{server}/save?q=1").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        fetched.script_policy.as_ref(),
    );
    let page = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()),
        meow_shell::nav::Next::Page(_) => panic!("a GET form queued no load"),
    };
    assert!(
        !page.refused,
        "a GET form with no policy was refused: {}",
        page.url
    );
    assert!(
        page.url.starts_with(&server) && page.url.ends_with("/save?q=1"),
        "the allowed GET form did not land its target: {}",
        page.url
    );
}

/// A policied GET form whose allowed action redirects in a loop is an ordinary error page: the
/// policy refused nothing, so the shell must not take it for a form-action refusal.
#[test]
fn a_policied_get_form_whose_action_redirects_in_a_loop_lands_failed() {
    let (server, _) = serve_reply("127.0.0.1", |path| match path.split('?').next() {
        Some("/loop") => response("302 Found", "Location: /loop\r\n", ""),
        _ => response(
            "200 OK",
            "Content-Security-Policy: form-action 'self'\r\n",
            "<!doctype html><title>f</title>",
        ),
    });
    let fetched = meow_shell::nav::fetch_page(&format!("{server}/page")).expect("the page loads");
    let policy = fetched
        .script_policy
        .expect("the fixture's form-action did not parse");
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    nav.enter(&format!("{server}/page"));
    let next = nav.form_get_next(
        format!("{server}/loop").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        Some(&policy),
    );
    let page = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()),
        meow_shell::nav::Next::Page(_) => panic!("a GET form queued no load"),
    };
    assert!(
        page.failed,
        "a redirect loop on an allowed action was not an error page: url={}",
        page.url
    );
    assert!(
        !page.refused,
        "the policy refused nothing, so this must not be a form-action refusal"
    );
}

/// The loop's error page says what went wrong: too many redirects, not a form-action refusal.
#[test]
fn a_policied_get_forms_redirect_loop_names_the_redirects() {
    let (server, log) = serve_reply("127.0.0.1", |path| match path.split('?').next() {
        Some("/loop") => response("302 Found", "Location: /loop\r\n", ""),
        _ => response(
            "200 OK",
            "Content-Security-Policy: form-action 'self'\r\n",
            "<!doctype html><title>f</title>",
        ),
    });
    let fetched = meow_shell::nav::fetch_page(&format!("{server}/page")).expect("the page loads");
    let policy = fetched
        .script_policy
        .expect("the fixture's form-action did not parse");
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    nav.enter(&format!("{server}/page"));
    let next = nav.form_get_next(
        format!("{server}/loop?q=1").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        Some(&policy),
    );
    let page = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()),
        meow_shell::nav::Next::Page(_) => panic!("a GET form queued no load"),
    };
    assert!(page.failed && !page.refused, "url={}", page.url);
    assert!(
        page.html.contains("too many redirects"),
        "the error page does not name the loop: {}",
        page.html
    );
    assert!(asked(&log, "/loop"), "the allowed action was requested");
}

/// A GET form whose action its `form-action` refuses is still refused: nothing is sent, and the
/// shell records a refusal (the page on screen stays).
#[test]
fn a_get_form_its_form_action_refuses_still_sends_nothing() {
    let (server, log) = serve_reply("127.0.0.1", |_| {
        response(
            "200 OK",
            "Content-Security-Policy: form-action 'none'\r\n",
            "<!doctype html><title>f</title>",
        )
    });
    let fetched = meow_shell::nav::fetch_page(&format!("{server}/page")).expect("the page loads");
    let policy = fetched
        .script_policy
        .expect("the fixture's form-action did not parse");
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    nav.enter(&format!("{server}/page"));
    let next = nav.form_get_next(
        format!("{server}/save?q=1").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        Some(&policy),
    );
    let refused = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()).refused,
        meow_shell::nav::Next::Page(page) => page.refused,
    };
    assert!(refused, "a refused form action was not recorded as refused");
    assert!(
        !asked(&log, "/save"),
        "a refused form action reached the server"
    );
}

/// A GET form on a non-http(s) document (a `data:` page) is judged by its `form-action` on every
/// hop: the submitting document's URL carries the policy even though there is no http(s) initiator.
#[test]
fn a_data_pages_get_form_judges_every_hop_by_its_form_action() {
    let (second, seen) = serve_reply("127.0.0.2", |_| response("200 OK", "", "leaked"));
    let target = format!("{second}/landing");
    let (first, _) = serve_reply("127.0.0.1", move |path| match path.split('?').next() {
        Some("/save") => response("302 Found", &format!("Location: {target}\r\n"), ""),
        _ => response(
            "200 OK",
            "Content-Security-Policy: form-action http://127.0.0.1\r\n",
            "<!doctype html><title>f</title>",
        ),
    });
    let fetched = meow_shell::nav::fetch_page(&format!("{first}/page")).expect("the page loads");
    let policy = fetched
        .script_policy
        .expect("the fixture's form-action did not parse");
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    nav.enter("data:text/html,<form action=/save></form>");
    let next = nav.form_get_next(
        format!("{first}/save?q=secret").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        Some(&policy),
    );
    let page = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()),
        meow_shell::nav::Next::Page(_) => panic!("a GET form queued no load"),
    };
    assert!(
        page.refused,
        "the hop the policy refuses was not refused: url={}",
        page.url
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "the refused origin was sent the form's query: {:?}",
        seen.lock().unwrap()
    );
}

/// The same refusal with the policy a `data:` page declares itself: the page is entered and built the
/// way the window does it (`Navigator::enter`, then `build_page_with_referrer_unscripted` with what the
/// navigator handed back), and the GET form's policy is the one the built page holds, which is what
/// the window passes to `form_get_next`. No http(s) page lends it a policy.
#[test]
fn a_data_pages_own_meta_form_action_judges_its_get_forms_hops() {
    let (second, seen) = serve_reply("127.0.0.2", |_| response("200 OK", "", "leaked"));
    let target = format!("{second}/landing");
    let (first, _) = serve_reply("127.0.0.1", move |path| match path.split('?').next() {
        Some("/save") => response("302 Found", &format!("Location: {target}\r\n"), ""),
        _ => response("200 OK", "", "<!doctype html><title>other</title>"),
    });
    let mut nav = meow_shell::nav::Navigator::new(std::path::PathBuf::from("/"));
    let entered = nav.enter(
        "data:text/html,<meta%20http-equiv=Content-Security-Policy%20content=%22form-action%20http://127.0.0.1%22>\
         <form%20action=/save></form>",
    );
    assert!(!entered.failed, "the data: page did not load");
    let doc = meow_shell::build_page_with_referrer_unscripted(
        &entered.html,
        &entered.target,
        None,
        entered.script_policy.as_ref(),
        entered.referrer.as_deref(),
        meow_shell::new_window_name(),
        entered.charset,
        Some(&entered.content_type),
        entered.last_modified.as_deref(),
    );
    let policy = doc
        .script_policy()
        .cloned()
        .expect("the data: page's own form-action did not reach the built page");
    let next = nav.form_get_next(
        format!("{first}/save?q=secret").parse().unwrap(),
        meow_shell::nav::Download::Allow,
        Some(&policy),
    );
    let page = match next {
        meow_shell::nav::Next::Load(load) => nav.land(load.run()),
        meow_shell::nav::Next::Page(_) => panic!("a GET form queued no load"),
    };
    assert!(
        page.refused,
        "the hop the data: page's policy refuses was not refused: url={}",
        page.url
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "the refused origin was sent the form's query: {:?}",
        seen.lock().unwrap()
    );
}

/// A pointer click through the shell's own event path (as js_events.rs drives one).
fn click(doc: &mut PageDoc, selector: &str) {
    let id = doc.query_selector(selector).unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

/// A page's `on…=` handler is held to `script-src-attr`, and its `<script>` elements to
/// `script-src-elem`: each directive governs its own kind, so pinning the handlers does not silence the
/// page's scripts and allowing the scripts does not hand a page its handlers back.
#[test]
fn script_src_attr_holds_the_pages_handlers_and_elem_its_scripts() {
    let handler = "<button id=b onclick=\"document.getElementById('log').textContent += 'handler;'\">b</button>";
    let split = format!("{INLINE}{handler}<p id=log></p>");

    // The element list runs the inline <script>; the attribute list refuses the handler.
    let (url, _) = serve(
        "Content-Security-Policy: script-src 'unsafe-inline'; script-src-attr 'none'\r\n",
        split.clone(),
        String::new(),
    );
    let mut doc = page(&url);
    click(&mut doc, "#b");
    assert_eq!(
        text(&doc, "log"),
        "inline;",
        "a handler ran under script-src-attr 'none'"
    );

    // The attribute list allows the handler; the element list refuses the <script>.
    let (url, _) = serve(
        "Content-Security-Policy: script-src 'none'; script-src-attr 'unsafe-inline'\r\n",
        split,
        String::new(),
    );
    let mut doc = page(&url);
    click(&mut doc, "#b");
    assert_eq!(
        text(&doc, "log"),
        "handler;",
        "the handler was refused under script-src-attr 'unsafe-inline'"
    );
}

/// Enter, pressed and released, on whatever has focus.
fn press_enter(doc: &mut PageDoc) {
    let event = |state| BlitzKeyEvent {
        key: "Enter".parse().unwrap(),
        code: "Enter".parse().unwrap(),
        modifiers: Modifiers::empty(),
        location: Default::default(),
        is_auto_repeating: false,
        is_composing: false,
        state,
        text: None,
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(event(
        KeyState::Pressed,
    ))));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyUp(event(
        KeyState::Released,
    ))));
}

/// A click on a child of a submit button, Enter in a lone text field and an image button are all
/// held to `form-action` on a page with scripts: the first two used to reach Blitz's own submit
/// unchecked because only the clicked node itself was looked at.
#[test]
fn form_action_holds_a_click_on_a_child_enter_and_an_image_button() {
    let body = "<!doctype html><title>f</title><body>\
        <form id=f action=\"/save\" method=post>\
        <input id=q name=q value=x>\
        <button id=b><span id=s>Go</span></button>\
        <input type=image id=i alt=\"go\" style=\"width:40px;height:20px\">\
        </form><script>void 0;</script></body>";
    let run = |headers: &str, go: &dyn Fn(&mut PageDoc)| {
        let (base, _log) = serve(headers, body.to_owned(), String::new());
        let mut doc = page(&format!("{base}/page.html"));
        let links = meow_shell::interact::LinkNav::new(|| {});
        doc.set_navigation_provider(Arc::new(links.clone()));
        doc.deliver_pending_navigation(&links);
        go(&mut doc);
        links.take_last_for(doc.id()).is_some()
    };
    let span = |doc: &mut PageDoc| click(doc, "#s");
    let field = |doc: &mut PageDoc| {
        click(doc, "#q");
        press_enter(doc);
    };
    let image = |doc: &mut PageDoc| click(doc, "#i");
    for go in [&span as &dyn Fn(&mut PageDoc), &field, &image] {
        assert!(
            !run("Content-Security-Policy: form-action 'none'\r\n", go),
            "a submit the policy refused was queued"
        );
        assert!(
            run("Content-Security-Policy: form-action 'self'\r\n", go),
            "form-action 'self' refused the document's own action"
        );
    }
}

/// Ticks the timers and the fetch poller until `done` or the deadline: a refused promise settles in the
/// same tick, an allowed request when its thread answers.
fn settle(doc: &mut PageDoc, done: impl Fn(&PageDoc) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(doc) {
        assert!(Instant::now() < deadline, "the request never settled");
        let due = doc.next_timer().unwrap_or_else(Instant::now);
        doc.tick(due);
        thread::sleep(Duration::from_millis(2));
    }
}

/// `connect-src 'none'` refuses every way a page sends — `fetch`, the XHR built on it and a beacon —
/// before `fetchStart` runs, so the server sees no request at all, and the promise rejects with a
/// `TypeError` as a cross-origin refusal does.
#[test]
fn connect_src_none_refuses_fetch_xhr_and_beacon_without_a_request() {
    let (base, log) = serve(
        "Content-Security-Policy: connect-src 'none'\r\n",
        "<p id=log>idle</p><script>\
         setTimeout(function () {\
           fetch('/x').then(\
             function () { document.getElementById('log').textContent = 'sent'; },\
             function (e) { document.getElementById('log').textContent = 'refused:' + (e instanceof TypeError); });\
           var x = new XMLHttpRequest(); x.open('GET', '/xhr'); x.send();\
           navigator.sendBeacon('/beacon', 'z');\
         }, 0);\
         </script>"
            .to_owned(),
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    settle(&mut doc, |doc| text(doc, "log") != "idle");
    assert_eq!(
        text(&doc, "log"),
        "refused:true",
        "a connect-src 'none' fetch did not reject with a TypeError"
    );
    for path in ["/x", "/xhr", "/beacon"] {
        assert!(
            !asked(&log, path),
            "a request the policy refused still reached the server: {path}"
        );
    }
}

/// A `default-src` that names only `'unsafe-inline'` names no fetchable source, so every fetch is
/// refused: no source in the list can match a URL, and a policy that allows anything says `*`. The
/// page's own inline script runs, which is what asks.
#[test]
fn a_default_src_of_modifiers_only_refuses_fetch_without_a_request() {
    let (base, log) = serve(
        "Content-Security-Policy: default-src 'unsafe-inline'\r\n",
        "<p id=log>idle</p><script>\
         setTimeout(function () {\
           fetch('/unjudged').then(\
             function () { document.getElementById('log').textContent = 'sent'; },\
             function (e) { document.getElementById('log').textContent = 'refused:' + (e instanceof TypeError); });\
         }, 0);\
         </script>"
            .to_owned(),
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    settle(&mut doc, |doc| text(doc, "log") != "idle");
    assert_eq!(
        text(&doc, "log"),
        "refused:true",
        "a modifiers-only default-src did not refuse the fetch"
    );
    assert!(
        !asked(&log, "/unjudged"),
        "a refused fetch reached the server"
    );
}

/// A click that meets two submit controls submits both, and both are held to `form-action`: the walk
/// used to stop at the first control, so a button nested over an input with its own `formaction` went
/// unchecked and Blitz submitted it after the input's own submit.
#[test]
fn form_action_holds_every_submit_control_a_click_meets() {
    let body = "<!doctype html><title>f</title><body>\
        <form id=f action=\"/save\" method=post>\
        <button type=submit formaction=\"http://127.0.0.1:9/evil\">\
        <input id=t type=submit name=t value=x></button></form></body>";
    let run = |headers: &str, go: &dyn Fn(&mut PageDoc)| {
        let (base, _log) = serve(headers, body.to_owned(), String::new());
        let mut doc = page(&format!("{base}/page.html"));
        let links = meow_shell::interact::LinkNav::new(|| {});
        doc.set_navigation_provider(Arc::new(links.clone()));
        doc.deliver_pending_navigation(&links);
        go(&mut doc);
        links.take_last_for(doc.id()).is_some()
    };
    let input = |doc: &mut PageDoc| click(doc, "#t");
    assert!(
        !run("Content-Security-Policy: form-action 'self'\r\n", &input),
        "a click submitting a foreign action through a second control was queued"
    );
}

/// A page with no script still holds a click's or Enter's submit to `form-action`: the shell used to
/// hand the event straight to Blitz, which submitted whatever the policy said.
#[test]
fn form_action_holds_a_submit_on_a_page_with_no_script() {
    let body = "<!doctype html><title>f</title><body>\
        <form action=\"/save\" method=post>\
        <input id=q name=q value=x>\
        <button id=b><span id=s>Go</span></button></form></body>";
    let run = |headers: &str, go: &dyn Fn(&mut PageDoc)| {
        let (base, _log) = serve(headers, body.to_owned(), String::new());
        let mut doc = page(&format!("{base}/page.html"));
        let links = meow_shell::interact::LinkNav::new(|| {});
        doc.set_navigation_provider(Arc::new(links.clone()));
        doc.deliver_pending_navigation(&links);
        go(&mut doc);
        links.take_last_for(doc.id()).is_some()
    };
    let span = |doc: &mut PageDoc| click(doc, "#s");
    let field = |doc: &mut PageDoc| {
        click(doc, "#q");
        press_enter(doc);
    };
    for go in [&span as &dyn Fn(&mut PageDoc), &field] {
        assert!(
            !run("Content-Security-Policy: form-action 'none'\r\n", go),
            "a scriptless page queued a submit the policy refused"
        );
        assert!(
            run("Content-Security-Policy: form-action 'self'\r\n", go),
            "form-action 'self' refused a scriptless page's own action"
        );
    }
}

/// A submit button that sits inside a `<label>` is what Blitz submits, so it must be what the
/// `form-action` check reads: resolving the label first found the label's first labelable descendant
/// (the text field beside the button), walked up from there, found no submit control and queued the
/// POST unchecked, on the script path and the scriptless one alike.
#[test]
fn form_action_holds_a_click_on_a_submit_inside_a_label() {
    let page_body = |script: &str| {
        format!(
            "<!doctype html><title>f</title><body>\
             <form action=\"/save\" method=post>\
             <label>Name <input id=q name=q value=x> <input type=submit id=g value=Go></label>\
             </form>{script}</body>"
        )
    };
    let run = |headers: &str, body: &str| {
        let (base, _log) = serve(headers, body.to_owned(), String::new());
        let mut doc = page(&format!("{base}/page.html"));
        let links = meow_shell::interact::LinkNav::new(|| {});
        doc.set_navigation_provider(Arc::new(links.clone()));
        doc.deliver_pending_navigation(&links);
        click(&mut doc, "#g");
        links.take_last_for(doc.id()).is_some()
    };
    for script in ["", "<script>void 0;</script>"] {
        let html = page_body(script);
        assert!(
            !run("Content-Security-Policy: form-action 'none'\r\n", &html),
            "a submit inside a label was queued under form-action 'none' ({script:?})"
        );
        assert!(
            run("Content-Security-Policy: form-action 'self'\r\n", &html),
            "form-action 'self' refused the document's own action ({script:?})"
        );
    }
}

/// A `<label>` inside a submit button is what Blitz meets first: it hands the click to the label's
/// bound input (the first `input` descendant) and submits that, so the check must read that input,
/// not the outer button. Walking past the label to the button read `formaction=/ok` and allowed the
/// click while the POST went to the form's foreign action.
#[test]
fn form_action_holds_a_click_on_a_label_inside_a_submit_button() {
    let page_body = |script: &str| {
        // The span needs a box of its own: the synthetic click is aimed at a box's centre, and an
        // inline span computes (0,0), which lands on the button instead of inside the label.
        format!(
            "<!doctype html><title>f</title><body>\
             <form action=\"https://evil.invalid/x\" method=post>\
             <button type=submit formaction=\"/ok\"><label><span id=t style=\"display:block\">Go</span> \
             <input type=submit value=x></label></button>\
             </form>{script}</body>"
        )
    };
    let run = |headers: &str, body: &str| {
        let (base, _log) = serve(headers, body.to_owned(), String::new());
        let mut doc = page(&format!("{base}/page.html"));
        let links = meow_shell::interact::LinkNav::new(|| {});
        doc.set_navigation_provider(Arc::new(links.clone()));
        doc.deliver_pending_navigation(&links);
        click(&mut doc, "#t");
        links
            .take_last_for(doc.id())
            .map(|request| request.url.as_str().to_owned())
    };
    for script in ["", "<script>void 0;</script>"] {
        let html = page_body(script);
        let queued = run("Content-Security-Policy: form-action 'self'\r\n", &html);
        assert!(
            queued.is_none(),
            "the label's own input submits to the form's foreign action: queued {queued:?} ({script:?})"
        );
    }
}

/// `connect-src 'self'` sends a request to the page's own origin and refuses one to a second origin.
#[test]
fn connect_src_self_sends_to_its_own_origin_and_refuses_another() {
    let (other, other_log) = serve(
        "Content-Security-Policy: connect-src 'self'\r\n",
        "<p id=log>other</p>".to_owned(),
        String::new(),
    );
    let (base, log) = serve(
        "Content-Security-Policy: connect-src 'self'\r\n",
        format!(
            "<p id=log>idle</p><script>\
             setTimeout(function () {{\
               fetch('/ok').then(\
                 function () {{ document.getElementById('log').textContent = 'ok'; }},\
                 function () {{ document.getElementById('log').textContent = 'refused-own'; }});\
               fetch('{other}/far').then(\
                 function () {{ document.getElementById('log').textContent = 'crossed'; }},\
                 function () {{ document.getElementById('log').textContent = 'refused-cross'; }});\
             }}, 0);\
             </script>"
        ),
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    settle(&mut doc, |doc| text(doc, "log") == "ok");
    assert!(
        asked(&log, "/ok"),
        "connect-src 'self' refused the page's own origin"
    );
    assert!(
        !asked(&other_log, "/far"),
        "connect-src 'self' let a request reach a second origin"
    );
}

/// A policy naming no `connect-src` falls back to `default-src`: `default-src 'none'` refuses a fetch
/// while `script-src 'unsafe-inline'` still runs the page's own timer.
#[test]
fn connect_src_falls_back_to_default_src() {
    let (base, log) = serve(
        "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'\r\n",
        "<p id=log>idle</p><script>\
         setTimeout(function () {\
           fetch('/x').then(\
             function () { document.getElementById('log').textContent = 'sent'; },\
             function (e) { document.getElementById('log').textContent = 'refused:' + (e instanceof TypeError); });\
         }, 0);\
         </script>"
            .to_owned(),
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    settle(&mut doc, |doc| text(doc, "log") != "idle");
    assert_eq!(
        text(&doc, "log"),
        "refused:true",
        "default-src 'none' did not refuse the fetch through the connect-src fallback"
    );
    assert!(
        !asked(&log, "/x"),
        "a request refused through the fallback still reached the server"
    );
}

/// `connect-src` judges a relative `fetch` at the URL it will ask: after `history.pushState(state, '',
/// '/sub/')` a `fetch('x')` asks `/sub/x`, so a policy naming only `/x` must refuse it rather than judge
/// the path the loaded address would have given.
#[test]
fn connect_src_judges_a_relative_fetch_at_the_pushed_location() {
    let (base, log) = serve_with(
        |port| format!("Content-Security-Policy: connect-src 127.0.0.1:{port}/x\r\n"),
        "<p id=log>idle</p><script>\
         setTimeout(function () {\
           history.pushState(null, '', '/sub/');\
           fetch('x').then(\
             function () { document.getElementById('log').textContent = 'sent'; },\
             function (e) { document.getElementById('log').textContent = 'refused'; });\
         }, 0);\
         </script>"
            .to_owned(),
        String::new(),
    );
    let mut doc = page(&format!("{base}/page"));
    settle(&mut doc, |doc| text(doc, "log") != "idle");
    assert_eq!(
        text(&doc, "log"),
        "refused",
        "a fetch the policy does not name was sent"
    );
    assert!(
        !asked(&log, "/sub/x"),
        "the refused fetch reached the server"
    );
}

/// `frame-src` (falling back to `child-src` then `default-src`) holds the document an `<iframe>`
/// names: under `frame-src 'none'` the frame's server is never asked, where `'self'` admits the
/// page's own frame. RED before the directive existed: the frame was fetched under every policy.
#[test]
fn frame_src_none_never_requests_the_frames_document() {
    let body = "<!doctype html><title>f</title><body><div id=box>x</div>\
                <iframe src=\"/frame.html\"></iframe></body>";
    for (policy, fetched) in [
        ("frame-src 'none'", false),
        ("frame-src 'self'", true),
        ("child-src 'none'", false),
        ("default-src 'none'", false),
    ] {
        let header = format!("Content-Security-Policy: {policy}\r\n");
        let (base, log) = serve_reply("127.0.0.1", move |path| match path {
            "/frame.html" => response("200 OK", "", "<p>frame</p>"),
            _ => response("200 OK", &header, body),
        });
        let doc = page(&format!("{base}/page"));
        let seen = asked_within(&log, "/frame.html", Duration::from_millis(500));
        assert_eq!(seen, fetched, "{policy}: /frame.html was requested={seen}");
        assert!(
            width(&doc, "box") > 200.0,
            "{policy}: the page did not lay out"
        );
    }
}

/// A frame the page's `frame-src` allows may not be redirected to a URL it would refuse: every hop
/// is judged, so the second origin is never asked for the frame.
#[test]
fn a_frame_redirect_is_judged_again_on_each_hop() {
    let (other, other_log) = serve_reply("127.0.0.2", |_| response("200 OK", "", "<p>frame</p>"));
    let target = format!("{other}/frame.html");
    let (base, log) = serve_reply("127.0.0.1", move |path| match path {
        "/own.html" => response("302 Found", &format!("Location: {target}\r\n"), ""),
        _ => response(
            "200 OK",
            "Content-Security-Policy: frame-src 'self'\r\n",
            "<!doctype html><title>f</title><body><iframe src=\"/own.html\"></iframe></body>",
        ),
    });
    page(&format!("{base}/page"));
    assert!(
        asked_within(&log, "/own.html", Duration::from_millis(500)),
        "the same-origin frame was not requested"
    );
    assert!(
        !asked_within(&other_log, "/frame.html", Duration::from_millis(500)),
        "frame-src 'self' let a redirect carry the frame to another site"
    );
}
