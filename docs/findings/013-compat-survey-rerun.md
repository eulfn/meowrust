# F013: the same 25 pages after F011's five fixes — 24 of 25 render, 14 JavaScript errors remain, and the certificate page cannot be reached from the command line

Date: 2026-12-11. Machine: Intel i5-1135G7 (8 threads, 4.2 GHz), Iris Xe Graphics (TGL GT2, Vulkan), no
interactive session (a private headless weston), rustc 1.99.0 (b940084d7 2026-09-28). Tree: `origin/staging`
`9935f9d` (F011's five fixes are D63, D69, D77, D80 and D81; `9935f9d` also carries D82 and D83, which
touch the HTTP cache and JS storage but not the loader). Release build `target/release/meow-shell` from
that tree; load average 5.64 when the run started, 2.55 when it ended.

Commands — the same script and the same 25 pages as F011, plus one diagnostic pass:

    scripts/compat_survey.sh --no-build --out /tmp/cs3-rel
    MEOW_JS_TRACE_MISSING=1 MEOW_SHELL_BIN=target/debug/meow-shell \
      scripts/compat_survey.sh --no-build --out /tmp/cs3-dbg

The second command exists because F011's fifth cause asks for the missing member's *name*, and D80's
read-watch is compiled into debug builds only (`cfg!(debug_assertions) && MEOW_JS_TRACE_MISSING`,
`crates/meow-js/src/lib.rs:993`). The script already honours `MEOW_SHELL_BIN`, so no script change was
needed for it. Its `js errors` column counts `meow-js: missing …` lines as well, so the debug pass is
quoted by its distinct error lines rather than by that column.

A run of the release pass on `463c8d4` (the tree before the storage and cache merges, minutes earlier)
gave the same shape: 24 of 25 rendered, 14 JavaScript errors over 7 pages, the same 14 lines.

## Result (release build)

| site | url | result | frames | wall ms | js errors | sub-res errors | console | note |
|---|---|---|---|---|---|---|---|---|
| example-com | https://example.com/ | ok | 2/2 | 658 | 1 | 0 | 0 |  |
| wikipedia-article | https://en.wikipedia.org/wiki/Rust_(programming_language) | ok | 2/2 | 1590 | 0 | 0 | 0 |  |
| info-cern | https://info.cern.ch/ | error | 0/2 | 406 | 0 | 0 | 0 | failed to fetch https://info.cern.ch/: io: invalid peer certificate: certificate expired: verification time 1796923340 ( |
| gnu | https://www.gnu.org/ | ok | 2/2 | 3541 | 0 | 0 | 0 | exiting with 4 requests still in flight |
| debian | https://www.debian.org/ | ok | 2/2 | 3338 | 0 | 0 | 0 | exiting with 2 requests still in flight |
| cnn-lite | https://lite.cnn.com/ | ok | 2/2 | 673 | 0 | 0 | 0 |  |
| npr-text | https://text.npr.org/ | ok | 2/2 | 608 | 0 | 0 | 0 | HTTP status 403 for https://text.npr.org/, showing the response body |
| hacker-news | https://news.ycombinator.com/ | ok | 2/2 | 1774 | 0 | 0 | 0 |  |
| lobsters | https://lobste.rs/ | ok | 2/2 | 2709 | 0 | 0 | 0 |  |
| old-reddit | https://old.reddit.com/ | ok | 2/2 | 1731 | 1 | 0 | 0 |  |
| duckduckgo-html | https://html.duckduckgo.com/html/?q=rust+programming | ok | 2/2 | 1165 | 0 | 0 | 0 |  |
| rust-lang | https://www.rust-lang.org/ | ok | 2/2 | 4054 | 0 | 0 | 0 |  |
| docs-rs | https://docs.rs/ureq/latest/ureq/ | ok | 2/2 | 1872 | 2 | 0 | 0 |  |
| crates-io | https://crates.io/crates/ureq | ok | 2/2 | 3350 | 0 | 0 | 0 | exiting with 5 requests still in flight |
| github-readme | https://github.com/rust-lang/rust/blob/master/README.md | ok | 2/2 | 2616 | 0 | 0 | 0 |  |
| arch-wiki | https://wiki.archlinux.org/title/Main_page | ok | 2/2 | 4742 | 0 | 0 | 0 |  |
| man7-grep | https://man7.org/linux/man-pages/man1/grep.1.html | ok | 2/2 | 1742 | 1 | 0 | 0 |  |
| mozilla | https://www.mozilla.org/ | ok | 2/2 | 1506 | 5 | 0 | 0 |  |
| w3c | https://www.w3.org/ | ok | 2/2 | 1675 | 0 | 0 | 0 |  |
| craigslist | https://seattle.craigslist.org/ | ok | 2/2 | 7230 | 0 | 0 | 0 |  |
| kernel-org | https://www.kernel.org/ | ok | 2/2 | 885 | 0 | 0 | 0 |  |
| lwn | https://lwn.net/ | ok | 2/2 | 2271 | 0 | 0 | 0 |  |
| plain-css | https://motherfuckingwebsite.com/ | ok | 2/2 | 1133 | 0 | 0 | 0 |  |
| rust-blog | https://blog.rust-lang.org/ | ok | 2/2 | 2509 | 1 | 0 | 0 |  |
| bbc-news | https://www.bbc.com/news | ok | 2/2 | 13365 | 3 | 1 | 0 |  |

Debug build with the read-watch: 24 of 25 rendered, the only failure `info.cern.ch` (the same certificate
error), 0 crashes and 0 timeouts. Its error lines are the same 14 below; its one named missing member is
`HTMLElement.prepend`.

The 14 JavaScript errors, as the pages reported them:

    /s.js:1: Error: not a function                                            (example.com)
    inline #10:2: Error: customElements is not defined                        (example.com)
    /-/rustdoc.static/storage-41dd4d93.js:1: Error: not a function            (docs.rs)
    /-/rustdoc.static/main-419f3a3f.js:1: Error: cannot read property 'endsWith' of undefined  (docs.rs)
    https://www.statcounter.com/counter/counter.js:5: Error: cannot read property 'record_pageview' of undefined  (man7.org)
    https://www.mozilla.org/media/js/sentry.d1770d77b071.js:1: Error: URLSearchParams is not defined
    https://www.mozilla.org/media/js/newsletter.116bb838e3d3.js:1: Error: not a function
    https://www.mozilla.org/media/js/m24-animation.ff54678f00e8.js:1: Error: cannot read property 'allowsMotion' of undefined
    https://www.mozilla.org/media/js/lib.2cbb43db3517.js:2: Error: invalid tag name
    https://www.mozilla.org/media/js/consent-banner.20ae7deac179.js:1: Error: cannot read property 'replace' of undefined
    .../chunks/turbopack-08w85369x_16v.js:?: Error: interrupted (script budget exceeded)  (bbc.com)
    .../chunks/turbopack-06kbf.nwrz5qd.js:?: Error: interrupted (script budget exceeded)   (bbc.com)
    https://cdn.tinypass.com/api/tinypass.min.js:1: Error: Load full version of piano SDK      (bbc.com)
    https://blog.rust-lang.org/scripts/theme-switch.js:62: Error: not a function

## Before and after

| measure | F011 (2026-12-10) | this run (2026-12-11) |
|---|---|---|
| pages that rendered both frames | 23 of 25 | 24 of 25 |
| pages that lost the whole page | 2 (`info.cern.ch` certificate, `text.npr.org` 403) | 1 (`info.cern.ch`, and see the first task: the page exists, this path cannot reach it) |
| crashes (SIGABRT/SIGSEGV) | 1 in the day's earlier runs (gnu.org) | 0 in 50 page runs (25 release + 25 debug) |
| JavaScript errors, total | 34 | 14 |
| pages logging one | 13 | 7 |
| sub-resource errors | 1 | 1 (the same doubled font URL on `bbc.com`) |
| console lines | 1 | 0 |
| wall ms over the pages that rendered | min 480, median 1300, p90 2419, mean 1930, max 9979 | min 608, median 1823, p90 4054, mean 2781, max 13365 |

The wall-time row is not a comparison. F011 measured the same 25 pages twice, minutes apart and with no
code change, and the median over all 25 moved from 1773 ms to 1279 ms; today's start load (5.64) was also
lower than F011's (10.63), the opposite of what a slowdown would need. Nobody should read these as a
benchmark — F011 said the same, and this run confirms it.

## What each of F011's five fixes did

1. **The abort at exit while a fetch thread was in TLS (D69).** Not seen: 0 crashes in 50 page runs. Three
   runs print `meow-shell: exiting with N requests still in flight` (`gnu` 4, `debian` 2, `crates-io` 5)
   and exit 0 — the bounded wait reporting what it did instead of dying inside aws-lc-rs. That line also
   dates the end of those runs: they finish with sub-resource work pending.
2. **A certificate error is fatal (D81).** The interstitial exists and this survey still cannot see it:
   `info.cern.ch` is `error 0/2` with the raw `failed to fetch …: io: invalid peer certificate:
   certificate expired` line. The reason is the path, not the page — see the first task.
3. **A 4xx/5xx body is thrown away (D63).** Fixed and visible: `text.npr.org` renders both frames with
   `HTTP status 403 for https://text.npr.org/, showing the response body`, and the server's own page is
   what is drawn.
4. **No `self` and no `navigator` (D77).** Fixed: none of the 34 errors' `self is not defined`,
   `navigator is not defined`, `cannot read property 'userAgent' of undefined` or `'match' of undefined`
   lines remain. The count fell from 34 to 14, and the pages that carried those idioms (wikipedia,
   arch-wiki, cnn-lite, bbc's runtime) are clean of them.
5. **"not a function" and no element constructors (D80).** Half done. The interfaces are in and nothing
   logs `HTMLElement is not defined` any more, but the read-watch named exactly one member in the debug
   pass — `HTMLElement.prepend`, on `example.com` — while 6 of the 14 remaining errors are still a member
   that came back `undefined`. The watch wraps elements and `document` and nothing else
   (`crates/meow-js/src/prelude.js:274`), and it reports only a property that is absent
   (`!(prop in t)`), so a missing *global*, or a member present with the value `undefined`, is silent.
   That is where the next two causes live.

## The remaining top failures, each a proposed task

**1. The certificate page is unreachable from every command-line run — the survey's own path.**
`crates/meow-shell/src/main.rs:126-131` loads the target itself before any window exists:
`meow_net::load_document(&target)` and, on any error, `eprintln!` and `exit(1)` (R29's "an unreadable
target is an error naming it, and no window is ever opened"). D81's interstitial lives in `error_page`,
which a *navigation* reaches (`crates/meow-shell/src/nav.rs:399-408`, through `From<meow_net::NetError>` at
`crates/meow-nav/src/lib.rs:312`). So `crates/meow-shell/tests/certificate.rs` proves the navigator's path
and passes, while the binary takes a different one: the page is real, and no run that names a target on the
command line can see it — which is how a user starts the browser. *Task:* in `main.rs`, when the first load
fails with `meow_net::certificate_failure`, open the window on the page `meow_nav::error_page` builds for
`LoadError::Certificate` (the alternative is routing the first load through the navigator), keeping R29's
rule for what it is about — a missing file, a DNS failure, a non-HTML body. *Check:* this survey;
`info-cern` must render 2 frames and still print the reason.

**2. Two platform globals are missing, and each one kills a whole bundle.** `customElements is not
defined` (`example.com`'s inline `#10:2`) and `URLSearchParams is not defined` (`mozilla.org`'s
`sentry.d1770d77b071.js`). Same shape as `self`/`navigator`: a feature check on the first line of a
bundle, so the error is the whole script. 2 of 14. *Task:* add both to the prelude — `URLSearchParams` is
a small class, `customElements` needs `define`/`get`/`whenDefined` over a registry that stores what a page
registers — and let the diagnostic see a missing *global* as well as a missing member, which the
element-and-`document` watch cannot.

**3. A member read that returns `undefined` where a browser returns a function or a value.** 6 of 14:
`not a function` on `example.com`'s `/s.js`, `docs-rs`'s `storage-41dd4d93.js` and `blog.rust-lang.org`'s
`theme-switch.js:62`; `cannot read property 'endsWith' of undefined` (`docs-rs`'s `main-419f3a3f.js`),
`'record_pageview' of undefined` (`statcounter` on `man7.org`), `'allowsMotion' of undefined` and
`'replace' of undefined` (`mozilla.org`'s animation and consent bundles). Only `HTMLElement.prepend` was
named. *Task:* implement `prepend`; then widen the watch past elements and `document` — to the globals
(`navigator` and `window` are plain objects at `crates/meow-js/src/prelude.js:410` and `:308`) and to a
property that is present but `undefined` — and run the 25 pages again to get names instead of symptoms.

**4. `invalid tag name` — our own message, on a page a browser renders.** `mozilla.org`'s
`lib.2cbb43db3517.js:2` fails with `invalid tag name`; that string is ours, so `createElement` (or the
markup path behind it) refuses a name Chrome and Firefox accept. 1 of 14. *Task:* reproduce with that
bundle, print the refused name in the error (one `format!`), and accept what a browser accepts — the HTML
spec's valid-custom-element-name shape, at least.

**5. The script budget interrupts real bundles.** `bbc.com`'s two turbopack chunks end with
`interrupted (script budget exceeded)` (D66's page budget), and they are the two halves of the heaviest
page in the survey (a Next.js app with multi-megabyte chunks). The budget is deliberate — a page must not
hang the window — but here the page's own hydration never finishes. 2 of 14. *Task:* decide the budget's
unit (per script, per task, per frame) with `bbc.com/news` as the case that has to get through, and let a
large bundle yield between tasks instead of being cut off mid-chunk.

**6. Still open from F011, still visible today.**
- The doubled font URL on `bbc.com`: `meow-net: dropped https://www.bbc.com/https://static.files.bbci.co.uk/…/Freight_Disp_Light.woff2: HTTP status 404`
  — one absolute `@font-face` URL with the document base prefixed as text. The mechanism is still
  unverified; that URL is the reproduction.
- No screenshot: the headless path still has no trigger (`--screenshot <path>`), so "renders" still means
  two frames were drawn, not that the page looks right.
- `--frames` still ends after the second frame instead of waiting for no pending resource; three pages
  ended with requests in flight, so their CSS, images or scripts may be missing from what was drawn.

## Also seen, not failures

- `bbc.com` logged one console line of its own in the earlier pass (`error: NGAS load timeout`) and none
  here, and `tinypass.min.js` raised `Load full version of piano SDK` — both are the pages deciding
  something about themselves.
- `statcounter`, `tinypass` and `sentry` are third-party scripts a page pulls in; their failures are the
  page's dependencies, not its own code, but a browser runs them, which is why they are in the list.

## What this does not say

- **Nothing about what the pages look like.** Two frames drawn is not a layout; there is still no
  screenshot trigger on the headless path.
- **Nothing comparable about speed.** The before/after milliseconds are in the table only because F011
  published them; the load averages differ (10.63 against 5.64 at start) and F011's own repeat runs moved
  500 ms of median with no code change.
- **One machine, one network, one day**, and 25 mostly-static pages — the same limits F011 lists.
Date: 2026-12-11.