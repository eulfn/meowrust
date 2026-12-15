//! Phase-by-phase timing of one page's first resolve (R33).
//!
//! The window path is `meow-net` -> decode -> `blitz_html::HtmlDocument::from_html` -> `blitz-dom`
//! style/layout/text. This example drives those same calls and prints, for one page:
//!
//!     parse_ms           around `from_html`
//!     first_resolve_ms   around the first `resolve_at_time_origin`
//!     second_resolve_ms  a second resolve with nothing changed
//!     resize_resolve_ms  a relayout after halving the viewport width
//!
//! The per-phase split (`style`, `pconstruct` = text construction, `layout`) is blitz-dom's own
//! `log-phase-times` feature; it prints one `Resolve(<id>): <total> (style: …, pconstruct: …,
//! layout: …)` line at the end of every resolve, immediately before the matching total below. It is
//! off by default so the shipped binary is unchanged; turn it on for this example only:
//!
//!     cargo run -p meow-shell --release --example phase_times --features phase-times -- \
//!         bench/pages/medium.html
//!
//! `phase-times` is `blitz-dom/log-phase-times` (crates/meow-shell/Cargo.toml). Without it the
//! `Resolve(...)` line is absent and only the totals print.
//!
//! Usage: `phase_times <page> [WxH] [--stage parse|style|text|layout] [--split]` — the viewport,
//! default 1200x800. `--stage` runs only up to that stage, so `scripts/bench.sh` can give each R31
//! stage its own child (its own peak RSS): `parse` stops after `from_html`; `style`, `text` and
//! `layout` all stop after the first resolve, because blitz-dom computes those three inside one
//! `resolve_at_time_origin` call and cannot be stopped between them — their peak RSS is the same
//! first-resolve number, and only the wall time (from the phase line above) tells them apart. With
//! no `--stage` the whole probe runs. Exit codes as `meow`: 0 ok, 1 the target is unreadable, 2 usage.
//!
//! `--split` measures the fixed cost of `from_html` instead of one page's phases: an empty document,
//! the page itself first and again in the same process, the shell's own `build_page`, and the page
//! with one `FontContext` reused. Inside `from_html` the style engine, the UA stylesheet parse,
//! html5ever and `BaseDocument::new`'s font collection are one call with no public split, so the
//! example prices them by input (empty vs page) and by font context, and times
//! `FontContext::default` alone for the system-font scan.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;

const USAGE: &str = "usage: phase_times <page> [WxH] [--stage parse|style|text|layout] [--split]";
const DEFAULT_VIEWPORT: (u32, u32) = (1200, 800);

/// How far one run of the probe goes: one R31 stage, or the whole probe.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Parse,
    Style,
    Text,
    Layout,
    All,
}

impl Stage {
    /// The `--stage` names bench.sh passes; `all` is the default and is spelled by omitting the flag.
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "parse" => Some(Stage::Parse),
            "style" => Some(Stage::Style),
            "text" => Some(Stage::Text),
            "layout" => Some(Stage::Layout),
            _ => None,
        }
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let split = args.iter().any(|arg| arg == "--split");
    args.retain(|arg| arg != "--split");
    let Some((target, viewport, stage)) = parse_args(&args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };

    let loaded = match meow_net::load(&target) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("phase_times: {error}");
            return ExitCode::from(1);
        }
    };
    let (text, _encoding) = meow_net::decode(&loaded.bytes, loaded.charset.as_deref());

    #[cfg(not(feature = "phase-times"))]
    eprintln!(
        "phase_times: built without `--features phase-times`, so blitz-dom's style/text/layout \
         line will not print; the totals below still will"
    );

    let (mut doc, parse) = timed(|| HtmlDocument::from_html(&text, DocumentConfig::default()));

    println!("page: {target}");
    println!("bytes: {}", loaded.bytes.len());
    if split {
        print_split(&text);
        return ExitCode::SUCCESS;
    }
    println!("viewport: {}x{}", viewport.0, viewport.1);
    println!("parse_ms: {}", ms(parse));

    if stage == Stage::Parse {
        return ExitCode::SUCCESS;
    }

    // blitz-dom's `DocumentConfig` default viewport is 0x0; the window sets a real one before its
    // first frame, so this does too. `Viewport` is not re-exported by blitz-dom, so it is reached
    // through the document (`viewport()` -> clone -> `set_viewport`), which needs no new dependency.
    set_viewport(&mut doc, viewport);

    println!("# first resolve");
    let (_, first) = timed(|| doc.resolve_at_time_origin());
    println!("first_resolve_ms: {}", ms(first));

    if stage != Stage::All {
        return ExitCode::SUCCESS;
    }

    println!("# second resolve, nothing changed");
    let (_, second) = timed(|| doc.resolve_at_frame_time());
    println!("second_resolve_ms: {}", ms(second));

    let narrow = (viewport.0 / 2, viewport.1);
    set_viewport(&mut doc, narrow);
    println!(
        "# resize relayout, {}x{} -> {}x{}",
        viewport.0, viewport.1, narrow.0, narrow.1
    );
    let (_, resize) = timed(|| doc.resolve_at_frame_time());
    println!("resize_resolve_ms: {}", ms(resize));

    ExitCode::SUCCESS
}

/// `<page>`, an optional `WxH` viewport and an optional `--stage <name>`. `None` is a usage error.
fn parse_args(args: &[String]) -> Option<(String, (u32, u32), Stage)> {
    let mut target: Option<String> = None;
    let mut viewport: Option<(u32, u32)> = None;
    let mut stage = Stage::All;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--stage" => stage = Stage::from_name(rest.next()?)?,
            _ => {
                if target.is_none() {
                    target = Some(arg.to_owned());
                } else if viewport.is_none() {
                    viewport = Some(parse_size(arg)?);
                } else {
                    return None;
                }
            }
        }
    }
    Some((target?, viewport.unwrap_or(DEFAULT_VIEWPORT), stage))
}

fn parse_size(size: &str) -> Option<(u32, u32)> {
    let (width, height) = size.split_once(['x', 'X'])?;
    let width: u32 = width.parse().ok()?;
    let height: u32 = height.parse().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

fn set_viewport(doc: &mut HtmlDocument, (width, height): (u32, u32)) {
    let mut viewport = doc.viewport().clone();
    viewport.window_size = (width, height);
    doc.set_viewport(viewport);
}

/// `--split`: the fixed cost of building a document, by what varies between builds. Every `*_ms`
/// row is one process; the rows without `first` are the fastest of five builds, so a row that stays
/// high is a per-document cost, not a one-off.
fn print_split(html: &str) {
    let default_config = || DocumentConfig::default();
    let (_, empty_first) = timed(|| HtmlDocument::from_html("", default_config()));
    let (_, empty_fast) = fastest(5, || HtmlDocument::from_html("", default_config()));
    let (_, page_first) = timed(|| HtmlDocument::from_html(html, default_config()));
    let (_, page_fast) = fastest(5, || HtmlDocument::from_html(html, default_config()));
    // `build_page` is the shell's own path: `page_config` is private, so this public call is the
    // reachable way to build with it. It also scans the page for the node budget and starts the
    // page's script engine, so it is an upper bound on the config alone.
    let build_shell = || meow_shell::build_page(html, "http://example.test/page.html", None);
    let (_, shell_first) = timed(build_shell);
    let (_, shell_fast) = fastest(5, build_shell);
    // One font context, reused: `BaseDocument::new` builds a font collection per document (and
    // fontconfig scans every installed font) unless the config is handed one. This prices that scan.
    let (font_ctx, font_ctx_ms) = fastest(5, blitz_dom::FontContext::default);
    let shared_font = || DocumentConfig {
        font_ctx: Some(font_ctx.clone()),
        ..DocumentConfig::default()
    };
    let (_, shared_first) = timed(|| HtmlDocument::from_html(html, shared_font()));
    let (_, shared_fast) = fastest(5, || HtmlDocument::from_html(html, shared_font()));

    println!("# split: fastest of 5 builds each, one process");
    println!("empty_first_ms: {}", ms(empty_first));
    println!("empty_ms: {}", ms(empty_fast));
    println!("page_first_ms: {}", ms(page_first));
    println!("page_again_ms: {}", ms(page_fast));
    println!("shell_first_ms: {}", ms(shell_first));
    println!("shell_again_ms: {}", ms(shell_fast));
    println!("font_ctx_ms: {}", ms(font_ctx_ms));
    println!("page_shared_font_first_ms: {}", ms(shared_first));
    println!("page_shared_font_ms: {}", ms(shared_fast));
}

/// The fastest of `runs` builds, and the last value built.
fn fastest<T>(runs: usize, mut build: impl FnMut() -> T) -> (T, Duration) {
    let mut best = Duration::MAX;
    let mut last = None;
    for _ in 0..runs {
        let start = Instant::now();
        last = Some(build());
        best = best.min(start.elapsed());
    }
    (last.expect("at least one run"), best)
}

fn timed<T>(run: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let value = run();
    (value, start.elapsed())
}

fn ms(duration: Duration) -> String {
    format!("{:.2}", duration.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_VIEWPORT, Stage, parse_args, parse_size};

    fn parse(args: &[&str]) -> Option<(String, (u32, u32), Stage)> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        parse_args(&args)
    }

    #[test]
    fn a_page_alone_uses_the_default_viewport() {
        assert_eq!(
            parse(&["page.html"]),
            Some(("page.html".into(), DEFAULT_VIEWPORT, Stage::All))
        );
    }

    #[test]
    fn a_second_argument_is_the_viewport() {
        assert_eq!(
            parse(&["page.html", "800x600"]),
            Some(("page.html".into(), (800, 600), Stage::All))
        );
    }

    #[test]
    fn a_stage_flag_selects_the_stage() {
        assert_eq!(
            parse(&["page.html", "--stage", "style"]),
            Some(("page.html".into(), DEFAULT_VIEWPORT, Stage::Style))
        );
        assert_eq!(
            parse(&["--stage", "parse", "page.html", "800x600"]),
            Some(("page.html".into(), (800, 600), Stage::Parse))
        );
    }

    #[test]
    fn an_unknown_or_valueless_stage_is_a_usage_error() {
        assert_eq!(parse(&["page.html", "--stage", "bogus"]), None);
        assert_eq!(parse(&["page.html", "--stage"]), None);
    }

    #[test]
    fn a_malformed_size_is_a_usage_error() {
        assert_eq!(parse(&["page.html", "800"]), None);
        assert_eq!(parse(&["page.html", "0x600"]), None);
        assert_eq!(parse(&["page.html", "axb"]), None);
    }

    #[test]
    fn no_page_or_too_many_arguments_is_a_usage_error() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&["page.html", "800x600", "extra"]), None);
    }

    #[test]
    fn sizes_parse_with_either_separator() {
        assert_eq!(parse_size("1200x800"), Some((1200, 800)));
        assert_eq!(parse_size("1200X800"), Some((1200, 800)));
    }
}
