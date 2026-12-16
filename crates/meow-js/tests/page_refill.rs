//! FR4: the page's JS budget is a burst that comes back while the page idles, so a long-lived page keeps
//! answering instead of going deaf for good once it has used 5 s.
//!
//! The refill reads the wall clock, so the waits this file proves — eight idle seconds, four — do not fit
//! in a gate. Each test that waits runs under `with_idle_scale(8.0, …)`, which credits idle time eight
//! times faster: every wait below is the real one divided by eight and the earn is the same, and a sleep
//! only ever runs long, so eight times a wait is at least that many idle seconds. Every threshold is the
//! one the production clock meets, and the shell's own rate is pinned by
//! `an_idle_half_second_earns_an_eighth_of_a_second_of_js` in meow-js.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{start, with_idle_scale};

/// An engine whose page budget is spent: three 2 s spins use the whole 5 s burst.
fn spent_page() -> meow_js::Js {
    let mut doc: BaseDocument = HtmlDocument::from_html(
        "<p>x</p><script>1</script>",
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, None);
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("engine");
    for _ in 0..3 {
        assert!(js.eval("spin", "while(true){}").is_err());
    }
    js
}

/// How long a spin runs after `idle` seconds of not running: the slice it is given is what it earned.
fn spin_after(js: &meow_js::Js, idle: Duration) -> Duration {
    std::thread::sleep(idle);
    let started = Instant::now();
    assert!(js.eval("spin", "while(true){}").is_err());
    started.elapsed()
}

#[test]
fn a_hidden_page_earns_nothing_while_it_idles() {
    // A hidden tab gets no idle top-up. Before, it earned a tenth of the visible rate, which kept a
    // hidden busy-looping page at about 2.5% of a core for as long as it stayed hidden.
    with_idle_scale(8.0, || {
        let js = spent_page();
        js.set_visible(false);
        // Eight hidden seconds at the old tenth-rate earned about 200 ms of JS; at zero it earns
        // nothing, so the spin is cut at once.
        let hidden = spin_after(&js, Duration::from_secs(1));
        assert!(
            hidden < Duration::from_millis(100),
            "eight hidden seconds earned {hidden:?} of JS, so the hidden refill is not zero"
        );
    });
}

#[test]
fn switching_a_hidden_page_visible_brings_its_refill_back() {
    with_idle_scale(8.0, || {
        let js = spent_page();
        js.set_visible(false);
        let _ = spin_after(&js, Duration::from_millis(500));
        // Shown again: the same four idle seconds are worth the visible rate, about a second of JS.
        js.set_visible(true);
        let again = spin_after(&js, Duration::from_millis(500));
        assert!(
            again > Duration::from_millis(500),
            "after being shown the page earned only {again:?}"
        );
    });
}

#[test]
fn a_page_hidden_with_budget_banked_still_runs_its_slice() {
    // Hiding stops the refill; it does not take away budget the page already has. A spin started while hidden
    // runs its own slice to the script budget, not a cut one.
    let mut doc: BaseDocument = HtmlDocument::from_html(
        "<p>x</p><script>1</script>",
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, None);
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("engine");
    js.set_visible(false);
    let started = Instant::now();
    assert!(js.eval("spin", "while(true){}").is_err());
    let ran = started.elapsed();
    assert!(
        ran > Duration::from_millis(500),
        "a banked slice was cut to {ran:?} by hiding the tab"
    );
}

#[test]
fn a_page_that_used_its_budget_answers_again_after_idling() {
    with_idle_scale(8.0, || {
        let mut doc: BaseDocument = HtmlDocument::from_html(
            "<p>x</p><script>1</script>",
            DocumentConfig {
                html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
                ..DocumentConfig::default()
            },
        )
        .into_inner();
        let (js, errors) = start(&mut doc, None);
        assert!(errors.is_empty(), "{errors:?}");
        let js = js.expect("engine");
        // Two seconds, two seconds, and the last one: 5 s of the page's budget, back to back.
        for _ in 0..3 {
            assert!(js.eval("spin", "while(true){}").is_err());
        }
        // Four idle seconds earn a quarter of that back: a full second of JS.
        std::thread::sleep(Duration::from_millis(500));
        let started = Instant::now();
        let answer = js.eval("spin", "while(true){}");
        assert!(answer.is_err(), "the spin was not interrupted");
        assert!(
            started.elapsed() > Duration::from_millis(500),
            "the page got no budget back: {:?}",
            started.elapsed()
        );
    });
}

#[test]
fn the_idle_scale_seam_refuses_a_scale_that_cannot_be_a_rate() {
    // A NaN, infinite, negative or absurdly large scale would travel into `Duration::mul_f64` inside
    // `refill` and panic on the first call into JS: the typo must fail at the seam instead. A huge
    // finite rate is the one the old `is_finite && >= 0.0` check let through.
    for scale in [f64::NAN, f64::INFINITY, -1.0, 1e300] {
        let refused = std::panic::catch_unwind(|| with_idle_scale(scale, || {})).is_err();
        assert!(refused, "with_idle_scale accepted {scale}");
    }
}
