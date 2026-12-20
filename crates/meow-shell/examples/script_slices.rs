//! How long a heavy page holds the window thread, with its scripts run in one go and in slices (Heavy
//! pages run their scripts in slices). Drives the window's own path: the unscripted build, the first
//! resolve the first paint needs, then the scripts — once as one `run_scripts` call, once as one
//! `run_script_slice_and_label` per turn with a resolve after each, standing in for the frame the window
//! paints between turns. The GPU part of a paint is not in it.
//!
//! Usage: `script_slices <url|file> [slice_ms]`. Prints `key: value` lines in milliseconds:
//! `first_resolve` (what the first paint waits for, the same in both runs), then for each run `settle`
//! (build to scripts over, with the resolves) and `longest_block` (the longest stretch the window could
//! take no input), and the sliced run's `turns`.

use std::process::ExitCode;
use std::time::{Duration, Instant};

const VIEWPORT: (u32, u32) = (1200, 800);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(target) = args.first() else {
        eprintln!("usage: script_slices <url|file> [slice_ms]");
        return ExitCode::from(2);
    };
    let slice = args
        .get(1)
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis)
        .unwrap_or(meow_shell::SCRIPT_SLICE);
    let (html, base) = if target.contains("://") {
        match meow_net::load_document(target) {
            Ok(response) => {
                let (text, _) =
                    meow_net::decode(&response.loaded.bytes, response.loaded.charset.as_deref());
                (text.to_string(), target.clone())
            }
            Err(error) => {
                eprintln!("script_slices: {error}");
                return ExitCode::from(1);
            }
        }
    } else {
        match std::fs::read_to_string(target) {
            Ok(text) => {
                let absolute = std::fs::canonicalize(target).unwrap_or_else(|_| target.into());
                (text, format!("file://{}", absolute.display()))
            }
            Err(error) => {
                eprintln!("script_slices: {target}: {error}");
                return ExitCode::from(1);
            }
        }
    };
    println!("page: {target}");
    println!("slice_ms: {}", slice.as_millis());
    let links = meow_shell::interact::LinkNav::new(|| {});

    // One go: what the window did before.
    let started = Instant::now();
    let mut page = meow_shell::build_page_unscripted(&html, &base, None);
    size(&mut page);
    page.resolve_at_time_origin();
    let first = started.elapsed();
    let block = Instant::now();
    let _ = meow_shell::run_scripts_and_label(&mut page, &links, &base);
    page.resolve_at_time_origin();
    let whole_block = block.elapsed();
    let whole_settle = started.elapsed();
    println!("first_resolve: {}", ms(first));
    println!("whole_settle: {}", ms(whole_settle));
    println!("whole_longest_block: {}", ms(whole_block));

    // In slices: one slice a turn, a resolve after each.
    let started = Instant::now();
    let mut page = meow_shell::build_page_unscripted(&html, &base, None);
    size(&mut page);
    page.resolve_at_time_origin();
    let mut longest = Duration::ZERO;
    let mut turns = 0usize;
    loop {
        let turn = Instant::now();
        let done = meow_shell::run_script_slice_and_label(&mut page, &links, &base, slice);
        page.resolve_at_time_origin();
        longest = longest.max(turn.elapsed());
        turns += 1;
        if done.is_some() {
            break;
        }
    }
    println!("sliced_settle: {}", ms(started.elapsed()));
    println!("sliced_longest_block: {}", ms(longest));
    println!("sliced_turns: {turns}");
    ExitCode::SUCCESS
}

fn size(page: &mut meow_shell::page::PageDoc) {
    let mut viewport = page.viewport_mut();
    viewport.window_size = VIEWPORT;
}

fn ms(duration: Duration) -> String {
    format!("{:.1}", duration.as_secs_f64() * 1000.0)
}
