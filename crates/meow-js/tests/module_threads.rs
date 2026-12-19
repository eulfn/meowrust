//! Module fetch threads: the loader fetches a missed import on a thread of its own and waits for it
//! only within the running script's budget, so a thread can outlive the wait. Those threads are
//! counted browser-wide, and an import asked for once the budget is spent starts none. Its own test
//! binary, because it counts the process's threads.

use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::start;

/// Accepts every connection and never answers it.
fn serve_holding() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            thread::spawn(move || {
                let _held = stream;
                thread::sleep(Duration::from_secs(40));
            });
        }
    });
    base
}

/// Threads of this process named `meow-module` (Linux).
fn module_threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .map(|tasks| {
            tasks
                .flatten()
                .filter(|t| {
                    std::fs::read_to_string(t.path().join("comm"))
                        .is_ok_and(|name| name.trim() == "meow-module")
                })
                .count()
        })
        .unwrap_or(0)
}

/// `import()` in a loop against a server that never answers: the first import waits out the
/// script's budget, and none after it may leave a fetch thread behind; across pages (a page that
/// reloads itself) the live ones stay under the browser's cap.
#[test]
fn imports_past_the_budget_leave_no_fetch_threads_behind() {
    let base = serve_holding();
    let url = format!("{base}/page.html");
    for _ in 0..3 {
        let mut doc: BaseDocument = HtmlDocument::from_html(
            r#"<script type="module">for (let i = 0; i < 40; i++) import('/hang' + i + '.js').catch(() => {});</script>"#,
            DocumentConfig {
                base_url: Some(url.clone()),
                html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
                ..DocumentConfig::default()
            },
        )
        .into_inner();
        let _ = start(&mut doc, Some(&url));
    }
    let live = module_threads();
    assert!(
        live <= 16,
        "{live} module fetch threads are still waiting on the network"
    );
}
