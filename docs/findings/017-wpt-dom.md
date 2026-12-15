# F017: WPT's dom/nodes does not run yet — testharness.js stops on a missing `window.parent`

Date: 2026-12-16. Machine: TravelMate P214, Intel i5-1135G7, Debian 13, rustc 1.99.0, **release**
`meow-shell` built from `origin/staging` (a692271) with `scripts/wpt_dom.sh` and nothing else added.
WPT is the gitignored sparse clone `ref/wpt` pinned at 0f9391c with `html/syntax/parsing dom/nodes
resources`; its `dom/nodes` holds 235 `.html` pages. The harness is WPT's `resources/testharness.js`
(one file, no `</script>` in it, so it inlines), the reporter prints `WPT <status> <name>` per result
and `WPT DONE` at completion, and meow-js writes both to stderr as `meow-js console: log: WPT ...`.

## Command

    bash ~/orch/build-lock.sh bash -c 'cargo build -q --locked --release -p meow-shell &&
        WPT_DIR=/home/eulfen/meowrust/ref/wpt bash scripts/wpt_dom.sh'

`scripts/wpt_dom.sh` rewrites each page next to itself (hidden `.wpt-` copy, so its relative
`support/` scripts still resolve) with the harness inlined and the reporter installed, runs
`meow-shell --frames 3 <copy>` under one private headless weston (`compat_survey.sh`'s startup, a
fresh profile per file), and reads the `meow-js console:` lines. Per file it prints
`passed failed total` or why it did not run; it exits 0 whether tests pass or fail (measurement, not a
gate). `WPT_DIR`, `WPT_OUT`, `WPT_TIMEOUT` (20 s) and `WPT_FRAMES` (3) are overridable.

## Result

| | |
|---|---|
| pages in `dom/nodes` | 235 |
| run | 206 |
| skipped | 29 (23 `iframe`/`window.open`, 6 no harness tag; no `*-manual` pages) |
| reached `WPT DONE` | **0** |
| no DONE, no timeout | 160 |
| timed out (20 s) | 46 |
| crashed | 0 |
| JS-budget hits (2 s script / 5 s page) | 0 |
| assertions | **0 passed, 0 failed, 0 total** |

**The ten files with most failures: none.** No file reports a single assertion, so there is no failure
ranking to take yet; the table that will hold it is `$WPT_OUT/rows.tsv`.

## Does testharness.js run? No — one missing window property

The harness itself loads: a probe page with it inlined reports `typeof test` and
`typeof add_result_callback` as `function`. But every `test()` / `promise_test()` registration throws
and no result callback ever fires. 205 of the 206 pages end on the same line
(`meow-js: inline #N:?: Error: cannot read property 'parent' of undefined`; the 206th,
`MutationObserver-textContent.html`, writes nothing at all).

The throw is in `WindowTestEnvironment._forEach_windows` (`resources/testharness.js:148-160`), which
walks the window chain from `self`:

    while (w != w.parent) { w = w.parent; ... }

meow-js's window has `self` (it is an object and `self === window`) but no `parent`: `window.parent`,
`window.top` and `window.opener` are all `undefined`. So `w = w.parent` makes `w` undefined and the
loop's next condition throws. It happens inside `on_tests_ready`, before the first test registers, so
the reporter never prints. The 46 timeouts are the same throw — their stderr ends on it — with the
shell not reaching `rendered 3 frames` within 20 s.

That the harness is otherwise usable was measured with a probe page (outside the script, not
committed): the same inlined harness plus one `test()` with two asserts and one `promise_test()`,
with `window.parent = window; window.top = window;` ahead of it, prints

    WPT PASS trivial
    WPT PASS async trivial
    WPT DONE

and the same page without the shim throws the `parent` error. So the single blocking API is the
window's parent link.

## Next step (one)

Give the window object `parent` and `top` (both itself) and `opener` (`null`) where the rest of the
window is built, then rerun `scripts/wpt_dom.sh`: every harness page should reach `WPT DONE`, the
per-file table and the ten worst files appear, and the DOM members the reviewer's NOs were about
(`cloneNode`, `normalize`, `cssText`, `replaceChild`, `setAttribute('value')`) start to be measured.
No meow-js change is made here and the gate is not changed: this is the measurement that names the
blocker. Caveats for the rerun: `--frames 3` gives async tests only three frames, so some of them may
report `NOTRUN`/no DONE even once `parent` exists; pages needing a second browsing context (23 here)
are skipped by design.
