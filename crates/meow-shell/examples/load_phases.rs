//! Phase split of the shell's real load path (F014), in a release build: fetch, parse (with the
//! page's sub-resources), scripts, first resolve.
//!
//! `phase_times` builds the document without a net provider, so its parse number excludes the
//! sub-resources a real page pulls; this probe drives `meow_shell::build_page`, the function the
//! window calls, so the parse number is the page's own stylesheets and scripts as well.
//!
//! Usage: `load_phases <url> [WxH]`. Prints one `key: value` line per phase, in milliseconds.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;

const DEFAULT_VIEWPORT: (u32, u32) = (1200, 800);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(target) = args.first() else {
        eprintln!("usage: load_phases <url> [WxH]");
        return ExitCode::from(2);
    };
    let viewport = args
        .get(1)
        .and_then(|size| size.split_once(['x', 'X']))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or(DEFAULT_VIEWPORT);

    println!("page: {target}");
    let (loaded, fetch) = timed(|| meow_net::load_document(target));
    let loaded = match loaded {
        Ok(response) => response,
        Err(error) => {
            eprintln!("load_phases: {error}");
            return ExitCode::from(1);
        }
    };
    let (text, _encoding) =
        meow_net::decode(&loaded.loaded.bytes, loaded.loaded.charset.as_deref());
    println!("bytes: {}", loaded.loaded.bytes.len());
    println!("fetch_ms: {}", ms(fetch));

    // The same two steps `meow_shell::build_page` takes, split: the parse (which fetches the page's
    // critical sub-resources through `MeowNetProvider`, synchronously) and the scripts.
    let base = target.to_owned();
    let (mut doc, parse) = timed(|| {
        HtmlDocument::from_html(
            &text,
            DocumentConfig {
                net_provider: Some(Arc::new(meow_net::MeowNetProvider::new_for(&base))),
                base_url: Some(base.clone()),
                html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
                ..DocumentConfig::default()
            },
        )
    });
    println!("parse_plus_subs_ms: {}", ms(parse));
    let (_, scripts) = timed(|| meow_js::start(&mut doc, Some(&base)));
    println!("scripts_ms: {}", ms(scripts));

    let mut vp = doc.viewport().clone();
    vp.window_size = viewport;
    doc.set_viewport(vp);
    let (_, first) = timed(|| doc.resolve_at_time_origin());
    println!("first_resolve_ms: {}", ms(first));

    ExitCode::SUCCESS
}

fn timed<T>(run: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let value = run();
    (value, start.elapsed())
}

fn ms(duration: Duration) -> String {
    format!("{:.2}", duration.as_secs_f64() * 1000.0)
}
