//! Window-free robustness: build a document for each hostile input and require it to finish without
//! a panic or a hang. Each case runs on its own thread with the window's stack size, so a stack
//! overflow cannot take down the rest of the suite, and `catch_unwind` names the case that fails.
//! Debug builds are slow, so the 10 s bound is a hang guard, not a performance target.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

/// The shell now runs its work on a 256 MiB stack; match it so a deep tree is not a false failure.
const STACK: usize = 256 << 20;
const LIMIT: Duration = Duration::from_secs(10);
const TARGET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/links.html");

fn survive(name: &'static str, html: String) {
    let (tx, rx) = channel();
    let started = Instant::now();
    thread::Builder::new()
        .name(name.to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let doc = meow_shell::build_document(&html, TARGET, None);
                drop(doc);
            }));
            let _ = tx.send(result.map_err(|p| {
                p.downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_else(|| "non-string panic".to_owned())
            }));
        })
        .expect("spawn the case thread");
    match rx.recv_timeout(LIMIT) {
        Ok(Ok(())) => println!("{name}: ok in {:?}", started.elapsed()),
        Ok(Err(message)) => panic!("{name}: panicked: {message}"),
        Err(_) => panic!("{name}: no result within {LIMIT:?}"),
    }
}

#[test]
fn hostile_pages_do_not_panic_or_hang() {
    survive(
        "cut_mid_tag",
        "<html><body><div id=\"cut\" data-x=\"abc".to_owned(),
    );
    survive(
        "cut_mid_attribute",
        "<html><body><div id=abc class=def style=\"color:red".to_owned(),
    );
    survive(
        "cut_mid_comment",
        "<html><body><!-- a comment that never closes <p>x".to_owned(),
    );
    survive("deep_div_nesting", "<div>".repeat(5_000));

    let mut text = String::from("<html><body><p>");
    text.push_str(&"x".repeat(3 << 20));
    text.push_str("</p></body></html>");
    survive("text_3mb", text);

    // One repeated name keeps the case about the attribute count, not about interning 100k
    // distinct names (which is quadratic in the debug build and takes ~46 s).
    let mut attrs = String::from("<html><body><div");
    for _ in 0..100_000 {
        attrs.push_str(" data-x=\"v\"");
    }
    attrs.push_str(">x</div></body></html>");
    survive("many_attributes", attrs);

    survive(
        "missing_image",
        "<html><body><img src=\"no-such-file.png\"></body></html>".to_owned(),
    );
    survive(
        "script_syntax_error",
        "<html><body><script>function ( {</script></body></html>".to_owned(),
    );
    survive("empty_body", "<html><body></body></html>".to_owned());

    let bad_utf8 = b"<html><body><p>\xff\xfe\x80</p></body></html>".to_vec();
    survive("invalid_utf8", meow_net::decode(&bad_utf8, None).0);
}
