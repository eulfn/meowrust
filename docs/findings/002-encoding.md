# F002: decoding a page by its declared encoding

Source: T11 Researcher result, copied by the Orchestrator on 2026-12-09 from
`.team/out/12-researcher-encoding.md` (condensed; the result file has the full quotes and the source list).
Accepted: `encoding_rs` 0.8.44 in `meow-cli`, decode before html5ever sees the bytes.

## html5ever 0.40.1 cannot decode non-UTF-8 — it is the caller's job
- The public parse surface is `parse_document`, `parse_fragment`, `parse_fragment_for_element` and
  `Parser::from_utf8` (installed source `html5ever-0.40.1/src/driver.rs:40,59,81,147`). There is no
  `from_bytes`, no BOM or charset entry point.
- `Parser::from_utf8` is documented as "Decoding is lossy, like `String::from_utf8_lossy`", which is exactly
  today's `caf`. Input otherwise arrives already decoded (`impl TendrilSink<fmt::UTF8> for Parser`).
- html5ever *does* contain the Standard's "extract a character encoding from a meta element" routine
  (`src/encoding.rs:13`), but it is `pub(crate)`: it must be re-implemented.
- The tokenizer can emit `TokenSinkResult::EncodingIndicator`, but `Parser::loop_until_done` drops everything
  that is not `Done` (`driver.rs:151-160`, with an upstream `FIXME`), so that route is a dead end.

## encoding_rs 0.8.44
| field | value |
|---|---|
| version | 0.8.44 |
| released | 2026-10-30 |
| license | `(Apache-2.0 OR MIT) AND BSD-3-Clause` |
| MSRV | 1.88, edition 2024 (the project's effective MSRV rises from 1.85 to 1.88) |

API used (`encoding_rs-0.8.44/src/lib.rs`):
- `pub fn for_bom(&[u8]) -> Option<(&'static Encoding, usize)>` — UTF-8/3, UTF-16LE/2, UTF-16BE/2.
- `pub fn for_label(&[u8]) -> Option<&'static Encoding>` — trims and lowercases; an unknown label returns
  `None` (do not turn that into an error); `for_label_no_replacement` also refuses the `replacement` encoding.
- `pub fn decode<'a>(&'static self, &'a [u8]) -> (Cow<'a, str>, &'static Encoding, bool)` — sniffs and removes
  a BOM itself, returns the text, the encoding actually used and a `had_errors` flag; malformed sequences become
  U+FFFD, the same policy html5ever already applies.

Verified by the researcher in a probe: `for_label(cp1252).decode` on `63 61 66 E9` gives `café` with
`errors=false`, and `iso-8859-1`/`latin1` resolve to `windows-1252` (the Encoding Standard's rule, not a bug).

Weight: not in the lock today; adds `encoding_rs`, `core_detect`, `multiversion_no_op`, `rustversion` and
`simdutf8` — 5 crates (`cfg-if` and `scopeguard` are already pinned). No C, no build tool, `simd-accel` stays
off.

## The order to implement (the Standard's encoding sniffing)
1. BOM (`Encoding::for_bom`) — highest confidence, wins over any `<meta>`.
2. Otherwise prescan the **first 1024 bytes** (the Standard's own recommendation: declarations are only
   conforming there) for a `<meta>` declaration.
3. Otherwise UTF-8. The Standard leaves the default implementation-defined, so UTF-8 is a legitimate choice,
   though real browsers usually pick windows-1252 for undeclared legacy pages.

What the prescan must handle to be correct (it is a small state machine, not a substring search):
- skip `<!-- … -->` comments, so `charset=` inside a comment does not count;
- only a real tag start counts: `<meta` case-insensitively followed by whitespace or `/` (a bare `charset=`
  search would match `data-charset=`, script text and prose);
- attribute names ASCII-case-folded, values single-quoted, double-quoted or unquoted, whitespace around `=`;
- `charset="…"` on the `<meta>` needs no pragma; `http-equiv="content-type"` plus `content="…charset=…"` needs
  the pragma, and the `charset=` is extracted from inside the `content` value;
- the Standard rewrites `utf-16be`/`utf-16le` to UTF-8 and `x-user-defined` to windows-1252 at this step.

## Rejected alternatives
Running html5ever's tokenizer with a custom sink to catch `EncodingIndicator`: the tokenizer runs on already
decoded UTF-8, so it would mean a first lossy pass, a re-decode and a second parse — more code, same result,
and the public driver discards the signal anyway. `chardetng` (statistical detection) contradicts R22's
deterministic order.

## Open (not built in M0)
The HTTP `Content-Type; charset=` header outranks the `<meta>` in the Standard. `meow-net` returns bytes only,
so there is no header to consult yet; that needs a requirement and a change in the transport crate's API.
Done after M0: `meow_net::load` returns `Loaded { bytes, charset }` and R22 names the header.