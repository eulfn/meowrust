#!/usr/bin/env python3
"""Compare a bench log against bench/baseline.json; print the offenders and exit 1 on regression.

wall_ms carries 1 ms of absolute slack on top of the 10%: a 1-2 ms stage swings 10-25% between
runs on this machine, so the plain ratio fires on noise (docs/REQUIREMENTS.md R10). peak_kib stayed
inside +/-2% and needs no slack.
"""

import json
import sys

SLACK = {"wall_ms": 1.0, "peak_kib": 0.0}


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
        after = current[key]
        for metric, slack in SLACK.items():
            old = float(before[metric])
            new = after[metric]
            if old <= 0:
                if new > 0:
                    print(f"PERF regressed {key} {metric} 0 -> {new:g}")
                    bad = True
            elif new > old * 1.10 + slack:
                print(f"PERF regressed {key} {metric} {old:g} -> {new:g} ({new / old * 100 - 100:+.1f}%)")
                bad = True
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())