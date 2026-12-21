//! Alpha item 8: a bundle that decodes a token (`atob`) or makes a nonce (`crypto.getRandomValues`)
//! otherwise throws. `btoa`/`atob` are Latin-1 and, on bad input, throw an `InvalidCharacterError`
//! DOMException; `atob` ignores ASCII whitespace, as the spec says. `crypto.getRandomValues` fills an
//! integer typed array from `/dev/urandom` and `crypto.randomUUID` is a v4 UUID, both over one native.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let url = "https://crypto.example/";
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(url));
    (doc, errs)
}

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().unwrap().text_content()
}

#[test]
fn btoa_then_atob_round_trips_a_byte_above_127() {
    let (doc, errs) = run(r#"<p></p><script>
        var r = [];
        r.push(btoa('hello'));                 // aGVsbG8=
        var high = String.fromCharCode(0xE9) + 'A';   // a Latin-1 byte above 127
        r.push(btoa(high));                    // 6UE=
        r.push(atob(btoa(high)).charCodeAt(0));        // 233, the round trip
        r.push(atob('aGVsbG8='));
        r.push(atob('aGVs\nbG8='));            // whitespace is ignored
        r.push(atob('aGVs bG8='));
        document.title = r.join('|');
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "aGVsbG8=|6UE=|233|hello|hello|hello");
}

#[test]
fn atob_and_btoa_reject_bad_input_with_an_invalid_character_error() {
    let (doc, errs) = run(r#"<p></p><script>
        var r = [];
        try { atob('!!!'); r.push('no'); } catch (e) { r.push(e.name, e instanceof Error); }
        try { atob('A'); r.push('no'); } catch (e) { r.push(e.name); }
        try { btoa('\u0100'); r.push('no'); } catch (e) { r.push(e.name); }
        document.title = r.join('|');
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "InvalidCharacterError|true|InvalidCharacterError|InvalidCharacterError"
    );
}

#[test]
fn get_random_values_fills_bytes_and_refuses_an_oversized_array() {
    let (doc, errs) = run(r#"<p></p><script>
        var r = [];
        var a = new Uint8Array(64);
        r.push(crypto.getRandomValues(a) === a);       // returns the same array
        r.push(a.some((b) => b !== 0));                // not all zero over 64 bytes
        try { crypto.getRandomValues(new Uint8Array(65537)); r.push('no'); }
        catch (e) { r.push(e.name); }
        document.title = r.join('|');
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "true|true|QuotaExceededError");
}

#[test]
fn random_uuid_is_a_v4() {
    let (doc, errs) = run(r#"<p></p><script>
        var r = [];
        var u = crypto.randomUUID();
        r.push(typeof u, u.length);
        r.push(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(u));
        r.push(crypto.randomUUID() !== u);
        document.title = r.join('|');
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "string|36|true|true");
}

/// A page that replaces the global `TextEncoder` with a polyfill (or deletes it) must not change
/// what the browser's own `Blob` does with its bytes.
#[test]
fn a_page_override_of_textencoder_does_not_change_blob_bytes() {
    let (doc, errs) = run(r#"<p></p><script>
        window.TextEncoder = function () { return { encode: () => new Uint8Array(0) }; };
        document.title = String(new Blob(["meow"]).size);
    </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "4");
}
