//! A generative crash hunt over the page pipeline, for ALPHA row 9 ("does not crash on bad pages"):
//! the corpus lists hand-written hostile pages, and this file builds hostile *new* ones from a grammar
//! — deep and unbalanced nesting, misnested and unclosed tags, tables in odd places, huge attribute
//! values and counts, NULs and entity lies, CSS with extreme numbers and nested `calc`, every layout
//! mode mixed, and scripts that mutate the tree, observe it, recurse or throw from a getter.
//!
//! Each case runs through `meow_shell::build_page` (parse, run every script), one layout at 800x600 and
//! a few `tick`s in a child process (this test binary re-executed with [`PAGE_ENV`]), because the
//! outcomes that matter are the ones a thread cannot survive: a native stack overflow aborts the
//! process, and a native call that never returns cannot be cancelled. The parent kills the child at
//! [`LIMIT`] and reads its exit status, stderr and peak memory.
//!
//! The property: the child finishes inside the deadline with a zero exit status, having printed
//! [`DONE`], with no panic in its stderr and under [`MEMORY_CEILING_MB`]. A failure prints the shrunk
//! page to paste into `corpus.rs` or `js_corpus.rs` as a regression.
//!
//! Runs are seeded and small so the gate stays fast: `MEOW_FUZZ_CASES=<n>` sets how many pages are
//! built (default [`DEFAULT_CASES`]) and `MEOW_FUZZ_SEED=<n>` the seed (default [`DEFAULT_SEED`]). A
//! failure prints the seed and the page, so either one alone reproduces it.
//!
//! No page here needs a network, a window or a file: `build_page` is handed the text and a no-op
//! provider, exactly as `corpus.rs` does.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::test_runner::{
    Config, RngSeed, TestCaseError, TestCaseResult, TestError, TestRunner,
};

/// What one case must finish within. A case builds and lays out a page of at most a few hundred KiB
/// in a debug build; the corpus's deepest generated case takes seconds, so this is a guard against a
/// lost child, not a performance target.
const LIMIT: Duration = Duration::from_secs(60);
/// The shell's own worker stack (`MAX_DEPTH` is sized for it), so a result is about the engine and the
/// browser's real limits, not a smaller stack the browser does not have.
const STACK: usize = 256 << 20;
/// The file the parent writes the page to and the child reads it from: a page can be larger than an
/// environment variable may be, and `CARGO_TARGET_TMPDIR` is this checkout's `target/tmp`.
const PAGE_ENV: &str = "MEOW_FUZZ_PAGE";
const DONE: &str = "FUZZ_DONE";
/// Peak resident memory a case may reach. Measured on staging: a generated page that fills the script's
/// `innerHTML` budget peaks at 47 MB, and the heaviest CSS shape at 39 MB (a debug build's parse, style,
/// layout and the 256 MiB worker thread, whose untouched pages are not resident). 512 MiB keeps ten
/// times that headroom and still fails a page that makes the browser grow without bound; it is also
/// the order of the corpus's DOM-budget allowance (400 MB for its 30x16 MB text case).
const MEMORY_CEILING_MB: u64 = 512;
/// Pages per run: 12 keeps this file around 3.5 s in a debug build (each case is a process; measured on
/// staging). The orchestrator's long run sets `MEOW_FUZZ_CASES` high.
const DEFAULT_CASES: u32 = 12;
/// A fixed seed, so the gate's 12 pages are the same 12 every time; `MEOW_FUZZ_SEED` picks others.
const DEFAULT_SEED: u64 = 2026_1221;
/// The five clamp extremes: a length or percentage far outside the layout range is clamped as it
/// crosses into layout ("Huge CSS lengths are clamped before layout").
const CLAMP_EXTREMES: &[&str] = &["1e308px", "-1e308px", "1e39px", "1e300%", "calc(1e308px)"];
/// The properties that clamp covers; every generated page carries each extreme on each of them.
const CLAMP_PROPERTIES: &[&str] = &[
    "width",
    "height",
    "margin",
    "font-size",
    "line-height",
    "text-indent",
    "letter-spacing",
    "word-spacing",
    "grid-row",
];

fn target_tmp() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
}

/// The child's page file. Cases run one at a time ([`ONE_CASE`]) and the child reads it before the
/// parent returns; the name carries this process's pid so two runs against one target dir cannot
/// overwrite each other's failing page.
fn page_file() -> PathBuf {
    target_tmp().join(format!("fuzz_pages_case.{}.html", std::process::id()))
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

/// The child half: runs only when [`PAGE_ENV`] is set (otherwise this "test" does nothing).
#[test]
fn child() {
    let Ok(path) = std::env::var(PAGE_ENV) else {
        return;
    };
    let page = std::fs::read_to_string(&path).expect("the parent wrote the page");
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let started = Instant::now();
            let mut doc = meow_shell::build_page(&page, "fuzz.html", None);
            let mut viewport = doc.viewport().clone();
            viewport.window_size = (800, 600);
            doc.set_viewport(viewport);
            doc.resolve_at_time_origin();
            // A few turns of the event loop: due timers, the microtasks they queue, then the layout
            // of whatever the tree became.
            for step in 0..4 {
                doc.tick(started + Duration::from_millis(50 * (step + 1)));
                doc.resolve_at_frame_time();
            }
            println!("FUZZ_PEAK_RSS_KB {}", peak_rss_kb());
        })
        .expect("spawn the page thread")
        .join()
        .expect("the page thread panicked");
    println!("{DONE}");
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
            String::from_utf8_lossy(&self.stderr[self.stderr.len().saturating_sub(400)..])
        )
    }

    fn peak_rss_mb(&self) -> u64 {
        self.stdout
            .lines()
            .find_map(|l| l.strip_prefix("FUZZ_PEAK_RSS_KB ")?.parse::<u64>().ok())
            .unwrap_or(0)
            / 1024
    }
}

/// Each case is a child process that parses, styles and lays out a page. They run one at a time so a
/// deadline is about the page, not the schedule (as `js_corpus.rs` does for its probes).
static ONE_CASE: Mutex<()> = Mutex::new(());

fn run_page(page: &str) -> Outcome {
    let _one = ONE_CASE.lock().unwrap_or_else(|e| e.into_inner());
    run_page_exclusive(page)
}

/// [`run_page`] with [`ONE_CASE`] already held. A failing page stays on disk so it can be pasted
/// into `corpus.rs`; a passing one leaves nothing behind.
fn run_page_exclusive(page: &str) -> Outcome {
    let path = page_file();
    std::fs::write(&path, page).expect("write the case page");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(PAGE_ENV, &path)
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
        if let Some(status) = child.try_wait().expect("poll the case") {
            break Some(status);
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(50));
    };
    let outcome = Outcome {
        status,
        elapsed: started.elapsed(),
        stdout: String::from_utf8_lossy(&out.join().unwrap()).into_owned(),
        stderr: err.join().unwrap(),
    };
    if failure(&outcome).is_none() {
        let _ = std::fs::remove_file(&path);
    }
    outcome
}

/// Why a finished case is not a pass, or `None` when it is: exits zero, prints [`DONE`], no panic
/// on stderr, and stays under [`MEMORY_CEILING_MB`].
fn failure(o: &Outcome) -> Option<String> {
    if !o.status.is_some_and(|s| s.success()) {
        return Some(format!(
            "the page pipeline did not finish normally: {}",
            o.describe()
        ));
    }
    if !o.stdout.contains(DONE) {
        return Some(format!("no completion line: {}", o.describe()));
    }
    let stderr = String::from_utf8_lossy(&o.stderr);
    if stderr.contains("panicked") || stderr.contains("stack overflow") {
        return Some(format!("the page pipeline panicked: {}", o.describe()));
    }
    if o.peak_rss_mb() >= MEMORY_CEILING_MB {
        return Some(format!(
            "peak RSS {} MB, ceiling {MEMORY_CEILING_MB} MB: {}",
            o.peak_rss_mb(),
            o.describe()
        ));
    }
    None
}

/// The property one page must hold: finishes, exits zero, says [`DONE`], no panic on stderr, and stays
/// under [`MEMORY_CEILING_MB`].
fn check(page: String) -> TestCaseResult {
    let o = run_page(&page);
    if let Some(why) = failure(&o) {
        return Err(TestCaseError::Fail(why.into()));
    }
    Ok(())
}

/// A number from the environment, if it parses.
fn read<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok()?.parse().ok()
}

fn config() -> Config {
    Config {
        cases: read("MEOW_FUZZ_CASES").unwrap_or(DEFAULT_CASES),
        rng_seed: RngSeed::Fixed(read("MEOW_FUZZ_SEED").unwrap_or(DEFAULT_SEED)),
        // Nothing is written next to the tests: a failure prints its page instead.
        failure_persistence: None,
        // Shrinking runs real pages, so it is bounded by both counts. A layout that hangs costs the
        // full case deadline on each iteration, so ten keeps a hung shrink inside a few minutes
        // instead of an hour.
        max_shrink_iters: 10,
        max_shrink_time: 30_000,
        ..Config::default()
    }
}

/// Two runs of this binary against one target dir must not overwrite each other's case page: the
/// name carries this process's pid.
#[test]
fn the_case_file_name_is_this_process_own() {
    let name = page_file()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(
        name.contains(&std::process::id().to_string()),
        "case page name has no pid: {name}"
    );
}

/// A shrink step that hangs costs the full case deadline, so the iteration count stays small
/// enough to bound a hung gate.
#[test]
fn shrinking_is_capped_at_ten_iterations() {
    let iters = config().max_shrink_iters;
    assert!(iters <= 10, "shrink iterations: {iters}");
}

/// A passing case must not leave its page in `target/tmp`: before, every run added a pid-named
/// file that nothing ever removed.
#[test]
fn a_passing_case_leaves_no_case_file_behind() {
    let _one = ONE_CASE.lock().unwrap_or_else(|e| e.into_inner());
    let outcome = run_page_exclusive("<!doctype html><body><p>fine</p>");
    assert!(
        failure(&outcome).is_none(),
        "the control page did not pass: {}",
        outcome.describe()
    );
    assert!(
        !page_file().exists(),
        "the passing case left {:?} behind",
        page_file()
    );
}

#[test]
fn hostile_pages_do_not_crash_the_page_pipeline() {
    let mut runner = TestRunner::new(config());
    if let Err(e) = runner.run(&page(), check) {
        if let TestError::Fail(_, page) = &e {
            eprintln!(
                "\n--- the shrunk page, paste it into corpus.rs (or js_corpus.rs) as a regression ---\n\
                 {page}\n--- end of page ---"
            );
        }
        panic!("a hostile page crashed the pipeline: {e}");
    }
}

/// One page: the clamp extremes every run must cross, then a document of 1-8 pieces from the
/// grammar below.
fn page() -> impl Strategy<Value = String> {
    prop::collection::vec(piece(), 1..=8).prop_map(|pieces| {
        format!(
            "<!doctype html><body>\n{}\n{}",
            clamp_extremes_page(),
            pieces.join("\n")
        )
    })
}

/// Every clamp extreme on every clamped property, so each generated page crosses the clamp on
/// every gate run.
fn clamp_extremes_page() -> String {
    let mut html = String::from("<style>");
    for (i, property) in CLAMP_PROPERTIES.iter().enumerate() {
        for value in CLAMP_EXTREMES {
            html.push_str(&format!(".c{i} {{ {property}: {value}; }}"));
        }
    }
    html.push_str("</style>");
    for i in 0..CLAMP_PROPERTIES.len() {
        html.push_str(&format!(
            "<div class=\"c{i}\"><span>clamp</span><div>inner</div></div>"
        ));
    }
    html
}

fn piece() -> impl Strategy<Value = String> {
    prop_oneof![
        2 => deep_nesting(),
        2 => misnested(),
        2 => tables(),
        2 => attributes(),
        2 => odd_text(),
        2 => stylesheet(),
        2 => layout_mix(),
        4 => script(),
    ]
}

fn deep_nesting() -> impl Strategy<Value = String> {
    prop_oneof![
        2 => (1..=900usize).prop_map(|n| format!("{}{}", "<div>".repeat(n), "</div>".repeat(n))),
        // Unbalanced: every level opened, a handful closed. The parser's markup depth cap meets it.
        2 => (1..=2500usize).prop_map(|n| format!("{}<p>", "<span>x".repeat(n))),
        2 => (1..=600usize, 0..=20usize)
            .prop_map(|(n, closed)| format!("{}{}", "<div>".repeat(n), "</div>".repeat(closed))),
        1 => Just("<div><p><div><li><td><div>".repeat(200)),
    ]
}

/// Tags whose end does not match their start, in the arrangements the HTML tree builder has special
/// rules for (formatting elements, `p` vs block, nested forms and anchors).
fn misnested() -> impl Strategy<Value = String> {
    const SHAPES: &[&str] = &[
        "<b><i>x</b>y</i>",
        "<p><div>x</div></p>",
        "<a href=#>x<a href=#>y</a></a>",
        "<table><tr><td>x</table>",
        "<select><option><div>x",
        "<form><form>x</form>",
        "<pre><b>x</pre>y</b>",
        "<svg><p><b>x</svg>",
        "<nobr><nobr><nobr>x",
        "<button><button>x",
        "<h1><h2>x</h1></h2>",
        "<dl><dt><dd><dt>x",
        "<object><param><embed>x",
        "<template><tr><td>x",
        "<frameset><frame><body>x",
    ];
    prop::collection::vec(prop::sample::select(SHAPES.to_vec()), 1..=24)
        .prop_map(|shapes| shapes.concat())
}

fn tables() -> impl Strategy<Value = String> {
    prop_oneof![
        2 => (1..=50usize).prop_map(|k| format!("<table>{}<tr><td>x</table>", "<tr><td>a".repeat(k))),
        2 => (1..=20usize).prop_map(|k| format!("<p><table>{}</table></p>", "<tbody><tr><td>b".repeat(k))),
        1 => Just("<table><caption><table><colgroup><col><tr><td><table>".repeat(50)),
        1 => Just("<table><tfoot><tr><td>f<tr><td>g<tbody><tr><td>b</table>".to_string()),
        1 => Just("<table><col><col><thead><td><th>x<tbody><col><td>y</table>".to_string()),
    ]
}

fn attributes() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => (
            prop::sample::select(vec!['a', '"', '<', '\u{0}', 'é', '&']),
            0..=12_000usize
        )
            .prop_map(|(c, n)| format!("<div class=\"{}\">x</div>", c.to_string().repeat(n))),
        2 => (1..=150usize).prop_map(|k| {
            let mut tag = String::from("<div");
            for i in 0..k {
                tag.push_str(&format!(" a{i}=\"v{i}\""));
            }
            tag.push_str(">x</div>");
            tag
        }),
        1 => Just("<div a a=b =c d==e f='g'h>".to_string()),
        1 => Just("<img src=\"data:text/html,<b>\" onerror=\"1\" onload=alert(1)>".to_string()),
        1 => Just("<div style=\"width:99999999px;height:-0;color:rgb(99999999,0,0)\">x</div>".to_string()),
    ]
}

/// Text the decoder would have produced: NULs, controls, a BOM in the middle, replacement characters,
/// and character references that lie about their code point.
fn odd_text() -> impl Strategy<Value = String> {
    prop_oneof![
        1 => Just(
            "<p>\u{0}\u{1}\u{7f}\u{feff}\u{fffd}&#0;&#x110000;&#xD800;&#xFFFFFFFF;</p>".to_string()
        ),
        2 => (1..=40usize).prop_map(|k| format!("<p>{}</p>", "\u{0}x&#0;</p><script>\u{0}".repeat(k))),
        1 => Just("<p>&amp;&notanentity;&#x;</p><pre>\u{0}\r\n\u{feff}</pre>".to_string()),
    ]
}

fn stylesheet() -> impl Strategy<Value = String> {
    // The extremes at the range a browser's layout supports (1e8 px, which the corpus's
    // `extreme-numbers.html` already proves 99 999 999 px lays out) sit next to the clamp extremes:
    // a length far outside that range is clamped as it crosses into layout ("Huge CSS lengths are
    // clamped before layout"), and `corpus.rs` keeps the fixed pages for the text-length family.
    let mut numbers = vec![
        "99999999",
        "-99999999",
        "1e-30",
        "-0",
        "NaN",
        "calc(1px * 100000000)",
        "min(99999999px, -99999999px)",
        "1000000%",
        "repeat(1000, 1px)",
    ];
    numbers.extend_from_slice(CLAMP_EXTREMES);
    let number = prop::sample::select(numbers);
    let mut properties = CLAMP_PROPERTIES.to_vec();
    properties.push("z-index");
    (
        prop::collection::vec((number, prop::sample::select(properties)), 1..=20),
        0..=64usize,
    )
        .prop_map(|(rules, calc_depth)| {
            let mut css = String::from("<style>");
            for (value, property) in rules {
                css.push_str(&format!("p {{ {property}: {value}; }}"));
            }
            // Deeply nested `calc`, then the parts that touch loading and animation.
            css.push_str(&format!(
                "p {{ width: {}1px{}; }}",
                "calc(".repeat(calc_depth),
                ")".repeat(calc_depth)
            ));
            css.push_str(
                "@import url(\"data:text/css,@import%20url(data:text/css,x)\");\n\
                 @import \"self.css\";\n\
                 @import \"self.css\";\n\
                 div { display:grid; grid-template-columns: repeat(1000, minmax(0, 1fr)); }\n\
                 div { display:flex; flex-wrap:wrap; float:left; position:absolute; top:99999999px; }\n\
                 @keyframes k { from { transform: matrix(99999999,1,1,1,99999999,99999999) } to { opacity: -0 } }\n\
                 @font-face { font-family: f; src: url(data:font/woff2;base64,AAAA) }\n\
                 </style><p class=x>styled</p><div><span>grid</span></div>",
            );
            css
        })
}

fn layout_mix() -> impl Strategy<Value = String> {
    let mut styles: Vec<String> = vec![
        "float:left",
        "float:right;clear:both",
        "position:absolute;top:99999999px",
        "position:fixed;left:-99999999px",
        "display:grid;grid-template-columns:repeat(10,minmax(0,1fr))",
        "display:flex;flex-wrap:wrap",
        "display:inline-grid;grid-row:99999999",
        "position:sticky;top:0",
        "transform:matrix(99999999,1,1,1,99999999,99999999)",
        "columns:99999999px 1px",
        "writing-mode:vertical-rl",
        "direction:rtl",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    for property in CLAMP_PROPERTIES {
        for value in CLAMP_EXTREMES {
            styles.push(format!("{property}:{value}"));
        }
    }
    prop::collection::vec(prop::sample::select(styles), 1..=30).prop_map(|styles| {
        styles
            .into_iter()
            .map(|style| {
                format!("<div style=\"{style}\"><span>t</span><table><tr><td>c</table></div>")
            })
            .collect::<String>()
    })
}

fn script() -> impl Strategy<Value = String> {
    prop_oneof![
        // One `innerHTML` assignment, sized between tiny and the input cap's neighbourhood.
        3 => (1..=2000usize).prop_map(|n| format!(
            "<div id=d></div><script>document.getElementById('d').innerHTML = '<b>x</b>'.repeat({n});</script>"
        )),
        // Build, then empty, then build again.
        1 => Just(
            "<ul id=l></ul><script>var l=document.getElementById('l'); \
             for (var i=0;i<300;i++){ l.appendChild(document.createElement('li')); } \
             l.innerHTML=''; \
             for (var i=0;i<300;i++){ var li=document.createElement('li'); \
             li.appendChild(document.createTextNode('x'+i)); l.appendChild(li); }</script>"
                .to_string()
        ),
        // Removing children while walking the live list, then replacing the tree under it.
        1 => Just(
            "<div id=w><b>1</b><i>2</i><u>3</u></div><script>var w=document.getElementById('w'); \
             var kids=Array.prototype.slice.call(w.children); \
             for (var i=0;i<kids.length;i++){ w.removeChild(kids[i]); } \
             for (var i=0;i<w.children.length;i++){ w.removeChild(w.children[i]); } \
             w.innerHTML='<p>after</p>';</script>"
                .to_string()
        ),
        // Custom elements that upgrade, add children and get defined a second time (which must throw).
        1 => Just(
            "<x-fuzz><b>a</b></x-fuzz><script>try{customElements.define('x-fuzz', \
             class extends HTMLElement{connectedCallback(){ this.appendChild(document.createElement('span')); }});}catch(e){} \
             try{customElements.define('x-fuzz', class extends HTMLElement{});}catch(e){} \
             document.body.appendChild(document.createElement('x-fuzz'));</script>"
                .to_string()
        ),
        // An observer whose callback mutates what it observes, then stops.
        1 => Just(
            "<div id=m></div><script>var m=document.getElementById('m'); var seen=0; \
             var o=new MutationObserver(function(r){ seen+=r.length; \
             if (seen<1000) m.setAttribute('data-n', ''+seen); }); \
             o.observe(m,{subtree:true,childList:true,attributes:true}); \
             for(var i=0;i<50;i++){ m.appendChild(document.createElement('i')); } \
             setTimeout(function(){ o.disconnect(); },0);</script>"
                .to_string()
        ),
        // A timer that re-arms itself, and an interval that is cleared from another timer.
        1 => Just(
            "<script>var n=0; function again(){ if(++n<40){ setTimeout(again, 0); } } setTimeout(again,0); \
             var id=setInterval(function(){ document.title='t'+n; }, 1); \
             setTimeout(function(){ clearInterval(id); }, 50);</script>"
                .to_string()
        ),
        // Deep recursion in JS, caught: the engine's own limit answers, the page survives.
        1 => Just(
            "<script>function f(n){ return n ? f(n-1) : 0; } try { f(100000); } catch (e) {} \
             (function g(n){ if (n) { try { g(n-1); } catch (e) {} } })(100000);</script>"
                .to_string()
        ),
        // A getter and a setter that throw from the tree the layout and the scripts both read.
        1 => Just(
            "<script>try { Object.defineProperty(document.body, 'innerHTML', { \
             get: function(){ throw new Error('nope'); }, set: function(){ throw new Error('nope2'); } }); } catch(e){} \
             try { document.body.innerHTML; } catch(e){} \
             document.body.setAttribute('data-x','1');</script>"
                .to_string()
        ),
        // Malformed markup through `innerHTML`, NULs and an unclosed tag included.
        1 => Just(
            "<div id=h></div><script>var h=document.getElementById('h'); \
             h.innerHTML='<p>\u{0}<b>x<table><tr><td>y</b></table>'; \
             try { h.insertAdjacentText('beforeend','\u{0}'); } catch(e) {}</script>"
                .to_string()
        ),
    ]
}
