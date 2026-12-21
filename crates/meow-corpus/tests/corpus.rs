//! "Does not crash" for hostile pages: decode, parse, resolve at 800x600, no window, no network
//! (the default `DocumentConfig` has a no-op net provider). A panic fails the case with the panic
//! message; a case that does not finish within [`LIMIT`] fails instead of hanging the suite. A stack
//! overflow or abort cannot be caught and takes the whole test binary down, which is also a failure
//! worth knowing about.
//!
//! Small pages are files in `tests/corpus/`; pages whose size is the point (10 MB of text, 100k levels
//! of nesting) are generated here so the repository does not carry them.

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;

/// Debug builds are slow: this bounds a hang, it is not a performance target.
const LIMIT: Duration = Duration::from_secs(120);

/// The shell now runs the same work on a 256 MiB worker stack, so the corpus must match it or it
/// would report a crash the browser no longer has.
const STACK: usize = 256 << 20;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus")
}

/// Decodes like the window path, parses, and resolves once.
fn survive(name: &'static str, bytes: Vec<u8>) {
    let (tx, rx) = channel();
    let started = Instant::now();
    thread::Builder::new()
        .name(name.into())
        .stack_size(STACK)
        .spawn(move || {
            let result = std::panic::catch_unwind(|| {
                let (text, _encoding) = meow_net::decode(&bytes, None);
                let mut doc = HtmlDocument::from_html(&text, DocumentConfig::default());
                let mut viewport = doc.viewport().clone();
                viewport.window_size = (800, 600);
                doc.set_viewport(viewport);
                doc.resolve_at_time_origin();
                // A second resolve with nothing changed must also be sound.
                doc.resolve_at_frame_time();
            });
            let _ = tx.send(result.map_err(|p| {
                p.downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "non-string panic".into())
            }));
        })
        .expect("spawn");
    match rx.recv_timeout(LIMIT) {
        Ok(Ok(())) => println!("{name}: ok in {:?}", started.elapsed()),
        Ok(Err(msg)) => panic!("{name}: panicked: {msg}"),
        Err(_) => panic!("{name}: no result within {LIMIT:?}"),
    }
}

fn file_case(name: &'static str, file: &str) {
    let path = corpus_dir().join(file);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    survive(name, bytes);
}

fn repeat(unit: &str, times: usize) -> Vec<u8> {
    unit.repeat(times).into_bytes()
}

macro_rules! file_cases {
    ($($name:ident => $file:literal),* $(,)?) => {
        $(#[test] fn $name() { file_case(stringify!($name), $file); })*
    };
}

file_cases! {
    empty => "empty.html",
    only_doctype => "only-doctype.html",
    unclosed_tags => "unclosed-tags.html",
    misnested_formatting => "misnested-formatting.html",
    table_chaos => "table-chaos.html",
    nul_and_controls => "nul-and-controls.html",
    bad_utf8 => "bad-utf8.html",
    meta_charset_lies => "meta-charset-lies.html",
    utf16_bom => "utf16-bom.html",
    unknown_charset => "unknown-charset.html",
    css_hostile => "css-hostile.html",
    svg_math_foreign => "svg-math-foreign.html",
    form_controls => "form-controls.html",
    img_bad_src => "img-bad-src.html",
    entity_bombs => "entity-bombs.html",
    script_noise => "script-noise.html",
    extreme_numbers => "extreme-numbers.html",
    layout_modes => "layout-modes.html",
    huge_padding_text => "huge-padding-text.html",
    huge_offsets_grid => "huge-offsets-grid.html",
}

// Nesting depths: the window runs parse, style and layout on a 256 MiB stack, and the corpus
// mirrors it. All four generated cases now use the 5,000 depth that used to abort the process.
#[test]
fn generated_deep_div_nesting() {
    survive("deep_div_nesting", repeat("<div>", 5_000));
}

#[test]
fn generated_deep_inline_nesting() {
    survive("deep_inline_nesting", repeat("<span>x", 5_000));
}

#[test]
fn generated_deep_list_nesting() {
    survive("deep_list_nesting", repeat("<ul><li>", 5_000));
}

#[test]
fn generated_unclosed_formatting() {
    survive("unclosed_formatting", repeat("<b>", 5_000));
}

/// P2-17: every case above stops at 5 000, so nothing proved the limit itself is safe. `<html>` and `<body>` take
/// the first levels, so this fills the tree to exactly `meow_shell::depth::MAX_DEPTH` levels.
#[test]
fn generated_nesting_at_max_depth() {
    let levels = meow_shell::depth::MAX_DEPTH - 3;
    survive("nesting_at_max_depth", repeat("<div>", levels));
    survive("inline_nesting_at_max_depth", repeat("<span>x", levels));
}

#[test]
fn generated_wide_flat() {
    survive("wide_flat", repeat("<span>a</span>", 20_000));
}

#[test]
fn generated_huge_attribute_4mb() {
    let mut page = b"<div class=\"".to_vec();
    page.extend(std::iter::repeat_n(b'a', 4 << 20));
    page.extend_from_slice(b"\" style=\"");
    page.extend(std::iter::repeat_n(b'b', 1 << 20));
    page.extend_from_slice(b"\">x</div>");
    survive("huge_attribute_4mb", page);
}

#[test]
fn generated_many_style_rules() {
    let mut page = b"<style>".to_vec();
    for i in 0..5_000 {
        page.extend(
            format!(
                "p.c{i} > span:nth-child({i}n+1) {{ color: #{:06x} }}\n",
                i * 7
            )
            .bytes(),
        );
    }
    page.extend_from_slice(b"</style><p class=c5><span>x</span></p>");
    survive("many_style_rules", page);
}

#[test]
fn generated_text_1mb() {
    survive("text_1mb", repeat("lorem ipsum dolor ", (1 << 20) / 18));
}

/// The 10 MB case takes ~70 s in a debug build (text shaping), too slow for every gate run:
/// `cargo test -p meow-corpus -- --ignored text_10mb`.
#[test]
#[ignore = "~70 s in debug; run on demand"]
fn generated_text_10mb() {
    survive(
        "text_10mb",
        repeat("lorem ipsum dolor ", 10 * (1 << 20) / 18),
    );
}

// Two pages the generative hunt (`fuzz_pages.rs`) found, kept as regressions. A CSS length beyond the
// range of an `f32` is an infinity by the time layout reads it; before the sizes were clamped as they
// cross into layout ("Huge CSS lengths are clamped before layout"), a block's padding that big tripped
// parley's line-break assert and the grid/absolute pair below tripped taffy's `ScrollableOverflow`
// assert. Both pages lay out now, and a clamp that stops covering them turns these red.
#[test]
fn padding_beyond_f32_is_clamped() {
    survive(
        "padding_beyond_f32",
        b"<div style=\"padding:1e308px\">x</div>".to_vec(),
    );
}

#[test]
fn absolute_offset_beyond_f32_is_clamped() {
    survive(
        "absolute_offset_beyond_f32",
        b"<div><div><style>div { display:grid; grid-template-columns: repeat(1000, minmax(0, 1fr)); }\n\
          div { display:flex; flex-wrap:wrap; float:left; position:absolute; top:1e308px; }\n\
          </style><p class=x>styled</p><div><span>grid</span></div>"
            .to_vec(),
    );
}

/// The five clamp extremes on one property, over blocks that hold inline content: the text-layout
/// clamp ("Huge CSS lengths are clamped before layout") covers text indent, font size, letter
/// spacing, word spacing and line height, so each of these pages must lay out without a panic and
/// finish bounded.
fn huge_length_page(property: &str) -> Vec<u8> {
    let mut page = format!("<style>p {{ {property}: 1e308px; }}</style>");
    for value in ["1e308px", "-1e308px", "1e39px", "1e300%", "calc(1e308px)"] {
        page.push_str(&format!(
            "<p style=\"{property}:{value}\"><b>x</b><span style=\"display:inline-block\">y</span> text</p>"
        ));
    }
    page.into_bytes()
}

#[test]
fn huge_text_indent_is_clamped() {
    survive("huge_text_indent", huge_length_page("text-indent"));
}

#[test]
fn huge_letter_spacing_is_clamped() {
    survive("huge_letter_spacing", huge_length_page("letter-spacing"));
}

#[test]
fn huge_word_spacing_is_clamped() {
    survive("huge_word_spacing", huge_length_page("word-spacing"));
}

#[test]
fn huge_font_size_is_clamped() {
    survive("huge_font_size", huge_length_page("font-size"));
}

#[test]
fn huge_line_height_is_clamped() {
    survive("huge_line_height", huge_length_page("line-height"));
}
