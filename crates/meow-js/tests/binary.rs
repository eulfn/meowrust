//! `Blob`, `File`, `FileReader` and `Response.blob()`: a page that builds a download
//! (`new Blob([...], { type })`), reads a constructed file, or asks a response for its blob threw
//! before, and the rest of its script stopped. Window-free: a page, its engine and its timers.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

const URL: &str = "http://example.com/binary";

fn page(html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(URL.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(URL));
    assert!(errors.is_empty(), "{errors:?}");
    (doc, js.expect("engine"))
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("element");
    doc.get_node(node).unwrap().text_content()
}

/// What the event loop does for a promise chain or a zero-delay timer: run the timers due now, then
/// once more so a job the first round queued has run too.
fn settle(doc: &mut BaseDocument, js: &Js) {
    let now = Instant::now();
    js.enter(doc, |_| {
        js.tick(now + Duration::from_millis(1));
    });
    js.enter(doc, |_| {
        js.tick(now + Duration::from_millis(2));
    });
}

/// A Blob's byte size is the summed UTF-8 length of its parts, its type is lowercased, and `text()`
/// hands the bytes back as the string they were.
#[test]
fn a_blob_of_two_strings_sums_their_bytes_and_round_trips_its_text() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>blob</title><body><p id=o></p>
        <script>
          var b = new Blob(["ab", "c"], { type: "Text/Plain" });
          document.getElementById("o").textContent = [b.size, b.type].join(",");
          b.text().then(function (t) { document.getElementById("o").textContent += "|" + t; });
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "3,text/plain|abc");
}

/// `slice(start, end, type)` cuts bytes (not characters) out of the blob, takes the type it is given
/// and none when it is not, and the cut reads back as the bytes it holds.
#[test]
fn slice_cuts_on_byte_boundaries_and_takes_the_type_it_is_given() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>slice</title><body><p id=o></p>
        <script>
          var b = new Blob(["abcdef"], { type: "text/plain" });
          var cut = b.slice(1, 4);
          var typed = b.slice(0, 2, "IMAGE/PNG");
          document.getElementById("o").textContent =
            [cut.size, typed.size, typed.type, cut.type === "" ? "empty" : cut.type].join(",");
          cut.text().then(function (t) { document.getElementById("o").textContent += "|" + t; });
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "3,2,image/png,empty|bcd");
}

/// A `File` is a Blob that also reports its name and last-modified time.
#[test]
fn a_file_reports_its_name_and_last_modified() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>file</title><body><p id=o></p>
        <script>
          var f = new File(["hi"], "a.txt", { type: "text/plain", lastModified: 1234 });
          document.getElementById("o").textContent =
            [f instanceof Blob, f.name, f.size, f.type, f.lastModified].join(",");
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "true,a.txt,2,text/plain,1234");
}

/// `readAsText` is asynchronous: the state is LOADING and the result null until the zero-delay timer
/// runs, and `onload` then sees the text and the DONE state.
#[test]
fn file_reader_reads_text_on_a_tick_and_calls_onload() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>reader</title><body><p id=o></p>
        <script>
          var r = new FileReader();
          r.onload = function () {
            document.getElementById("o").textContent = "loaded|" + r.result + "|" + r.readyState;
          };
          r.readAsText(new File(["hello"], "h.txt", { type: "text/plain" }));
          document.getElementById("o").textContent =
            [r.readyState, r.result === null ? "null" : "result"].join(",");
        </script></body>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "1,null",
        "readAsText answered before a tick"
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "loaded|hello|2");
}

/// `readAsArrayBuffer` hands back an ArrayBuffer of the blob's bytes.
#[test]
fn file_reader_reads_an_array_buffer_of_the_same_length() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>reader</title><body><p id=o></p>
        <script>
          var r = new FileReader();
          r.onload = function () {
            document.getElementById("o").textContent =
              [r.result instanceof ArrayBuffer, r.result.byteLength].join(",");
          };
          r.readAsArrayBuffer(new Blob(["abcdef"]));
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "true,6");
}

/// `readAsDataURL` runs on the same zero-delay timer as the other reads: LOADING and a null result
/// until the tick, then a `data:` URL with the File's type and the base64 of its exact bytes.
#[test]
fn file_reader_read_as_data_url_prefixes_the_type_and_base64_of_the_bytes() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>reader</title><body><p id=o></p>
        <script>
          var r = new FileReader();
          r.onload = function () {
            document.getElementById("o").textContent = "loaded|" + r.result + "|" + r.readyState;
          };
          r.readAsDataURL(new File([new Uint8Array([0, 1, 2])], "b.bin", { type: "text/plain" }));
          document.getElementById("o").textContent =
            [r.readyState, r.result === null ? "null" : "result"].join(",");
        </script></body>"#,
    );
    assert_eq!(
        text(&doc, "o"),
        "1,null",
        "readAsDataURL answered before a tick"
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "loaded|data:text/plain;base64,AAEC|2");
}

/// A Blob with no type gets `application/octet-stream` in its data URL.
#[test]
fn file_reader_read_as_data_url_defaults_an_untyped_blob_to_application_octet_stream() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>reader</title><body><p id=o></p>
        <script>
          var r = new FileReader();
          r.onload = function () { document.getElementById("o").textContent = r.result; };
          r.readAsDataURL(new Blob(["hi"]));
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "data:application/octet-stream;base64,aGk=");
}

/// A 1 MiB Blob is encoded in bounded chunks: the data URL's base64 decodes back to the same bytes
/// without a stack overflow. `btoa` and `atob` over a megabyte take seconds in a debug build, far
/// past the 2 s script budget, so this probe uses the budget test seams the other large probes use;
/// the production budgets are untouched.
#[test]
fn file_reader_read_as_data_url_round_trips_a_megabyte_without_a_stack_overflow() {
    const PROBE_BUDGET: Duration = Duration::from_secs(60);
    let out = meow_js::with_page_budget(PROBE_BUDGET, || {
        meow_js::with_script_budget(PROBE_BUDGET, || {
            let (mut doc, js) = page(
                r#"<!doctype html><title>reader</title><body><p id=o></p>
                <script>
                  var bytes = new Uint8Array(1024 * 1024);
                  for (var i = 0; i < bytes.length; i += 1) bytes[i] = i & 255;
                  var prefix = "data:application/octet-stream;base64,";
                  var r = new FileReader();
                  r.onload = function () {
                    var url = r.result;
                    var prefixed = url.slice(0, prefix.length) === prefix;
                    var bin = atob(url.slice(prefix.length));
                    var same = bin.length === bytes.length;
                    for (var j = 0; same && j < bytes.length; j += 1) {
                      if (bin.charCodeAt(j) !== bytes[j]) same = false;
                    }
                    document.getElementById("o").textContent =
                      [prefixed, bin.length, same, r.readyState].join(",");
                  };
                  r.readAsDataURL(new Blob([bytes]));
                </script></body>"#,
            );
            settle(&mut doc, &js);
            text(&doc, "o")
        })
    });
    assert_eq!(out, "true,1048576,true,2");
}

/// A second read while one is running is refused with the state error a browser throws, and the first
/// read still lands.
#[test]
fn a_second_read_while_one_runs_is_refused() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>reader</title><body><p id=o></p>
        <script>
          var r = new FileReader();
          var refused = "allowed";
          r.onload = function () { document.getElementById("o").textContent = refused + "|" + r.result; };
          r.readAsText(new Blob(["a"]));
          try { r.readAsArrayBuffer(new Blob(["b"])); } catch (e) { refused = e.name; }
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "InvalidStateError|a");
}

/// `response.blob()` is the response body the page already holds, as a Blob that reads back as the
/// same text; the body is used up by it, as `text()` would use it up.
#[test]
fn a_response_blob_is_its_body_text() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>response</title><body><p id=o></p>
        <script>
          var r = new Response("body text", { headers: { "content-type": "text/plain" } });
          r.blob().then(function (b) {
            return b.text().then(function (t) {
              document.getElementById("o").textContent =
                [b.size, b.type, t, r.bodyUsed].join(",");
            });
          });
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "9,text/plain,body text,true");
}

/// A Blob past the text natives' 1 MiB string cap is refused with their error, and the script goes on.
#[test]
fn an_over_cap_blob_is_refused_with_the_text_cap_error() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>cap</title><body><p id=o></p>
        <script>
          var answer = "allowed";
          try { new Blob(["x".repeat(1048577)]); } catch (e) { answer = e.name + ":" + e.message; }
          document.getElementById("o").textContent = answer;
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "RangeError:string is larger than 1 MiB");
}

/// A Blob's bytes are JS heap, not document text: a per-Blob cap, never a charge on the document's
/// text budget, which only counts up. Charged there, a page making one 100 KB Blob a frame (an image
/// preview, a chunked upload) used the 64 MiB up after ~640 of them, and every later `setText` threw
/// `DOM budget exceeded` even though the GC had freed every blob. Dropped as it is made, as such a
/// loop drops it.
#[test]
fn dropped_blobs_do_not_use_up_the_text_budget() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>budget</title><body><p id=o></p>
        <script>
          var chunk = new Uint8Array(100 * 1024);
          for (var i = 0; i < 700; i += 1) { new Blob([chunk]); }
          document.getElementById("o").textContent = "wrote";
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "wrote");
}

/// A response body over the Blob cap rejects the promise; `blob()` used to throw synchronously, which
/// left the body consumed (`_body` already null) and the caller's `.catch` never running.
#[test]
fn a_response_blob_over_the_cap_rejects_instead_of_throwing() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>reject</title><body><p id=o>no</p>
        <script>
          var r = new Response("x".repeat(1024 * 1024 + 1), { headers: { "content-type": "text/plain" } });
          try {
            r.blob().catch(function (e) { document.getElementById("o").textContent = "rejected:" + e.name; });
          } catch (e) {
            document.getElementById("o").textContent = "threw:" + e.name;
          }
        </script></body>"#,
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "rejected:RangeError");
}

/// A read the script budget cuts off (an interrupt no `catch` sees) does not leave the reader stuck
/// in the middle of a read: the page's next read starts and finishes. The interrupt is a page class
/// whose `type` getter never returns, read while the data URL is built.
#[test]
fn a_reader_whose_read_was_interrupted_takes_the_next_read() {
    meow_js::with_page_budget(Duration::from_secs(600), || {
        meow_js::with_script_budget(Duration::from_millis(200), || {
            let (mut doc, js) = page(
                r#"<p id="o">waiting</p><script>
                  class Endless extends Blob { get type() { for (;;) {} } }
                  var r = new FileReader();
                  r.readAsDataURL(new Endless(["x"]));
                  setTimeout(function () {
                    try {
                      r.onload = function () { document.getElementById("o").textContent = "read " + r.result; };
                      r.readAsText(new Blob(["second"]));
                    } catch (e) {
                      document.getElementById("o").textContent = "stuck: " + e.name;
                    }
                  }, 1);
                </script>"#,
            );
            // Each tick is taken at the time it runs: the interrupted conversion spends its whole
            // budget, and the timers after it are only due once that time has passed.
            for _ in 0..6 {
                js.enter(&mut doc, |_| {
                    js.tick(Instant::now() + Duration::from_millis(2));
                });
            }
            assert_eq!(text(&doc, "o"), "read second");
        })
    });
}

/// A Blob's bytes are its own: a page that writes over what used to be the page-visible `_bytes`
/// changes nothing a reader, `size` or `text()` sees, so the per-Blob byte cap stays true.
#[test]
fn a_blobs_bytes_cannot_be_replaced_by_the_page() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var b = new Blob(["abc"]);
          b._bytes = new Uint8Array(4 << 20);
          var out = [b.size];
          b.text().then(function (t) {
            out.push(t);
            var r = new FileReader();
            r.onload = function () { out.push(r.result); document.getElementById("o").textContent = out.join(","); };
            r.readAsDataURL(b);
          });
        </script>"#,
    );
    settle(&mut doc, &js);
    settle(&mut doc, &js);
    assert_eq!(
        text(&doc, "o"),
        "3,abc,data:application/octet-stream;base64,YWJj"
    );
}

/// `readAsDataURL` encodes in one native pass: a 1 MiB Blob, with every byte value, comes back as
/// the base64 `btoa` gives for the same bytes.
#[test]
fn a_large_blob_reads_as_the_same_data_url_btoa_gives() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var bytes = new Uint8Array(1 << 20);
          // The (i * 7) & 255 pattern has period 256: write it once, then double with native copies,
          // so the setup is not a million JS steps against the script budget.
          for (var i = 0; i < 256; i++) bytes[i] = (i * 7) & 255;
          for (var n = 256; n < bytes.length; n *= 2) bytes.copyWithin(n, 0, n);
          var r = new FileReader();
          r.onload = function () {
            var bin = "";
            for (var i = 0; i < 300; i++) bin += String.fromCharCode(bytes[i]);
            var head = "data:application/octet-stream;base64," + btoa(bin);
            document.getElementById("o").textContent = [
              r.result.length, r.result.slice(0, head.length) === head.slice(0, head.length),
            ].join(",");
          };
          r.readAsDataURL(new Blob([bytes]));
        </script>"#,
    );
    settle(&mut doc, &js);
    let want = "data:application/octet-stream;base64,".len() + (1usize << 20).div_ceil(3) * 4;
    assert_eq!(text(&doc, "o"), format!("{want},true"));
}
