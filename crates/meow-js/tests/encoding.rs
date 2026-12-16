//! `TextEncoder`, `TextDecoder`, `structuredClone` and `FormData` — globals sites assume. Window-free,
//! straight through `Js`. Ported from the unmerged `lith/js-encoding` change; `requestIdleCallback`
//! from that change is not ported because this tree has its own, with a deadline measured against the
//! tick's share of a frame.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::Js;

fn start(html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, None);
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_multi_byte_string_round_trips_through_utf8() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          var s = "héllo ✓ 😀";
          var bytes = new TextEncoder().encode(s);
          var back = new TextDecoder().decode(bytes);
          var viaBuffer = new TextDecoder("utf8").decode(bytes.buffer);
          var bom = new TextDecoder().decode(new Uint8Array([0xef, 0xbb, 0xbf, 0x41]));
          var keep = new TextDecoder("utf-8", { ignoreBOM: true }).decode(new Uint8Array([0xef, 0xbb, 0xbf, 0x41]));
          var fatal = "none";
          try { new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array([0xff])); } catch (e) { fatal = e.name; }
          var loose = new TextDecoder().decode(new Uint8Array([0x41, 0xff, 0x42]));
          var label = "none";
          try { new TextDecoder("latin1"); } catch (e) { label = e.name; }
          document.getElementById("o").textContent = [
            bytes.length, bytes instanceof Uint8Array, back === s, viaBuffer === s, bom, keep.length,
            fatal, loose, label, new TextEncoder().encoding
          ].join("|");
        </script>"#,
    );
    // "héllo ✓ 😀": h(1) é(2) llo(3) space(1) ✓(3) space(1) 😀(4) = 15 bytes.
    assert_eq!(
        text(&doc, "o"),
        "15|true|true|true|A|2|TypeError|A\u{fffd}B|RangeError|utf-8"
    );
}

#[test]
fn structured_clone_keeps_a_cycle_and_is_a_different_object() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          var a = { n: 1, d: new Date(5), m: new Map([[1, { x: 2 }]]), s: new Set([3]), r: /a+/gi, t: new Uint8Array([1, 2]) };
          a.self = a;
          a.list = [a, 2];
          var b = structuredClone(a);
          document.getElementById("o").textContent = [
            b !== a, b.self === b, b.list[0] === b, b.n, b.d.getTime(), b.d !== a.d, b.m.get(1).x, b.m.get(1) !== a.m.get(1),
            b.s.has(3), b.r.source + b.r.flags, b.t[1], b.t !== a.t
          ].join("|");
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "true|true|true|1|5|true|2|true|true|a+gi|2|true"
    );
}

#[test]
fn structured_clone_refuses_functions_and_nodes() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          function name(f) { try { f(); return "none"; } catch (e) { return e.name; } }
          document.getElementById("o").textContent = [
            name(function () { structuredClone({ f: function () {} }); }),
            name(function () { structuredClone(document.getElementById("o")); }),
            name(function () { structuredClone(Symbol("s")); }),
          ].join("|");
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "DataCloneError|DataCloneError|DataCloneError"
    );
}

/// `structuredClone` copies a Blob and a File through their constructors: the clone is a different
/// object with the same bytes and type, a File keeps its name and lastModified, and the bytes come
/// back through `arrayBuffer()`. M6's gap list named both as falling through to a plain object.
#[test]
fn structured_clone_copies_a_blob_and_a_file() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          (async function () {
            var bytes = new Uint8Array([137, 80, 78, 71, 1, 2]);
            var blob = new Blob([bytes], { type: "image/png" });
            var file = new File([bytes], "a.png", { type: "image/png", lastModified: 7 });
            var bc = structuredClone(blob);
            var fc = structuredClone(file);
            var bBytes = new Uint8Array(await bc.arrayBuffer());
            var fBytes = new Uint8Array(await fc.arrayBuffer());
            document.getElementById("o").textContent = [
              bc instanceof Blob, bc !== blob, bc.size, bc.type, bBytes.length, bBytes[0],
              fc instanceof Blob, fc instanceof File, fc !== file, fc.size, fc.type,
              fc.name, fc.lastModified, fBytes[0]
            ].join("|");
          })();
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "true|true|6|image/png|6|137|true|true|true|6|image/png|a.png|7|137"
    );
}

/// The absent key is read through `String` because `Array.prototype.join` renders a `null` as an
/// empty string: a bare `f.get("zz")` could not tell a correct `null` from a wrong `undefined`.
#[test]
fn form_data_appends_sets_and_reads_back() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          var f = new FormData();
          f.append("a", "1"); f.append("a", "2"); f.append("b", "x");
          var seen = [];
          for (var pair of f) seen.push(pair[0] + "=" + pair[1]);
          var before = f.getAll("a").join(",");
          f.set("a", "9");
          var after = f.getAll("a").join(",");
          var had = f.has("b");
          f.delete("b");
          document.getElementById("o").textContent = [
            f.get("a"), String(f.get("zz")), before, after, had, f.has("b"), seen.join("&"),
            Array.from(f.keys()).join(",")
          ].join("|");
        </script>"#,
    );
    assert_eq!(text(&doc, "o"), "9|null|1,2|9|true|false|a=1&a=2&b=x|a");
}

#[test]
fn form_data_from_a_form_reads_its_named_controls() {
    let (doc, _js) = start(
        r#"<form id=f><input name=q value="rust"><input type=checkbox name=c value=yes checked>
           <input type=checkbox name=off><input type=submit name=go value=Go><input value=unnamed>
           <textarea name=t>words</textarea></form><p id=o></p><script>
          var d = new FormData(document.getElementById("f"));
          document.getElementById("o").textContent = Array.from(d).map(function (p) { return p.join("="); }).join("&");
        </script>"#,
    );
    assert_eq!(text(&doc, "o"), "q=rust&c=yes&t=words");
}

/// A page can build an arbitrarily deep object; the copy must stop at its own bound with a catchable
/// error instead of walking the engine's stack to its end, and the page keeps running.
#[test]
fn structured_clone_refuses_a_structure_nested_past_its_bound() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          var a = {}, x = a;
          for (var i = 0; i < 5000; i++) { x.b = {}; x = x.b; }
          var out = "ran";
          try { structuredClone(a); out = "cloned"; } catch (e) { out = e.name; }
          document.getElementById("o").textContent = out;
        </script>"#,
    );
    assert_eq!(text(&doc, "o"), "RangeError");
}

/// A multi-byte character split across two `decode` calls with `stream: true` comes back whole, and the
/// non-fatal decoder gives the spec's replacement count for an overlong lead and a surrogate.
#[test]
fn a_streamed_character_survives_the_chunk_boundary() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          var enc = new TextEncoder().encode("é😀x");
          var d = new TextDecoder();
          var first = d.decode(enc.slice(0, 1), { stream: true });
          var rest = d.decode(enc.slice(1), { stream: true });
          var flush = d.decode();
          var overlong = new TextDecoder().decode(new Uint8Array([0xe0, 0x80, 0x80]));
          var surrogate = new TextDecoder().decode(new Uint8Array([0xed, 0xa0, 0x80]));
          document.getElementById("o").textContent = first + rest + flush + "|" +
            overlong.length + "," + surrogate.length;
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "é😀x|3,3",
        "a streamed character must survive the split, and each malformed lead is one replacement"
    );
}

/// The decoder strips a UTF-8 BOM only at the start of the stream: a later chunk that begins with the
/// same three bytes carries a real U+FEFF, not another BOM.
#[test]
fn a_stream_reports_a_bom_only_at_the_start() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          var d = new TextDecoder();
          var first = d.decode(new Uint8Array([0x61]), { stream: true });
          var later = d.decode(new Uint8Array([0xef, 0xbb, 0xbf, 0x62]), { stream: true });
          var flush = d.decode();
          var fresh = new TextDecoder().decode(new Uint8Array([0xef, 0xbb, 0xbf, 0x61]));
          document.getElementById("o").textContent = first + later + flush + "|" + fresh;
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "a\u{feff}b|a",
        "a BOM is stripped only at the start; a later one is a real U+FEFF"
    );
}

/// A BOM split across a chunk boundary after the stream has started is content, not a BOM: the first
/// chunk may end inside the same three bytes, but bytes before that tail were already decoded, so the
/// stream has passed its start.
#[test]
fn a_bom_split_after_the_first_byte_is_content() {
    let (doc, _js) = start(
        r#"<p id=o></p><script>
          var out = [];
          function run(a, b) {
            var d = new TextDecoder();
            var s = d.decode(new Uint8Array(a), { stream: true });
            s += d.decode(new Uint8Array(b));
            return s;
          }
          out.push(run([0x61, 0xef, 0xbb], [0xbf, 0x62]));
          out.push(run([0x61, 0xef], [0xbb, 0xbf, 0x62]));
          out.push(run([0xef, 0xbb], [0xbf, 0x61]));
          document.getElementById("o").textContent = out.join("|");
        </script>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "a\u{feff}b|a\u{feff}b|a",
        "a BOM cut across chunks after the first byte is content, one cut at the very start is a BOM"
    );
}
