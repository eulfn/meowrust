# Architecture

M0 is deliberately small: two crates, one direction of data flow. The point is that the workflow around them
holds up; M1 (docs/MILESTONES.md) chooses the real engine stack.

## Components

`crates/meow-net` — getting bytes. Knows nothing about HTML and never writes to stdout.
- `load(target) -> Result<Loaded, NetError>`: a target starting with `http://` or `https://` (any case) is fetched
  (redirects followed), anything else is read from disk. `Loaded` carries the bytes and, for a response, the
  `charset` label of its `Content-Type` header (R22).
- `fetch(url) -> Result<Vec<u8>, NetError>`: `ureq` (blocking, no async runtime).
- `read_file(path) -> Result<Vec<u8>, NetError>`: `std::fs::read`, error names the path.
- `NetError` is one enum with a message for every failure the CLI has to print.

`crates/meow-cli` — the `meow` binary.
- Hand-rolled argv parsing: `dump <target>`; anything else prints usage to stderr and exits 2.
- Calls `meow_net::load`, then `html5ever::parse_document(RcDom::default(), Default::default())` with
  `markup5ever_rcdom` as the tree sink.
- Prints the tree (document order, one node per line, two spaces per depth; the document node is depth 0 and
  is not printed, so `<!doctype>` and `<html>` sit at one indent level) and the `<title>` text.
- Exit codes: 0 success, 1 the target could not be read/parsed into a document, 2 usage error.

## Flow

    argv -> meow-cli -> meow-net::load -> bytes -> html5ever (RcDom) -> walk | title -> stdout
                                          \-> NetError -> stderr + exit 1

## Files

    Cargo.toml              workspace, members = ["crates/*"], workspace dependencies pinned here
    crates/meow-net/        src/lib.rs, src/error.rs (+ tests)
    crates/meow-cli/        src/lib.rs, src/main.rs (+ tests)
    scripts/gate.sh         the definition of done (fmt, clippy, test, optional bench)
    scripts/bench.sh        wall time and peak RSS per stage
    scripts/tests/          workflow selftest for the gate itself
    bench/pages/            small/medium/large fixture pages, generated
    bench/baseline.json     the numbers the gate compares against
    ref/                    reference source clones, gitignored, never inside src/

## External dependencies (M0)

| crate | version | license | why |
|---|---|---|---|
| ureq | 3.6.0 | MIT OR Apache-2.0 | blocking HTTP, no async runtime (T2) |
| html5ever | 0.40.1 | MIT OR Apache-2.0 | browser-grade HTML5 parser |
| markup5ever_rcdom | 0.40.1+unofficial | MIT OR Apache-2.0 | the html5ever tree sink used for M0's DOM |

MSRV for all three: 1.85 (toolchain here is 1.99.0). Recorded per R17 once T2 confirms date and license.

## Failure modes

| failure | behaviour |
|---|---|
| missing local file | error names the path, exit 1, no tree on stdout |
| DNS/connect/TLS error | the transport error is printed, exit 1 |
| HTTP status >= 400 | error naming target and status, exit 1 |
| bytes are not UTF-8 | html5ever decodes with replacement characters; the tree still prints |
| document has no `<title>` | the tree prints; title line reads `title: (none)` |
| no argument | usage on stderr, exit 2 |

## Boundaries for M0

No CSS, no style resolution, no layout, no text shaping, no paint, no window, no JS. The tree printer is the
only output, and `meow-net` is the only module allowed to touch the network or the filesystem.