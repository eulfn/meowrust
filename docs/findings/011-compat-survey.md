# F011: what 25 real pages do in meow-shell — 23 render two frames, 2 never load, and what the rest costs

Date: 2026-12-10. Machine: Intel i5-1135G7 (8 threads, 4.2 GHz), Iris Xe Graphics (TGL GT2, Vulkan), no
interactive session (a private headless weston), rustc 1.99.0 (b940084d7 2026-09-28), **release** build of
the tree at the time of the run (this branch changes no source: a script and this finding, and the merges that
landed around it do not touch the loader). Load average 10.63 when the run started, 7.66 when it ended — the
laptop was compiling other work during the earlier runs of this survey, so every wall time below is an upper
bound, not a benchmark; the same 25 pages under load 17 took 60.9 s instead of 46.4 s.

Command (the script is `scripts/compat_survey.sh`, which builds `meow-shell --release` itself unless told
`--no-build`, starts one private `weston --backend=headless --renderer=gl` and runs one page at a time):

    scripts/compat_survey.sh --no-build --out /tmp/compat-survey

Each site is one `meow-shell --frames 2 <url>` under a 45 s timeout. `wall ms` is that whole run — process
start, fetch, parse, style, layout and two paints — which is an upper bound on the time to the first frame:
the shell prints no per-frame timing, and the run ends as soon as the second frame is drawn, so late
sub-resources are not necessarily in it. `js errors` counts the `meow-js: …` lines (errors the page's own
scripts hit), `sub-res errors` the `meow-net: dropped …` lines (a resource the provider refused), `console`
the page's `console.*` output. No screenshots: the headless path has no trigger for one (the screenshot key
is a key press, D57), so nothing here says what a page *looks* like — see "What this does not say".

## Result

| site | url | result | frames | wall ms | js errors | sub-res errors | console | note |
|---|---|---|---|---|---|---|---|---|
| example-com | https://example.com/ | ok | 2/2 | 1080 | 1 | 0 | 0 |  |
| wikipedia-article | https://en.wikipedia.org/wiki/Rust_(programming_language) | ok | 2/2 | 1708 | 1 | 0 | 0 |  |
| info-cern | https://info.cern.ch/ | error | 0/2 | 802 | 0 | 0 | 0 | certificate expired |
| gnu | https://www.gnu.org/ | ok | 2/2 | 1383 | 0 | 0 | 0 |  |
| debian | https://www.debian.org/ | ok | 2/2 | 1279 | 0 | 0 | 0 |  |
| cnn-lite | https://lite.cnn.com/ | ok | 2/2 | 622 | 1 | 0 | 0 |  |
| npr-text | https://text.npr.org/ | error | 0/2 | 302 | 0 | 0 | 0 | HTTP 403 |
| hacker-news | https://news.ycombinator.com/ | ok | 2/2 | 1812 | 1 | 0 | 0 |  |
| lobsters | https://lobste.rs/ | ok | 2/2 | 1225 | 0 | 0 | 0 |  |
| old-reddit | https://old.reddit.com/ | ok | 2/2 | 1231 | 1 | 0 | 0 |  |
| duckduckgo-html | https://html.duckduckgo.com/html/?q=rust+programming | ok | 2/2 | 1300 | 0 | 0 | 0 |  |
| rust-lang | https://www.rust-lang.org/ | ok | 2/2 | 1250 | 0 | 0 | 0 |  |
| docs-rs | https://docs.rs/ureq/latest/ureq/ | ok | 2/2 | 1185 | 4 | 0 | 0 |  |
| crates-io | https://crates.io/crates/ureq | ok | 2/2 | 725 | 1 | 0 | 0 |  |
| github-readme | https://github.com/rust-lang/rust/blob/master/README.md | ok | 2/2 | 1502 | 0 | 0 | 0 |  |
| arch-wiki | https://wiki.archlinux.org/title/Main_page | ok | 2/2 | 2995 | 1 | 0 | 0 |  |
| man7-grep | https://man7.org/linux/man-pages/man1/grep.1.html | ok | 2/2 | 1379 | 2 | 0 | 0 |  |
| mozilla | https://www.mozilla.org/ | ok | 2/2 | 1145 | 10 | 0 | 0 |  |
| w3c | https://www.w3.org/ | ok | 2/2 | 599 | 0 | 0 | 0 |  |
| craigslist | https://seattle.craigslist.org/ | ok | 2/2 | 6042 | 0 | 0 | 0 |  |
| kernel-org | https://www.kernel.org/ | ok | 2/2 | 480 | 0 | 0 | 0 |  |
| lwn | https://lwn.net/ | ok | 2/2 | 1300 | 0 | 0 | 1 |  |
| plain-css | https://motherfuckingwebsite.com/ | ok | 2/2 | 2419 | 1 | 0 | 0 |  |
| rust-blog | https://blog.rust-lang.org/ | ok | 2/2 | 1744 | 1 | 0 | 0 |  |
| bbc-news | https://www.bbc.com/news | ok | 2/2 | 9979 | 9 | 1 | 0 | font URL doubled |

23 of 25 pages loaded and drew both frames. Wall time over the 23 that rendered: min 480 ms
(`kernel.org`), median 1300 ms, p90 2419 ms, mean 1930 ms, worst 9979 ms (`bbc.com/news`). 13 of the 25 pages
logged JavaScript errors — 34 in total, the same 34 in all four runs of this survey — while still drawing
their frames, which is the bulk of the work below: a page that paints is not a page that works.

## The five failure causes, each a proposed task

Ordered by what to fix first: the crash, then the two causes that lose a whole page, then the two that
break scripts on the pages that do render.

**1. The shell aborted at exit while a fetch thread was still doing TLS.** In the first run of the survey
(the same 25 pages, before the script's crash detection was fixed to see it) `https://www.gnu.org/` printed
its `rendered 2 frames` line and then died with SIGABRT, exit 134, core dumped:

    #3 tree_jitter_drbg_derive_seed            (meow-shell + 0xfa4772)
    #4 aws_lc_0_47_0_tree_jitter_initialize
    #5 aws_lc_0_47_0_get_entropy_source
    #6 rand_bytes_impl.part.0
    #7 aws_lc_0_47_0_RAND_bytes
    #8 aws_lc_rs::rand::fill
    #9 rustls::client::hs::ClientHelloInput::new
    #10 rustls::client::client_conn::…::for_client        (a worker thread)

while the main thread was in `__run_exit_handlers` → `_dl_fini` → `libEGL`'s finaliser. So the process was
torn down while a sub-resource fetch still held a rustls handshake in progress, and aws-lc-rs aborted
installing its entropy source during that teardown. It happened once in 100 page runs (four surveys of 25;
`gnu.org` itself ran seven times, crashing once) — rare, but it is a crash a user would see as a lost session,
and it is a *signal*, not a Rust panic: D54's crash report never sees it (the core dump is what caught it
here, `coredumpctl info`).
*Task:* stop exiting under live fetch threads. `--frames N` removes the view and calls `exit` while the
provider's threads (and `meow-js`'s fetch threads, D47) may still be running: cancel/join them first, or
give the exit path a bounded wait for in-flight requests. Prove it with a loop that runs one page 50 times
and fails on any exit code ≥ 128.

**2. A certificate error is fatal, with no way through.** `https://info.cern.ch/` — the first web page in
existence — failed with

    meow-shell: failed to fetch https://info.cern.ch/: io: invalid peer certificate: certificate expired:
    verification time 1796898380 (UNIX), but certificate is not valid after 1795564799 (1332099 seconds ago)

The diagnosis is right and the host really is expired, but no browser loses the page like this: it shows an
interstitial with the reason and a "continue anyway" that the user can take. *Task:* a certificate-error page
in `meow-nav`'s one-renderer style (D44) — host, expiry, the exact reason, "Go back", and "Continue anyway" —
with a per-origin in-memory exception that `meow-net` honours for that session only.

**3. A 4xx/5xx response's body is thrown away.** `https://text.npr.org/` answered **403** and the shell
stopped there (`meow-shell: HTTP status 403 for https://text.npr.org/`). The 403 is not our fault — `curl`
gets it too, with a plain Chrome user agent as well as ours — but a browser renders the server's own 403
page, which is an HTML document like any other. R4 is written for the target that "cannot be read" (it names
a missing file, a DNS failure and a non-2xx status together), which was about an unreadable target, not about
a server that answered with something. *Task:* let a 4xx/5xx body become the page (the status stays visible
in the title and in the diagnostics), while keeping today's error for a transport failure and for a body that
is not HTML — a small change in the document path's status handling, not in `Raw::success`'s contract for
`load`/`fetch`.

**4. The JavaScript prelude has no `self` and no `navigator`.** 10 of the 34 errors are `self is not
defined` (8, on `bbc.com`'s Next.js runtime and `mozilla.org`) and `navigator is not defined` (2); another
four are reads of what `navigator` would have given (`cannot read property 'userAgent' of undefined` on
`emp.bbci.co.uk`, and the `'match' of undefined` inline error on wikipedia, arch-wiki and cnn-lite is the
same `navigator.userAgent.match(...)` idiom). These are the two globals every bundler feature-detects on its
first line, so a missing one turns the whole bundle into one error and the page into a static picture.
*Task:* give the prelude a browser's own shape — `self` as an alias of the global object, and a `navigator`
with `userAgent` (the same string `meow-net` sends, D56), `appName`, `appVersion`, `platform`, `language`,
`languages`, `onLine`, `cookieEnabled`, `doNotTrack` — then re-run this survey and expect the count to fall.

**5. "not a function" — 10 errors on 6 sites — and no element constructors.** The largest single class is a
call into something our bindings leave as an object or leave out: `not a function` (10, on example.com,
mozilla where 2 of them, hacker-news, rust-blog, docs-rs, man7 through statcounter, bbc through
tinypass). Two more are `HTMLElement is not defined` and `HTMLLinkElement is not defined` — an `instanceof`
feature check that a browser answers with the interface objects. *Task:* first make the survey say *what* is
missing: the bindings are the prelude in `crates/meow-js/src/prelude.js` plus the Rust-backed objects behind
it, and nothing today records which member was asked for — the prelude already wraps one object in a `Proxy`
(`style`), so the pattern to copy is there. Wrap the objects a script sees with a `Proxy` that, in debug
builds only, logs `meow-js: missing <interface>.<member>` on a read it does not know, run the 25 pages, and
then implement the list it prints and expose the DOM interfaces (`HTMLElement`, `HTMLLinkElement`,
`HTMLScriptElement`, …) as subclasses of the `Element` class the prelude already has.

## Also seen, not in the five

- **A sub-resource URL is doubled on `bbc.com/news`**: `meow-net: dropped
  https://www.bbc.com/https://static.files.bbci.co.uk/bbcdotcom/web/…/Freight_Disp_Light.woff2: HTTP status
  404` — an absolute `@font-face` URL arrives at the provider with the document base prefixed as text, so
  BBC's display font is dropped and the page falls back to a system face. `Url::join` cannot produce that
  (it returns an absolute URL unchanged), so something joins by concatenation; the mechanism is **not
  verified**. *Task:* reproduce with that one font and follow the URL from stylo's `url()` to the provider's
  `Request`; it is one resource on one page, but a wrong URL is a class of bug, not an accident.
- **A sub-resource can fail for no reason of ours**: in one run, `man7.org`'s own `style.css` came back
  `io: Peer disconnected` and the page rendered without it; the next run had it. The survey records the
  dropped resource; it does not retry one, so a single run understates what a page gets. *Task (same one):*
  retry a dropped sub-resource once before believing it.
- **Console output**: one line, `lwn.net`'s. Nothing to do.
- **`example.com` loads `/s.js`** and it fails there, which is a hint about the JavaScript surface rather
  than about example.com.

## What this does not say

- **Nothing about what the pages look like.** The headless path takes no screenshot (Ctrl+Shift+S is a key
  press, D57), so "renders" here means two frames were drawn, not that the layout is right. *Task:* a
  `--screenshot <path>` flag on `meow-shell` — the offscreen render exists (D57), it only needs a trigger
  that is not a keyboard — then a second survey that keeps a picture per site.
- **Sub-resources may be missing from a run**: the run ends after the second frame, and a page's CSS and
  images arrive later — a page that looks right in a real window could be unstyled here, or the reverse.
  *Task (same one):* `--frames` could instead wait for "no pending resources", which is what a survey wants.
- **One machine, one network, one day.** The load average was 10.63 at the start of the run and 7.66 at the
  end, and the same 25 pages took 60.9 s under load 17 against 46.4 s here; that is worth more than any of the
  millisecond differences above, and a repeat will not reproduce them — two runs, minutes apart and with no
  code change between them, moved the median over all 25 pages from 1773 ms to 1279 ms. Three rows —
  `info.cern.ch`, `text.npr.org`, and the first run's `gnu.org` — show what the network and those servers did,
  not only what this tree does.
- **25 pages is not the web.** They were chosen as mostly-static pages a browser should manage; a survey of
  pages that need scripts to show anything would measure the JavaScript engine, not the loader.
Date: 2026-12-10.