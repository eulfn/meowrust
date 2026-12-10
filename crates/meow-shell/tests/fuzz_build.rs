//! Property tests for the page-build pipeline (batch-6 fuzz): random and hostile HTML, CSS and JS go
//! through `build_document` and a full style/layout resolve, and every case must finish inside a time
//! bound without a panic. The generator is a deterministic PRNG over token pools, so a failure names a
//! seed and case that reproduce it exactly; `MEOW_FUZZ_SEED` and `MEOW_FUZZ_CASES` override both.
//!
//! Each case runs on its own thread with the window's 256 MiB stack, like `bad_pages.rs`, so a deep
//! tree or a stack overflow is reported as that case failing rather than taking down the suite. The
//! bound is a hang guard, not a performance target: debug builds are slow.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use blitz_dom::Document;

/// Match the window's stack, so a deep tree is not a false failure.
const STACK: usize = 256 << 20;
/// Per case: small inputs finish in milliseconds in a debug build, so this is a hang guard.
const LIMIT: Duration = Duration::from_secs(5);
/// A URL whose sub-resources resolve to missing local files: nothing here reaches the network.
const TARGET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/links.html");

/// xorshift64*: tiny, deterministic, and good enough to shuffle token soup. Not a crypto claim.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, pool: &'a [&'a str]) -> &'a str {
        pool[self.below(pool.len())]
    }
}

/// Markup that survives the parser's error recovery in interesting ways: implied elements, foster
/// parenting, raw-text elements, foreign content, broken quotes and attributes, encodings of `<`.
const HTML: &[&str] = &[
    "<div>",
    "</div>",
    "<p>",
    "</p>",
    "<b>",
    "</b>",
    "<i>",
    "</i>",
    "<table>",
    "<td>",
    "<tr>",
    "</table>",
    "<tbody>",
    "<caption>",
    "<select>",
    "<option>",
    "<optgroup>",
    "<template>",
    "</template>",
    "<svg>",
    "<math>",
    "<foreignObject>",
    "<li>",
    "<dd>",
    "<button>",
    "<form>",
    "<input name=x>",
    "<textarea>",
    "<title>",
    "</title>",
    "<head>",
    "<body>",
    "<html>",
    "<!--",
    "-->",
    "<!-- a -- b -->",
    "<![CDATA[",
    "]]>",
    "<!doctype html",
    "<?xml version='1.0'?>",
    "&amp;&lt;&gt;&quot;&#x27;&nbsp;",
    "&notanentity;",
    "&#0;&#x110000;&#xD800;",
    "<div data-x='",
    "<div data-y=\"v\" data-y=\"w\">",
    "<img src=no-such.png alt='",
    "<a href='#x' href='#y'>",
    "<style>",
    "</style>",
    "<script>",
    "</script>",
    "<plaintext>",
    "<xmp>",
    "<noscript>",
    "<iframe srcdoc='<b>'>",
    "<object data=no-such.swf>",
    "<meta http-equiv=refresh content='0;url=#x'>",
    "<base href='file:///nonexistent/'>",
    "\u{0}",
    "\u{202e}\u{200b}\u{feff}",
    "\u{fffd}",
    "text",
    " ",
    "\n",
    "<",
    ">",
    "/",
    "=",
    "'",
    "\"",
];

const CSS: &[&str] = &[
    "a{color:red}",
    "*{margin:0}",
    "@media (min-width:1px){a{color:blue}}",
    "@media screen and (prefers-color-scheme:dark){html{background:#000}}",
    "@import url(no-such.css);",
    "@font-face{font-family:x;src:url(no-such.woff)}",
    "@supports (display:grid){a{display:grid}}",
    "@keyframes k{from{opacity:0}to{opacity:1}}",
    "a{animation:k 1s infinite}",
    ":is(a,b,:not(c)){color:red}",
    ":where(a){color:red}",
    ":nth-child(2n+1 of a){color:red}",
    "a::before{content:'\\1f600'}",
    "a{background:url(",
    "a{color:",
    "a{",
    "}",
    "a{width:calc(100% - )}",
    "a{width:calc(1px + 1px * 1px)}",
    "a{width:1e999999px}",
    "a{color:rgb(1,2)}",
    "a{--x:1;color:var(--x)}",
    "a{color:red!important}",
    "/* unterminated",
    "/* a /* b */ c */",
    "a{content:'unterminated",
    "a{content:\"\\",
    "@layer a,b;@layer a{a{color:red}}",
    "a{color:red;color:blue;color:red}",
    "@media all{@media all{@media all{a{color:red}}}}",
    ":root{--a:var(--a)}",
    "a{container-type:size}",
    "a{view-transition-name:x}",
];

const JS: &[&str] = &[
    "var x =",
    "let [a,b] =",
    "const {c} =",
    "function f(",
    "function(){",
    "=>",
    ") => (",
    "class A extends",
    "class B { #p = 1; static {",
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "\"unterminated",
    "'unterminated",
    "`unterminated ${",
    "/unterminated regex",
    "0x",
    "1e999999",
    "0b2",
    "?.?.",
    "??=",
    "...",
    "get",
    "set",
    "async",
    "await",
    "yield",
    "with(x){",
    "label:",
    "debugger",
    "throw",
    "new",
    "delete",
    "</script>",
    "<!--",
    "-->",
    "document.write('<b>')",
];

/// One case's HTML: random markup with the generated CSS in one `<style>` and the JS in one `<script>`,
/// both placed wherever the markup lands.
fn case(rng: &mut Rng, big: bool) -> String {
    let parts = if big {
        40 + rng.below(60)
    } else {
        1 + rng.below(8)
    };
    let mut html = String::from("<!doctype html>");
    let css_at = rng.below(parts + 1);
    let js_at = rng.below(parts + 1);
    for i in 0..parts {
        if i == css_at {
            html.push_str("<style>");
            for _ in 0..rng.below(7) {
                html.push_str(rng.pick(CSS));
            }
            html.push_str("</style>");
        }
        if i == js_at {
            html.push_str("<script>");
            for _ in 0..rng.below(7) {
                html.push_str(rng.pick(JS));
            }
            html.push_str("</script>");
        }
        html.push_str(rng.pick(HTML));
    }
    html
}

/// Build one case and run the whole pipeline: depth scan, parse, scripts, style, layout, title. Every
/// step is inside the timed region, with the teardown, because a drop can recurse too.
fn build(html: String) -> Result<(), String> {
    let (tx, rx) = channel();
    thread::Builder::new()
        .name("meow-fuzz".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let mut doc = meow_shell::build_document(&html, TARGET, None);
                let mut viewport = doc.viewport().clone();
                viewport.window_size = (800, 600);
                doc.set_viewport(viewport);
                doc.resolve_at_time_origin();
                doc.resolve_at_frame_time();
                // The shell's own readers of the built tree, so a panic in one of them is this case's
                // failure too: find (Ctrl+F), the tab label, and the meta refresh it would follow.
                {
                    let inner = doc.inner();
                    let _ = meow_shell::find::find_matches(&inner, "x");
                    let _ = meow_shell::page_label(&inner, "fuzz");
                    let _ = meow_shell::page_refresh(&inner, "http://127.0.0.1/");
                }
                drop(doc);
            }));
            let _ = tx.send(result.map_err(|panic| {
                panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_else(|| "non-string panic".to_owned())
            }));
        })
        .expect("spawn the case thread");
    match rx.recv_timeout(LIMIT) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(message)) => Err(format!("panicked: {message}")),
        Err(_) => Err(format!("no result within {LIMIT:?}")),
    }
}

#[test]
fn random_hostile_pages_build_without_crashing_or_hanging() {
    let seed = std::env::var("MEOW_FUZZ_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let cases: usize = std::env::var("MEOW_FUZZ_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(80);
    let mut rng = Rng(seed);
    let mut failed = Vec::new();
    for i in 0..cases {
        // Every tenth case is a bigger soup of the same tokens, so compositions grow too.
        let html = case(&mut rng, i % 10 == 9);
        if let Err(why) = build(html.clone()) {
            failed.push((i, why, html));
        }
    }
    if !failed.is_empty() {
        // Every failing case, not just the first: a run is worth re-reading in full before it is fixed.
        let report: Vec<String> = failed
            .iter()
            .map(|(i, why, html)| format!("case {i} {why}\ninput ({} bytes): {html:?}", html.len()))
            .collect();
        panic!("seed {seed}:\n{}", report.join("\n\n"));
    }
}

/// The same pipeline over bytes that are not text at all, decoded the way `meow-net` decodes a
/// response: invalid UTF-8, NULs and lone continuation bytes reach the parser.
#[test]
fn undecodable_bytes_are_decoded_and_built() {
    let mut rng = Rng(0xDEAD_BEEF_CAFE_F00D);
    let mut bytes = Vec::new();
    for _ in 0..8 {
        for _ in 0..64 {
            bytes.push((rng.next() & 0xff) as u8);
        }
        let (html, _) = meow_net::decode(&bytes, None);
        if let Err(why) = build(html.clone()) {
            panic!("undecodable case {bytes:?} {why}: {html:?}");
        }
        bytes.clear();
    }
}
