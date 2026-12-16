//! FR4 / D129: a hidden tab earns no idle refill at all, so a background page only runs what wakes it and a
//! `setInterval` stops until the tab is shown. Measurement is through the public `Js` API, the same way
//! `page_refill.rs` measures the visible rate.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start, with_idle_scale};

fn spent_page() -> Js {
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
    // Three 2 s spins spend the whole 5 s page budget.
    for _ in 0..3 {
        assert!(js.eval("spin", "while(true){}").is_err());
    }
    js
}

fn idle_then_spin(js: &Js, idle: Duration) -> Duration {
    std::thread::sleep(idle);
    let started = Instant::now();
    assert!(js.eval("spin", "while(true){}").is_err());
    started.elapsed()
}

#[test]
fn the_idle_refill_stops_while_hidden_and_comes_back_when_visible() {
    // The refill reads the wall clock, and a test cannot sit out the three waits of eight idle seconds
    // this proves: the seam credits idle time eight times faster, so each wait below is one real
    // second standing for the eight, and the slices it earns are the same (a quarter of a second back
    // per idle second, the rate untouched). Every threshold is the one the production clock meets.
    with_idle_scale(8.0, || {
        let js = spent_page();
        let visible = idle_then_spin(&js, Duration::from_secs(1));
        assert!(
            visible > Duration::from_millis(500),
            "visible: eight idle seconds should earn about two seconds, got {visible:?}"
        );

        // A hidden tab earns nothing: eight hidden seconds at the old tenth-rate earned about 200 ms,
        // so the spin used to run; now it is cut at once.
        js.set_visible(false);
        let hidden = idle_then_spin(&js, Duration::from_secs(1));
        assert!(
            hidden < Duration::from_millis(100),
            "hidden: eight idle seconds earned {hidden:?} of JS, so the hidden refill is not zero"
        );

        js.set_visible(true);
        let again = idle_then_spin(&js, Duration::from_secs(1));
        assert!(
            again > Duration::from_millis(500),
            "visible again: the full refill should be back, got {again:?}"
        );
    });
}
