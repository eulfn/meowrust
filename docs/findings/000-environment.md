# F000: environment and API probe

Not a Researcher result: the Orchestrator ran these checks before writing the plan, so that no task is
planned around a tool or API that does not exist here. Every line is a command that was run on 2026-12-09.

## Toolchain and tools
- `cargo --version` -> cargo 1.99.0 (5f94df478 2026-08-27); `rustc --version` -> rustc 1.99.0.
- `cargo fmt --version` -> rustfmt 1.10.0-stable. Present.
- `cargo clippy --version` -> **absent**, `rustup component add clippy` then reported clippy 0.1.99. Installed
  by hand this session; the gate depends on it (see docs/KNOWN_ISSUES.md, KI1).
- `/usr/bin/time` -> **absent**; `hyperfine` -> absent. So the bench cannot use them (see DECISIONS.md, D3).
- `python3 -c 'import resource; ...'` -> `resource.getrusage(RUSAGE_CHILDREN).ru_maxrss` works (KiB).
- `unshare -rn true` -> exit 0, and inside `unshare -rn sh -c 'ip link set lo up; curl https://example.com/'`
  -> `curl: (7) Failed to connect ... Could not connect to server`. Loopback works, outbound is blocked: a
  usable offline proof (DECISIONS.md, D7).
- Host: 8 cores, 15.7 GB RAM, 414 GB free on `/`. No `~/.cargo/config.toml` (no unusual linker or mirror).
- `curl -sS https://crates.io/api/v1/crates/ureq` -> HTTP 403 without a User-Agent, 200 with
  `-A 'cargo 1.99.0'`. `cargo info` works and is the reliable path for version/licence; the API
  `.../crates/<name>/versions` gives `created_at` for release dates.
- Outbound HTTP from the host works: `curl https://example.com/` -> 200.

## html5ever 0.40.1 + markup5ever_rcdom 0.40.1 (`+unofficial`)
Probed in a scratch crate (not in the project) with
`html5ever = "0.40.1"`, `markup5ever_rcdom = "0.40.1"`. This compiles and runs:
```rust
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};

let dom = html5ever::parse_document(RcDom::default(), Default::default())
    .from_utf8()
    .read_from(&mut bytes.as_slice())?;   // bytes: Vec<u8>, or &str.as_bytes()
// nodes: dom.document is a Handle (Rc<Node>); children via handle.children.borrow()
// data: NodeData::{Document, Doctype{name,..}, Text{contents: RefCell<StrTendril>},
//                 Comment{..}, Element{name, attrs, ..}, ProcessingInstruction{..}}
```
Two traps that cost real compile errors in the probe:
- `name.local` is a `LocalName` atom; comparing it to `"title"` needs an explicit binding:
  `let tag: &str = &name.local; if tag == "title"`. `name.local.as_ref() == "title"` fails to infer (`E0283`).
- `dom.errors` is a `RefCell<Vec<Cow<str>>>`: use `dom.errors.borrow().len()`.
A 2 KB document printed `!doctype html / html / head / title / "Hello meow" / body / p / "hi"` and
`TITLE=Some("Hello meow")`, `ERRORS=0`.

## ureq 3.6.0
Probed in the same scratch crate: `ureq::get(url).call()?`, then
`resp.status()` and `resp.into_body().read_to_vec() -> Result<Vec<u8>, _>`. Verified:
- `http://127.0.0.1:8731/i.html` -> `OK status=200 OK bytes=45`.
- `https://example.com/` -> `OK status=200 OK bytes=577`.
- `http://nonexistent.invalid./` -> `Err` (`failed to lookup address information`), no panic — the behaviour
  R4 needs.
reqwest 0.13.5 was only checked with `cargo info` (default features pull tokio + hyper); it was not built.

## Versions seen with `cargo info` (2026-12-09)
| crate | version | license | rust-version |
|---|---|---|---|
| html5ever | 0.40.1 | MIT OR Apache-2.0 | 1.85 |
| markup5ever_rcdom | 0.40.1+unofficial | MIT OR Apache-2.0 | 1.85 |
| ureq | 3.6.0 | MIT OR Apache-2.0 | 1.85 |
| reqwest | 0.13.5 | MIT OR Apache-2.0 | 1.85.0 |

Release dates from `https://crates.io/api/v1/crates/<name>/versions` are T2's job to record (R17).