#!/usr/bin/env python3
"""Compare a bench log against bench/baseline.json; judge parse/large peak_kib and four wall_ms keys.

`parse/large` peak_kib is judged at +10% (R10): it is the one peak key (about 23 MB, a 1 MiB page) where
the parse itself shows, while every other peak key sits at the process's start-up RSS and moves ~2 MiB
with the toolchain build itself (D10), so judging those would fail the gate on the machine, not on the
code.

`wall_ms` is judged on text/medium, text/large, style/large and layout/large: a key regresses when the
new run is over `max(3 * old, old + 20)` ms. Three times leaves the wall-clock swing of this machine
alone, measured at 1.2-1.9x between runs of identical code (docs/WORKFLOW_LOG.md), while the slowdown
these keys exist to catch is 17x: before the vendored fontique fix text/large read 5100 ms and
text/medium 496 ms against 296 ms and 29 ms after it (F009, one fontconfig query per shaped block). The
+20 ms floor keeps a key whose baseline is a fraction of a millisecond from failing on absolute noise,
where 3x is a few tenths of a millisecond.

The other wall_ms keys are recorded by bench.sh and not judged, for the same start-up reason the other
peak_kib keys are not.

A baseline key the current run did not measure is still a failure (a stage that stopped being measured
is a lost claim, not a pass), and that applies to the reported keys too. A judged key the baseline does
not carry is a failure as well: the comparison walks the baseline, so `parse/large` or a judged `wall_ms`
key that vanished from it would silently stop being judged.
"""

import json
import sys

JUDGED_KEY = "parse/large"
JUDGED = "peak_kib"
TOLERANCE = 1.10

JUDGED_WALL = ("text/medium", "text/large", "style/large", "layout/large")


def read_current(path):
    current = {}
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            fields = dict(part.split("=", 1) for part in line.split() if "=" in part)
            if {"stage", "page", "wall_ms", "peak_kib"} <= fields.keys():
                current[f"{fields['stage']}/{fields['page']}"] = {
                    "wall_ms": float(fields["wall_ms"]),
                    "peak_kib": float(fields["peak_kib"]),
                }
    return current


def delta(old, new):
    # A zero baseline has no percentage; show the move as `0 -> N` instead of dividing by zero.
    if old <= 0:
        return f"{old:g} -> {new:g}"
    return f"{old:g} -> {new:g} ({new / old * 100 - 100:+.1f}%)"


def judge(old, new):
    # True (bad) when a non-positive baseline grew, or a positive baseline grew past the tolerance.
    if old <= 0:
        return new > 0
    return new > old * TOLERANCE


def wall_judge(old, new):
    # 3x clears the 1.2-1.9x noise; +20 ms keeps a sub-millisecond baseline off absolute noise.
    return new > max(3 * old, old + 20)


def main():
    with open(sys.argv[1], encoding="utf-8") as fh:
        entries = json.load(fh)["entries"]
    current = read_current(sys.argv[2])

    bad = False
    # The loop below walks the baseline, so a judged key missing from it would never be judged and the
    # gate would still print ok: a vanished guard is a failure, like a vanished stage.
    for key in (JUDGED_KEY, *JUDGED_WALL):
        if key not in entries:
            print(f"baseline missing: {key}")
            bad = True
    for key in sorted(entries):
        if key not in current:
            # A stage that stopped being measured is a lost claim, not a pass -- reported keys too.
            print(f"stage missing: {key}")
            bad = True
            continue

        old = float(entries[key][JUDGED])
        new = current[key][JUDGED]
        shown = delta(old, new)
        if key == JUDGED_KEY:
            if judge(old, new):
                print(f"PERF regressed {key} {JUDGED} {shown}")
                bad = True
            else:
                print(f"PERF ok {key} {JUDGED} {shown}")
        else:
            # Measured and reported, never judged: these keys move with the toolchain build (D10).
            print(f"PERF measured {key} {JUDGED} {shown} not judged")

        if key in JUDGED_WALL:
            old_wall = float(entries[key]["wall_ms"])
            new_wall = current[key]["wall_ms"]
            shown = delta(old_wall, new_wall)
            if wall_judge(old_wall, new_wall):
                print(f"PERF regressed {key} wall_ms {shown}")
                bad = True
            else:
                print(f"PERF ok {key} wall_ms {shown}")

    print(f"PERF wall_ms judged on {len(JUDGED_WALL)} keys ({', '.join(JUDGED_WALL)}); the rest are recorded by bench.sh")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
