# F014: the slow pages spend their wall time fetching script tags one at a time — bbc.com's script phase 12.1 s → 6.4 s

Date: 2026-12-11. Machine: Intel i5-1135G7 (8 threads, 4.2 GHz), Iris Xe Graphics (TGL GT2, Vulkan), no
interactive session (a private headless weston), rustc 1.99.0 (b940084d7 2026-09-28). Tree:
`origin/staging` `cb93311`. Release build, load average 2.4–4.1 through the measurements. Network: this
laptop's own connection, unmeasured and visibly variable (see the wall table's last row).

Why: F013 measured 25 survey pages in the released shell and recorded three slow ones — `bbc.com/news`
13 365 ms, `seattle.craigslist.org` 7 230 ms, `wiki.archlinux.org` 4 742 ms — against a median of
1 823 ms. This finding says where that time goes and fixes the single biggest share of it.

## Where the time goes

`crates/meow-shell/examples/load_phases.rs` (new, in this tree) drives the same calls the window makes and
splits them: `meow_net::load_document` (the document's fetch), `HtmlDocument::from_html` with the page's
`MeowNetProvider` (parse plus every sub-resource the parser waits for), `meow_js::start` (every `<script>`
fetched, then run), and the first resolve. One run each, release:

| page | fetch ms | parse + subs ms | scripts ms | first resolve ms |
|---|---|---|---|---|
| bbc.com/news (pre-fix) | 221 | 41 | **12 125** (median of 3: 14 175, 12 125, 12 054) | 108 |
| craigslist.org (pre-fix) | 1 662 | 45 | 1 653 | 50 |
| arch-wiki (pre-fix) | 1 079 | 45 | 1 262 | 28 |

The same split in the shell itself (temporary `eprintln` timings on the startup path, removed before the
commit) put bbc's `build_page` at 7 866 of 8 225 ms of the whole run, and the script phase at 7 500 ms of
it: the load is one phase. Parse, style, layout and paint are not in the same order of magnitude — the
document parses in 41 ms and the first resolve is 108 ms (`phase_times`, no net provider, same session:
bbc 42 ms parse, 102 ms resolve, 97 ms of the resolve in Parley text construction).

## The cause: 50 script tags, fetched one after another

`bbc.com/news` carries **50 `<script src>` tags totalling 3.0 MB** (counted from the document; most of
them on `static.files.bbci.co.uk`, plus `cdn.tinypass.com` and others). `meow_js::collect` fetched every one of
them **synchronously, in document order, before any of them ran** — `fetch(base, src)` inside the loop that
builds the `Script` list — so the page spent 50 round-trips before its first line of JavaScript ran. Fetching the
same 50 files one request at a time took **14.2 s**, which is the phase measured above.

It is not execution: the page runs its scripts under a 5 s total budget (D77/S6), and two of bbc's chunks
end with `interrupted (script budget exceeded)` — so at most about 5 s of the 12–14 s could be execution,
and the rest is waiting for bytes.

## The fix (D87)

`crates/meow-js/src/lib.rs::collect` now fetches the external scripts **concurrently** — at most six at a
time, on threads scoped to the collection — and keeps their results in document order, so the scripts still
*run* in the document's order (which is what the order rule is about) and only the waiting overlaps.

Six at a time rather than all of them: the first version opened one connection per script, and with 50
simultaneous connections bbc's CDN stalled the set (one run of six took 14.5 s against a 5.5 s median, and
an independent 50-thread fetch stalled at 41 s). Bounded at six, six consecutive runs came in at 5.8–7.1 s.

Failing test first: `crates/meow-js/tests/script_fetch.rs` serves six scripts from a loopback server that
holds each request 300 ms and records how many were in flight at once. Before the fix it failed with
`the six scripts were fetched one at a time (max 1 in flight)` after 1.95 s; after it, it reports two or
more in flight and finishes in 0.43 s. It also pins execution order (`0;1;2;3;4;5;`).

## After

| page | scripts ms before | scripts ms after | shell wall before | shell wall after |
|---|---|---|---|---|
| bbc.com/news | 12 125 (median of 3) | **6 361** (median of 6: 6 881, 5 835, 6 571, 6 151, 6 154, 7 081) | 14 235 (and F013's 13 365) | **9 451** |
| craigslist.org | 1 653 | 1 230 | 2 758 | 4 913 |
| arch-wiki | 1 262 | 1 284 | 4 553 | 4 936 |
| example.com (control) | — | — | 658 (F013) | 1 707 |

bbc's script phase halves and its `--frames 2` run drops by about a third. The other two pages are
unchanged in substance and the table shows why the wall column is not the evidence: craigslist and
arch-wiki spend their time in the *document* fetch (1.6–4.8 s run to run), and this laptop's link moved
enough during the session that `example.com`, which has one page and no scripts, went from 658 ms to
1 707 ms. The phase numbers come from the same session and the same probe, and they are the ones the fix
moves.

What is left on bbc after the fix is mostly *execution*: ~1.5 s of script fetching at six at a time plus
the 5 s page budget being spent by turbopack. That is D77/S6's bound working as designed, not a bug; the
next lever there is the budget unit, which F013's finding 5 already proposed.

## Not covered

- No change to script execution, the 5 s page budget, or the DOM, style and paint path. This fixes the
  wait for bytes only.
- The burst cap is a constant (six); no per-host or global connection accounting, and no reuse of the
  connections a page's other sub-resources already opened (ureq's pool, one per agent, is shared).
- `collect` still fetches nothing for `<script type=module>` (skipped before and after) and does not
  respect `async`/`defer` (no such support exists yet, KNOWN_ISSUES).
- Wall-clock numbers on this laptop are noisy (see the control row); the survey's own run should be the
  one quoted when the next pass is compared.