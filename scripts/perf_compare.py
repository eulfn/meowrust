#!/usr/bin/env python3
"""Compare a bench log against bench/baseline.json; print the offenders and exit 1 on regression.

Only peak_kib is judged: more than 10% over the baseline is a regression. wall_ms is measured and
printed by bench.sh but never judged, because wall clock on this machine swings 1.2-1.9x between runs
of identical code (docs/WORKFLOW_LOG.md) — a wall-clock failure would be noise, not evidence.
"""

import json
import sys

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


def main():
    with open(sys.argv[1], encoding="utf-8") as fh:
        entries = json.load(fh)["entries"]
    current = read_current(sys.argv[2])

    bad = False
    for key in sorted(entries):
        before = entries[key]
        if key not in current:
            # A stage that stopped being measured is a lost claim, not a pass.
            print(f"stage missing: {key}")
            bad = True
            continue
        old = float(before[JUDGED])
        new = current[key]
        if old <= 0:
            if new > 0:
                print(f"PERF regressed {key} {JUDGED} 0 -> {new:g}")
                bad = True
        elif new > old * TOLERANCE:
            print(f"PERF regressed {key} {JUDGED} {old:g} -> {new:g} ({new / old * 100 - 100:+.1f}%)")
            bad = True

    # wall_ms is recorded history, never judged: one line, not six numbers (bench.sh already printed them).
    print(f"PERF wall_ms recorded only: {len(entries)} keys, not judged (see docs/WORKFLOW_LOG.md)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())