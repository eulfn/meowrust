#!/usr/bin/env python3
"""Compare a bench log against bench/baseline.json; judge parse/large and report the rest.

Only `parse/large` peak_kib is judged (R10, amended after the M1 review): more than 10% over the
baseline there is a regression, because it is the one key (about 23 MB, a 1 MiB page) where the parse
itself shows. Every other key sits at the process's start-up RSS, which moves ~2 MiB with the
toolchain build itself (D10), so those keys are measured and printed with their delta but never
judged -- a 10% tolerance on a start-up-RSS key lets roughly 1.2 MB through unnoticed, and judging it
fails the gate on the machine, not on the code.

wall_ms is measured and printed by bench.sh but never judged, because wall clock on this machine
swings 1.2-1.9x between runs of identical code (docs/WORKFLOW_LOG.md) -- a wall-clock failure would
be noise, not evidence.

A baseline key the current run did not measure is still a failure (a stage that stopped being measured
is a lost claim, not a pass), and that applies to the reported keys too.
"""

import json
import sys

JUDGED_KEY = "parse/large"
JUDGED = "peak_kib"
TOLERANCE = 1.10


def read_current(path):
    current = {}
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            fields = dict(part.split("=", 1) for part in line.split() if "=" in part)
            if {"stage", "page", "wall_ms", "peak_kib"} <= fields.keys():
                current[f"{fields['stage']}/{fields['page']}"] = float(fields["peak_kib"])
    return current


def delta(old, new):
    # A zero baseline has no percentage; show the move as `0 -> N` instead of dividing by zero.
    if old <= 0:
        return f"{old:g} -> {new:g}"
    return f"{old:g} -> {new:g} ({new / old * 100 - 100:+.1f}%)"


def judge(key, old, new):
    # True (bad) when a non-positive baseline grew, or a positive baseline grew past the tolerance.
    if old <= 0:
        return new > 0
    return new > old * TOLERANCE


def main():
    with open(sys.argv[1], encoding="utf-8") as fh:
        entries = json.load(fh)["entries"]
    current = read_current(sys.argv[2])

    bad = False
    for key in sorted(entries):
        if key not in current:
            # A stage that stopped being measured is a lost claim, not a pass -- reported keys too.
            print(f"stage missing: {key}")
            bad = True
            continue
        old = float(entries[key][JUDGED])
        new = current[key]
        shown = delta(old, new)
        if key == JUDGED_KEY:
            if judge(key, old, new):
                print(f"PERF regressed {key} {JUDGED} {shown}")
                bad = True
            else:
                print(f"PERF ok {key} {JUDGED} {shown}")
        else:
            # Measured and reported, never judged: these keys move with the toolchain build (D10).
            print(f"PERF measured {key} {JUDGED} {shown} not judged")

    # wall_ms is recorded history, never judged: one line, not six numbers (bench.sh already printed them).
    print(f"PERF wall_ms recorded only: {len(entries)} keys, not judged (see docs/WORKFLOW_LOG.md)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
