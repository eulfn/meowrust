# Upstream notes

We build on other projects. Where one of them has a bug we work around, or a fix we need that is not in
a release yet, the note here records: a minimal reproduction, expected vs actual, the exact version, what
we do about it, and issue text ready to file.

**Nothing here has been filed upstream** (checked 2026-12-15; the versions below are still the ones in Cargo.lock). These are drafts; the decision not to file (and the policy for
what belongs here) is the decision "one note per upstream bug we carry — a reproduction, the numbers, our
workaround and an issue text — and nothing filed" (D89, docs/archive/DECISIONS-D1-D115.md). Each note names the decision and finding it comes from, and
`docs/KNOWN_ISSUES.md` is the live list of what is still open.

| Project | Topic | Version we use | Status | Note |
|---|---|---|---|---|
| fontique (linebender/parley) | A `lang`-tagged Latin run never caches its fallback | 0.14.0 | open upstream; patched in `vendor/fontique` | [fontique-fallback-cache.md](fontique-fallback-cache.md) |
| Blitz (dioxuslabs/blitz) | Deep markup overflows the stack, and is superlinear, in parse/style/layout | blitz-dom/blitz-html 0.3.0-beta.7 | open upstream; we refuse deeper than 8192 levels | [blitz-stack-depth.md](blitz-stack-depth.md) |
| blitz-html | 812/1973 html5lib tree-construction cases fail (doctypes, PIs, quirks, scripting) | 0.3.0-beta.7 | open upstream; recorded as expected failures | [blitz-html-html5lib.md](blitz-html-html5lib.md) |
| html5ever | Tree builder is quadratic in nesting depth | 0.40.1 | fixed on main (#811), unreleased; #812 open | [html5ever-nesting-cost.md](html5ever-nesting-cost.md) |
| ureq | `Body::charset()` misses a case-varied or quoted `charset` | 3.6.0 | open upstream (#1250); we strip quotes | [ureq-charset.md](ureq-charset.md) |

## Where these came from

- fontique: D26 and F009 (`docs/findings/009-first-load.md`), the first-load measurement.
- Blitz stack depth: S10 of the batch-3 security review, D64 (the refusal) and D74 (the scan).
- html5lib/blitz-html: M7 conformance, D28 and D31; the numbers are the gate's
  `CONFORMANCE ok html5lib=1161/1973`.
- html5ever nesting: `docs/KNOWN_ISSUES.md`; upstream #811/#812.
- ureq charset: `docs/KNOWN_ISSUES.md`; upstream #1250.

## Conventions

- One file per project+topic, named `<project>-<topic>.md`.
- Every note has the same four sections: **Minimal reproduction**, **Expected vs actual**, our
  **patch or workaround**, and **Ready-to-file issue** (a title and a body that can be pasted as-is).
- Numbers are the ones already recorded in a decision, a finding or a gate line; a note that needs a new
  measurement should say so rather than invent one.
- When upstream ships a fix, update the note (status, version) and drop the workaround in the same change
  that bumps the dependency.