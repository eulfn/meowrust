# F001: fetch crate and parse stack — versions, dates, licences, recommendation

Source: T2 Researcher result, copied by the Orchestrator on 2026-12-09 from
`.team/out/02-researcher-fetch-crate.md` (verbatim FINDINGS; the result file also carries the role's
STATUS/OPEN QUESTIONS/REQUIREMENT CANDIDATES/NOT VERIFIED sections). Accepted as-is: ureq for fetching,
html5ever + markup5ever_rcdom for parsing.

**Recommendation: ureq 3.6.0.** Blocking, no async runtime, ~38 crates against reqwest's ~137, and it already
reports 4xx/5xx as `Err` plus DNS/transport failures as `Err`, which is exactly what R4 needs.

| crate | version | released (crates.io `created_at`) | license | MSRV (`rust-version`) |
|---|---|---|---|---|
| ureq | 3.6.0 | 2026-12-05 | MIT OR Apache-2.0 | 1.85 |
| reqwest | 0.13.5 | 2026-09-08 | MIT OR Apache-2.0 | 1.85.0 |
| html5ever | 0.40.1 | 2026-09-14 | MIT OR Apache-2.0 | 1.85 |
| markup5ever_rcdom | 0.40.1+unofficial | 2026-11-05 | MIT OR Apache-2.0 | 1.85 |

Release dates: `curl -sS -A 'cargo 1.99.0' 'https://crates.io/api/v1/crates/<name>/versions?per_page=1'` ->
`created_at`. Versions and licences: `cargo info`. Rung of evidence: crates.io release history (ureq publishes
no GitHub releases; `https://api.github.com/repos/algesten/ureq/releases` returns `[]`, it only tags).

## Why ureq, each with evidence
- Blocking, no async runtime. `cargo info ureq` shows no tokio. `cargo info reqwest`: default =
  `[default-tls, charset, http2, system-proxy]` and `blocking` pulls `tokio/sync` plus
  futures-channel/futures-util; blocking reqwest still runs a tokio runtime internally.
- Weight: built both in a scratch crate (edition 2024, rustc 1.99.0), counted with
  `cargo tree -p <crate> -e normal,build --prefix none | sort -u | wc -l`: **ureq default = 38 crates,
  reqwest with `blocking` = 137.** With M1 adding stylo/taffy/parley/vello, ~100 fewer crates per build is
  worth having.
- Default features: `default = [rustls, gzip]`; `rustls = [rustls-no-provider, _aws-lc-rs,
  rustls-webpki-roots]`. Default TLS is **rustls 0.23.48 with the aws-lc-rs 1.19.0 provider**
  (`aws-lc-sys 0.47.0`, a C dependency needing cmake+gcc — both present here, and it compiled) and Mozilla
  roots via webpki-roots 1.0.12; gzip via flate2.
- Status/redirect semantics, verified against a local python server: ureq on 404 -> `Err http status: 404`
  (`ConfigBuilder::http_status_as_error`, "Defaults to true"); DNS failure -> `Err io: failed to lookup
  address information`, no panic; 302 -> followed (`max_redirects` defaults to 10). reqwest on 404 -> `Ok`
  (status 404), so a later edit can silently drop the `error_for_status()` call R4 depends on. This is the
  decisive point.
- What would change the answer: needing async, HTTP/2 or pooled concurrent fetch (then reqwest); not wanting
  the aws-lc-rs C build (ureq can drop it via `--no-default-features --features
  rustls-no-provider,rustls-webpki-roots,gzip` with a pure-Rust provider); a regression in 3.6.0, which is
  four days old with no patch release yet — the settled fallback is **3.5.2 (2026-11-12)**.
- Third candidates checked: `minreq` 3.0.0 (2026-06-15, ISC, MSRV 1.63) and `attohttpc` 0.32.0
  (2026-11-05, MPL-2.0) — lighter, but no reason to prefer them here.

## Parse stack confirmed
- `html5ever` 0.40.1, MIT OR Apache-2.0, MSRV 1.85, released 2026-09-14. Re-exports `parse_document`,
  `parse_fragment`, `ParseOpts`, `Parser`, `serialize`.
- `markup5ever_rcdom` 0.40.1+unofficial, MIT OR Apache-2.0, MSRV 1.85, released 2026-11-05. The
  `+unofficial` is semver build metadata: `markup5ever_rcdom = "0.40.1"` resolves to `0.40.1+unofficial`.
- Why it calls itself unsupported, verbatim from its docs.rs page: "not intended to be a production-quality
  DOM implementation ... don't build a web browser using it. :)". Fine for an M0 tree dump; M2 gives the DOM
  a real owner (DECISIONS.md D5 already says this).
- Tree sinks that matter for M1: `blitz-dom` / `blitz-html` 0.3.0-beta.6 (MIT OR Apache-2.0, **MSRV 1.91.0**
  — higher than this machine's 1.99.0? no: 1.91 < 1.99, so it is satisfied, but check under M1's toolchain),
  `scraper` 0.29.0, `kuchiki` 0.8.1, and html5ever's own `TreeSink` if we implement our own DOM.

## API, quoted from docs.rs
```
// ureq 3.6.0
let body: String = ureq::get("http://example.com").call()?.body_mut().read_to_string()?;
// bytes: resp.into_body().read_to_vec()? -> Vec<u8>;  resp.status() -> http::StatusCode
```
```
// html5ever 0.40.1
pub fn parse_document<Sink>(sink: Sink, opts: ParseOpts) -> Parser<Sink> where Sink: TreeSink
let dom = html5ever::parse_document(RcDom::default(), Default::default())
    .from_utf8()
    .read_from(&mut &bytes[..])?;
```
- `RcDom { document: Handle, errors: RefCell<Vec<Cow<'static, str>>>, quirks_mode: Cell<QuirksMode> }`;
  `Node { parent: Cell<Option<WeakHandle>>, children: RefCell<Vec<Handle>>, data: NodeData }`;
  `Handle = Rc<Node>`; attributes via `Element { attrs: RefCell<Vec<Attribute>>, .. }` and `attrs.borrow()`.

## The Orchestrator's probe (docs/findings/000-environment.md) — confirmed, no corrections
Both compile traps were reproduced (`name.local.as_ref() == "title"` -> `error[E0283]`; `dom.errors` is a
`RefCell`, so `dom.errors.borrow().len()`).

## rustc 1.99.0 / edition 2024
All four crates built in one edition-2024 scratch crate: `cargo build` exit 0, no warnings; every declared
MSRV (1.85 / 1.85.0) is below 1.99.0. The gate runs clippy over workspace members only, so dependency lints
cannot fail the gate.

## Not verified (from the result file)
The `--no-default-features` ureq build and its dependency count; reqwest against a real TLS host in T2's
session (the Orchestrator's probe did reach `https://example.com/`, 200, 577 bytes); minreq/attohttpc beyond
version, licence and date; whether an `=0.40.1` pin still matches `0.40.1+unofficial` (stated from semver
rules, not from a manifest that used `=`, so M0 pins `0.40.1` without `=`).