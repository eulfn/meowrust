//! Hostile-script probes J1-J5 (M6 code review, 2026-12-10) through the real page build
//! (`meow_shell::build_page`: parse, run every script, then a layout pass at 800x600).
//!
//! Each probe runs in a child process (this test binary re-executed with `MEOW_JS_CASE`), because the
//! outcomes that matter are exactly the ones a thread cannot survive: a native stack overflow aborts the
//! process, and a native call that never returns cannot be cancelled. The parent kills the child at
//! [`LIMIT`], and reads its exit status, stderr and peak memory.
//!
//! Probes that still fail today are `#[ignore = "J<n>: ..."]` with the measured result, so the fix
//! lands together with un-ignoring them: `cargo test -p meow-corpus --test js_corpus -- --ignored`.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// What a probe must finish within. The deepest J5 probe builds 8-9k nested nodes and lays them out:
/// about 10 s of CPU in a debug build. Six probes share this binary and the gate builds other crates
/// alongside it, so a 15 s wall-clock deadline flapped under contention (`status None after 15.0s`
/// on j5_8000 and j5_9000 in the merged gate). This is a guard against a lost child, not the behaviour
/// under test, so it gets room for a loaded machine while still bounding a hang. J3's text fits the DOM
/// budget at 64 MiB, far past what layout can take, so it is refused by the text cap before any layout.
const LIMIT: Duration = Duration::from_secs(60);
const CASE_ENV: &str = "MEOW_JS_CASE";
/// The shell's own worker stack (`MAX_DEPTH` is sized for it), so a result here is about the engine and
/// the browser's real limits, not a smaller stack the browser does not have (P2-17).
const STACK: usize = 256 << 20;

fn html(case: &str) -> String {
    let script = |js: &str| format!("<script>{js}</script>");
    let body = match case {
        // J1: escape codes in console.*, in an exception message and in a script's `src` label.
        "j1" => format!(
            "{}{}<script src=\"x\u{1b}[31mred\u{7}.js\"></script>",
            script(r"console.log('A\x1b]52;c;cHduZWQ=\x07B'); console.error('C\x1b[2JD');"),
            script(r"throw new Error('E\x1b[2JF');"),
        ),
        // J2: one 16 MB innerHTML assignment (one native call the JS interrupt handler never reaches).
        "j2" => format!(
            "<div id=d></div>{}",
            script("document.getElementById('d').innerHTML = '<b>x</b>'.repeat(2e6);")
        ),
        // J3: thirty 16 MB text nodes, all copied into native memory.
        "j3" | "j3_build" => script(
            "var s = 'x'.repeat(16 * 1024 * 1024); for (var i = 0; i < 30; i++) \
             document.body.appendChild(document.createTextNode(s));",
        ),
        // J4: ten scripts that never return; the 2 s budget is per script.
        "j4" => script("for (;;) {}").repeat(10),
        // J5: JS-built nesting.
        "j5_300" => script(&nest(300)),
        "j5_depth_cap" => script(&format!(
            "setTimeout(function () {{ document.body.id = 'depth-timer-ran'; }}, 0);\n\
             {}\n\
             var last = piece(192); p.appendChild(last[0]); p = last[1];\n\
             var over = document.createElement('div'); over.id = 'over-depth-limit';\n\
             try {{ p.appendChild(over); }} catch (error) {{\n\
                 if (!(error instanceof RangeError)) throw error;\n\
                 p.id = 'at-depth-limit';\n\
             }}",
            nest_pieces(8000)
        )),
        // P2-17: script depth at and past the limit (`meow_shell::depth::MAX_DEPTH`, D107). 8000 is under it
        // and must build and lay out; 9000 is over it, so the script's own insertion throws and the page
        // still finishes.
        "j5_8000" => script(&nest_pieces(8000)),
        "j5_9000" => script(&nest_pieces(9000)),
        other => panic!("unknown case {other}"),
    };
    format!("<!doctype html><body>{body}")
}

fn nest(depth: usize) -> String {
    format!(
        "var p = document.body; for (var i = 0; i < {depth}; i++) \
         {{ var d = document.createElement('div'); p.appendChild(d); p = d; }}"
    )
}

/// `nest`, built in pieces of 250 so the build stays inside the script budget: a one-by-one append walks
/// every ancestor (the cycle check), which is tens of millions of steps at this depth.
fn nest_pieces(depth: usize) -> String {
    format!(
        "function piece(n) {{ var top = document.createElement('div'), e = top; \
         for (var k = 1; k < n; k++) {{ var d = document.createElement('div'); e.appendChild(d); e = d; }} \
         return [top, e]; }} \
         var p = document.body; \
         for (var i = 0; i < {depth}; i += 250) {{ var s = piece(250); p.appendChild(s[0]); p = s[1]; }}"
    )
}

/// Peak resident memory of this process in KiB (`VmHWM`), 0 if unreadable.
fn peak_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("VmHWM:")?
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()
            })
        })
        .unwrap_or(0)
}

/// The child half: runs only when `MEOW_JS_CASE` is set (otherwise this "test" does nothing).
#[test]
fn child() {
    let Ok(case) = std::env::var(CASE_ENV) else {
        return;
    };
    let page = html(&case);
    // A big stack for the worker like the main thread's, so a result is about the engine, not the harness.
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let started = Instant::now();
            let mut doc = meow_shell::build_page(&page, "probe.html", None);
            if case == "j5_depth_cap" {
                use meow_shell::depth::{IMPLIED, MAX_DEPTH, measure};

                assert!(
                    doc.query_selector("#over-depth-limit").unwrap().is_none(),
                    "the script attached a node past the depth limit"
                );
                assert!(
                    doc.query_selector("#at-depth-limit").unwrap().is_some(),
                    "the last allowed level stayed attached after the next append threw RangeError"
                );
                assert_eq!(measure(&doc).depth, MAX_DEPTH + IMPLIED);
                doc.tick(Instant::now() + Duration::from_millis(20));
                assert!(
                    doc.query_selector("#depth-timer-ran").unwrap().is_some(),
                    "the timer scheduled before the insertion attempt ran"
                );
            }
            println!("PROBE_BUILT secs={:.2}", started.elapsed().as_secs_f64());
            let mut viewport = doc.viewport().clone();
            viewport.window_size = (800, 600);
            doc.set_viewport(viewport);
            if !case.ends_with("_build") {
                doc.resolve_at_time_origin();
            }
            println!("PROBE_DONE secs={:.2}", started.elapsed().as_secs_f64());
        })
        .unwrap()
        .join()
        .expect("probe thread panicked");
    println!("PROBE_PEAK_RSS_KB {}", peak_rss_kb());
}

struct Outcome {
    /// `None` when killed at the limit.
    status: Option<std::process::ExitStatus>,
    elapsed: Duration,
    stdout: String,
    stderr: Vec<u8>,
}

impl Outcome {
    fn describe(&self) -> String {
        format!(
            "status {:?} after {:.1?}; stdout {:?}; stderr tail {:?}",
            self.status,
            self.elapsed,
            self.stdout.trim(),
            String::from_utf8_lossy(&self.stderr[self.stderr.len().saturating_sub(300)..])
        )
    }

    fn peak_rss_mb(&self) -> u64 {
        self.stdout
            .lines()
            .find_map(|l| l.strip_prefix("PROBE_PEAK_RSS_KB ")?.parse::<u64>().ok())
            .unwrap_or(0)
            / 1024
    }

    /// Finished normally: exited 0 inside the limit and printed its completion line.
    fn finished(&self) -> bool {
        self.status.is_some_and(|s| s.success()) && self.stdout.contains("PROBE_DONE")
    }
}

/// The probes are CPU- and memory-bound: each child builds a page with a 256 MiB stack thread and
/// then lays it out. Running them at once made the deepest J5 probe compete with five other children
/// on the gate's machine, so one child at a time keeps the deadline about the probe, not the schedule.
static PROBE: Mutex<()> = Mutex::new(());

fn run(case: &str) -> Outcome {
    // A poisoned lock means an earlier probe panicked; still let the rest run rather than hang.
    let _probe = PROBE.lock().unwrap_or_else(|e| e.into_inner());
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(CASE_ENV, case)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("re-execute the test binary");
    let drain = |mut pipe: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    };
    let out = drain(Box::new(child.stdout.take().unwrap()));
    let err = drain(Box::new(child.stderr.take().unwrap()));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(50));
    };
    Outcome {
        status,
        elapsed: started.elapsed(),
        stdout: String::from_utf8_lossy(&out.join().unwrap()).into_owned(),
        stderr: err.join().unwrap(),
    }
}

#[test]
fn j1_escape_codes_never_reach_the_terminal() {
    let o = run("j1");
    assert!(o.finished(), "{}", o.describe());
    // The probe's console.log, thrown error and script label each carry ESC (0x1b) or BEL (0x07).
    let raw: Vec<u8> = o
        .stderr
        .iter()
        .copied()
        .filter(|b| *b == 0x1b || *b == 0x07)
        .collect();
    assert!(raw.is_empty(), "raw control bytes on stderr: {raw:?}");
    // The text itself is still reported, escaped.
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("cHduZWQ"),
        "{}",
        o.describe()
    );
}

/// J2 was one 16 MB native call that never finished (killed at 60 s, 1.3 GB RSS); the deadline check
/// in the natives and the input cap (D32) bound it: 0.3 s.
#[test]
fn j2_a_16mb_inner_html_ends_within_the_limit() {
    let o = run("j2");
    assert!(o.finished(), "{}", o.describe());
}

/// Parse and scripts only (no layout): the DOM budget (D32) stops the loop and memory stays bounded.
#[test]
fn j3_the_dom_budget_stops_thirty_16mb_text_nodes() {
    let o = run("j3_build");
    assert!(o.finished(), "{}", o.describe());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("DOM budget exceeded"),
        "{}",
        o.describe()
    );
    assert!(
        o.peak_rss_mb() < 400,
        "peak RSS {} MB; {}",
        o.peak_rss_mb(),
        o.describe()
    );
}

#[test]
fn j3_the_page_with_the_budgeted_text_lays_out_within_the_limit() {
    let o = run("j3");
    assert!(o.finished(), "{}", o.describe());
}

/// Measured 5.2 s in a debug build (the review saw 20.1 s with a per-script budget): a per-document
/// deadline now bounds it.
#[test]
fn j4_ten_endless_scripts_end_within_the_limit() {
    let o = run("j4");
    assert!(o.finished(), "{}", o.describe());
}

#[test]
fn j5_js_built_nesting_under_the_stack_limit_survives() {
    let o = run("j5_300");
    assert!(o.finished(), "{}", o.describe());
}

#[test]
fn j5_script_built_nesting_past_the_depth_limit_is_refused() {
    let o = run("j5_depth_cap");
    assert!(o.finished(), "{}", o.describe());
}

#[test]
fn j5_8000_js_nesting_just_under_the_limit_does_not_crash() {
    let o = run("j5_8000");
    assert!(o.finished(), "{}", o.describe());
}

#[test]
fn j5_9000_js_nesting_over_the_limit_is_refused_and_does_not_crash() {
    let o = run("j5_9000");
    assert!(o.finished(), "{}", o.describe());
}
