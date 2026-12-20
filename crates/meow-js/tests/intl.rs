//! `Intl`: QuickJS has none, and pages format prices, dates and counts with it, so a call threw a
//! `ReferenceError` and ended the script. The prelude's `Intl` formats in US English whatever locale
//! is asked for. Window-free, straight through `Js`.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

/// Run `body` (which pushes strings onto `out`) and return what it pushed, one entry per line.
fn run(body: &str) -> Vec<String> {
    let html = format!(
        r#"<p id=o></p><script>
        var out = [];
        try {{ {body} }} catch (e) {{ out.push('threw ' + e); }}
        document.getElementById('o').textContent = out.join('\n');
        </script>"#
    );
    let mut doc: BaseDocument = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (_js, errs) = meow_js::start(&mut doc, None);
    assert!(errs.is_empty(), "{errs:?}");
    let n = doc.get_element_by_id("o").unwrap();
    doc.get_node(n)
        .unwrap()
        .text_content()
        .split('\n')
        .map(str::to_owned)
        .collect()
}

#[test]
fn numbers_are_grouped_and_rounded() {
    let got = run(r#"
        var f = new Intl.NumberFormat('en-US');
        out.push(f.format(1234567.891));
        out.push(new Intl.NumberFormat('en-US', { maximumFractionDigits: 1 }).format(1234.56));
        out.push(new Intl.NumberFormat('en-US', { minimumFractionDigits: 2 }).format(5));
        out.push(new Intl.NumberFormat('en-US', { useGrouping: false }).format(12345));
        out.push(f.format(-0.5));
        out.push((9876543.21).toLocaleString());
        out.push((1e21).toLocaleString());
        out.push(f.format(NaN) + ',' + f.format(-Infinity));
    "#);
    assert_eq!(
        got,
        [
            "1,234,567.891",
            "1,234.6",
            "5.00",
            "12345",
            "-0.5",
            "9,876,543.21",
            "1,000,000,000,000,000,000,000",
            "NaN,-∞"
        ]
    );
}

#[test]
fn currency_percent_and_compact_styles() {
    let got = run(r#"
        out.push(new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' }).format(1234.5));
        out.push(new Intl.NumberFormat('en-US', { style: 'currency', currency: 'EUR' }).format(-3));
        out.push(new Intl.NumberFormat('en-US', { style: 'currency', currency: 'JPY' }).format(1234.5));
        out.push(new Intl.NumberFormat('en-US', { style: 'currency', currency: 'CHF' }).format(2));
        out.push(new Intl.NumberFormat('en-US', { style: 'percent' }).format(0.256));
        out.push(new Intl.NumberFormat('en-US', { notation: 'compact' }).format(1234));
        out.push(new Intl.NumberFormat('en-US', { notation: 'compact' }).format(2500000));
        out.push(new Intl.NumberFormat('en-US', { notation: 'compact' }).format(999));
        var parts = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' })
            .formatToParts(-1234.5).map(p => p.type + '=' + p.value).join(' ');
        out.push(parts);
    "#);
    assert_eq!(
        got,
        [
            "$1,234.50",
            "-€3.00",
            "¥1,235",
            "CHF\u{a0}2.00",
            "26%",
            "1.2K",
            "2.5M",
            "999",
            "minusSign=- currency=$ integer=1 group=, integer=234 decimal=. fraction=50"
        ]
    );
}

#[test]
fn scientific_and_engineering_notation() {
    let got = run(r#"
        var parts = (f, n) => f.formatToParts(n).map(p => p.type + '=' + p.value).join(' ');
        for (var notation of ['scientific', 'engineering']) {
            var f = new Intl.NumberFormat('en-US', { notation });
            out.push(f.resolvedOptions().notation);
            out.push([1.5e6, 1.5e4, -2e-3, -2e-4, 0, NaN].map(f.format).join(','));
            out.push(parts(f, -2e-3));
            out.push(parts(f, NaN) + '|' + parts(f, Infinity) + '|' + parts(f, -Infinity));
            var rounded = new Intl.NumberFormat('en-US', { notation, maximumFractionDigits: 2 });
            out.push([1.23456789e6, 9.99999e5].map(rounded.format).join(','));
        }
        var percent = new Intl.NumberFormat('en-US', {
            notation: 'scientific', style: 'percent', maximumFractionDigits: 1, signDisplay: 'exceptZero'
        });
        out.push(parts(percent, 0.15));
        out.push(percent.format(-0));
        var currency = new Intl.NumberFormat('en-US', {
            notation: 'engineering', style: 'currency', currency: 'USD', signDisplay: 'never'
        });
        out.push(parts(currency, -15000));
    "#);
    assert_eq!(
        got,
        [
            "scientific",
            "1.5E6,1.5E4,-2E-3,-2E-4,0E0,NaN",
            "minusSign=- integer=2 exponentSeparator=E exponentMinusSign=- exponentInteger=3",
            "nan=NaN|infinity=∞|minusSign=- infinity=∞",
            "1.23E6,1E6",
            "engineering",
            "1.5E6,15E3,-2E-3,-200E-6,0E0,NaN",
            "minusSign=- integer=2 exponentSeparator=E exponentMinusSign=- exponentInteger=3",
            "nan=NaN|infinity=∞|minusSign=- infinity=∞",
            "1.23E6,1E6",
            "plusSign=+ integer=1 decimal=. fraction=5 exponentSeparator=E exponentInteger=1 percentSign=%",
            "0E0%",
            "currency=$ integer=15 decimal=. fraction=00 exponentSeparator=E exponentInteger=3",
        ]
    );
}

#[test]
fn dates_format_with_options_and_styles() {
    let got = run(r#"
        var d = new Date(Date.UTC(2026, 11, 8, 15, 4, 5));
        var utc = { timeZone: 'UTC' };
        out.push(new Intl.DateTimeFormat('en-US', utc).format(d));
        out.push(new Intl.DateTimeFormat('en-US', Object.assign({ dateStyle: 'medium' }, utc)).format(d));
        out.push(new Intl.DateTimeFormat('en-US', Object.assign({ dateStyle: 'full' }, utc)).format(d));
        out.push(new Intl.DateTimeFormat('en-US', Object.assign({ timeStyle: 'short' }, utc)).format(d));
        out.push(new Intl.DateTimeFormat('en-US', Object.assign({ month: 'long', day: 'numeric' }, utc)).format(d));
        out.push(new Intl.DateTimeFormat('en-US', Object.assign({ hour: '2-digit', minute: '2-digit', hour12: false }, utc)).format(d));
        out.push(new Intl.DateTimeFormat('en-US', Object.assign({ weekday: 'short', year: 'numeric', month: '2-digit', day: '2-digit' }, utc)).format(d));
        out.push(d.toLocaleDateString('en-US', utc));
        out.push(d.toLocaleTimeString('en-US', utc));
        out.push(d.toLocaleString('en-US', utc));
        var tz = new Intl.DateTimeFormat().resolvedOptions();
        out.push(typeof tz.timeZone + ':' + tz.locale + ':' + tz.calendar);
    "#);
    assert_eq!(
        got,
        [
            "12/8/2026",
            "Dec 8, 2026",
            "Tuesday, December 8, 2026",
            "3:04 PM",
            "December 8",
            "15:04",
            "Tue, 12/08/2026",
            "12/8/2026",
            "3:04:05 PM",
            "12/8/2026, 3:04:05 PM",
            "string:en-US:gregory"
        ]
    );
}

#[test]
fn plural_rules_pick_english_categories() {
    let got = run(r#"
        var p = new Intl.PluralRules('en-US');
        out.push([0, 1, 2, 1.5].map(n => p.select(n)).join(','));
        var o = new Intl.PluralRules('en-US', { type: 'ordinal' });
        out.push([1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101].map(n => o.select(n)).join(','));
    "#);
    assert_eq!(
        got,
        [
            "other,one,other,other",
            "one,two,few,other,other,other,other,one,two,few,one"
        ]
    );
}

#[test]
fn sorting_ignores_case_first_and_reads_numbers_when_asked() {
    let got = run(r#"
        out.push(['b', 'B', 'a', 'é', 'e', 'Z'].sort(new Intl.Collator('en').compare).join(''));
        out.push(['item10', 'item2', 'item1'].sort(new Intl.Collator('en', { numeric: true }).compare).join(','));
        out.push(new Intl.Collator('en', { sensitivity: 'base' }).compare('a', 'Á'));
        out.push('a'.localeCompare('B') + ',' + 'b'.localeCompare('a') + ',' + 'a'.localeCompare('a'));
    "#);
    assert_eq!(got, ["abBeéZ", "item1,item2,item10", "0", "-1,1,0"]);
}

#[test]
fn relative_time_and_lists() {
    let got = run(r#"
        var r = new Intl.RelativeTimeFormat('en');
        out.push(r.format(3, 'day') + '|' + r.format(-1, 'hours') + '|' + r.format(-2, 'month'));
        var a = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
        out.push(a.format(-1, 'day') + '|' + a.format(1, 'day') + '|' + a.format(0, 'day') + '|' + a.format(1, 'year'));
        var l = new Intl.ListFormat('en');
        out.push(l.format(['a', 'b', 'c']) + '|' + l.format(['a', 'b']) + '|' + l.format(['a']));
        out.push(new Intl.ListFormat('en', { type: 'disjunction' }).format(['x', 'y', 'z']));
    "#);
    assert_eq!(
        got,
        [
            "in 3 days|1 hour ago|2 months ago",
            "yesterday|tomorrow|today|next year",
            "a, b, and c|a and b|a",
            "x, y, or z"
        ]
    );
}

#[test]
fn locales_resolve_to_us_english() {
    let got = run(r#"
        out.push(Intl.getCanonicalLocales(['EN-us', 'fr']).join(','));
        out.push(Intl.NumberFormat.supportedLocalesOf(['fr-FR', 'en-GB']).join(','));
        out.push(new Intl.NumberFormat('de-DE').resolvedOptions().locale);
        out.push(new Intl.NumberFormat('de-DE').format(1234.5));
        out.push(typeof Intl.Segmenter + ',' + (Intl.NumberFormat() instanceof Intl.NumberFormat));
    "#);
    assert_eq!(
        got,
        ["en-US,fr", "en-GB", "en-US", "1,234.5", "undefined,true"]
    );
}
