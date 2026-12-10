#!/usr/bin/env python3
"""M8 first-load measurement: median of N runs of the phase-times probe on each fixture page.

    cargo build --release -p meow-shell --example phase_times --features phase-times
    python3 bench/m8_phase_medians.py [runs] [out.json]

For small/medium/large it runs `target/release/examples/phase_times bench/pages/<page>.html` `runs` times
(default 5) and prints the median of `parse_ms`, `first_resolve_ms`, `second_resolve_ms`,
`resize_resolve_ms` and every field of blitz-dom's first `Resolve(..)` line (style, damage, construct,
pconstruct = text construction, layout, transform, paint_tree, c_damage, subdocs), all in ms. It
changes no code and gates nothing; the numbers are in docs/findings/010-m8-first-measurement.md.
"""
import json
import re
import statistics
import subprocess
import sys

BIN = "target/release/examples/phase_times"
PAGES = ["small", "medium", "large"]
UNIT_MS = {"ns": 1e-6, "us": 1e-3, "µs": 1e-3, "ms": 1.0, "s": 1000.0}


def to_ms(text):
    m = re.fullmatch(r"([0-9.]+)\s*(ns|us|µs|ms|s)", text.strip())
    return float(m.group(1)) * UNIT_MS[m.group(2)]


def one_run(page):
    out = subprocess.run(
        [BIN, f"bench/pages/{page}.html"], capture_output=True, text=True, check=True
    ).stdout
    run = {}
    for key, field in [
        ("parse", "parse_ms"),
        ("first", "first_resolve_ms"),
        ("second", "second_resolve_ms"),
        ("resize", "resize_resolve_ms"),
    ]:
        run[key] = float(re.search(rf"^{field}: ([0-9.]+)", out, re.M).group(1))
    # The first `Resolve(n): <total> (<phase>: <t>, ...)` line belongs to the first resolve.
    phases = re.search(r"^Resolve\(\d+\): \S+ \((.*)\)$", out, re.M).group(1)
    for part in phases.split(", "):
        name, value = part.split(": ")
        run["ph_" + name] = to_ms(value)
    return run


def main():
    runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5
    result = {}
    for page in PAGES:
        samples = [one_run(page) for _ in range(runs)]
        result[page] = {k: statistics.median(s[k] for s in samples) for k in samples[0]}
        result[page]["first_runs"] = [s["first"] for s in samples]
        shown = {k: round(v, 2) for k, v in result[page].items() if k != "first_runs"}
        print(page, shown, "first runs", result[page]["first_runs"])
    if len(sys.argv) > 2:
        with open(sys.argv[2], "w") as f:
            json.dump(result, f, indent=1)


if __name__ == "__main__":
    main()
