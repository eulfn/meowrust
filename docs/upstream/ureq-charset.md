# ureq: `Body::charset()` misses a case-varied or quoted `charset` parameter

- Project: [algesten/ureq](https://github.com/algesten/ureq)
- Version: 3.6.0
- Our decision: the workaround is in `crates/meow-net/src/lib.rs` (the charset path of `get`); recorded in
  `docs/KNOWN_ISSUES.md`
- Status: **open upstream as algesten/ureq#1250 (since 2026-12-09); we strip the quotes ourselves**

## Minimal reproduction

A response whose `Content-Type` varies only in the parameter name's case or in quoting:

```
HTTP/1.1 200 OK
Content-Type: text/html; Charset=iso-8859-2
...
```

```rust
let body = ureq::get(url).call()?.into_body();
assert_eq!(body.charset(), Some("iso-8859-2"));   // fails: None
```

Same with `Content-Type: text/html; charset="utf-8"`: the call returns `Some("\"utf-8\"")` — the value
still has its quotes.

In meowrust the call is `crates/meow-net/src/lib.rs:856-858`:

```rust
let charset = body
    .charset()
    .map(|label| label.trim_matches(['"', '\'']).to_owned());
```

## Expected vs actual

- Expected: charset parameters are matched case-insensitively (RFC 2045 parameter names are
  case-insensitive) and a quoted value is unquoted, so both examples give `Some("iso-8859-2")` and
  `Some("utf-8")`.
- Actual, ureq 3.6.0: only a lowercase, unquoted `charset=` is matched. `Charset=iso-8859-2` returns
  `None`; `charset="utf-8"` returns the label **with** the quotes.

Effect on us: for an HTML page the missed header falls through to the `<meta>` charset prescan (R22), so
the page usually still decodes correctly; a non-HTML text response, or an HTML page with a `<meta>` that
disagrees, decodes with the default instead of the header's label.

## Our workaround

`meow-net` strips the surrounding quotes itself (`trim_matches` above), which fixes the quoted form. The
case-varied parameter name is not recoverable from ureq's public API, so we rely on the `<meta>` prescan
for HTML and accept the fallback for other text. When the upstream fix ships, bump `ureq` and delete the
`trim_matches` call.

## Ready-to-file issue

> **Title:** `Body::charset()` only matches a lowercase, unquoted `charset` parameter
>
> **Body:**
>
> With ureq 3.6.0, `response.into_body().charset()`:
>
> - returns `None` for `Content-Type: text/html; Charset=iso-8859-2` (parameter name capitalized), and
> - returns `Some("\"utf-8\"")` for `Content-Type: text/html; charset="utf-8"` — the quotes are kept.
>
> Both are legal: RFC 2045 says parameter names are case-insensitive and RFC 9110 allows quoted parameter
> values. Expected: `Some("iso-8859-2")` and `Some("utf-8")`.
>
> This matters for a browser because a missed header silently sends the decoder to the HTML `<meta>`
> prescan (or to a default for non-HTML text). We currently strip quotes in our caller and fall back to a
> `<meta>` prescan, which only covers HTML.
>
> Request: match the parameter name case-insensitively and unquote the value (or expose the raw header
> value so a caller can parse it). There is an existing report, algesten/ureq#1250 (opened 2026-12-09).