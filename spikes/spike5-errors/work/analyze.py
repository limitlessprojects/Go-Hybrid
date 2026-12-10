#!/usr/bin/env python3
"""Spike 5 bench analysis: median + spread + alloc counts."""
import re
import statistics
import sys
from collections import defaultdict

RUST_INNER = 1 << 20


def main(path):
    pat = re.compile(
        r"^Benchmark(\S+?)(?:-\d+)?\s+\d+\s+([\d.]+)\s+ns/op"
        r"(?:\s+(\d+)\s+B/op\s+(\d+)\s+allocs/op)?")
    runs = defaultdict(list)
    alloc_runs = defaultdict(list)
    try:
        with open(path, encoding="utf-8") as f:
            for line in f:
                m = pat.match(line)
                if m:
                    name = m.group(1)
                    runs[name].append(float(m.group(2)))
                    alloc_runs[name].append(int(m.group(4)) if m.group(4) is not None else 0)
    except OSError as exc:
        print(f"error: cannot read {path}: {exc}", file=sys.stderr)
        return 1

    if not runs:
        print(f"error: no benchmark rows matched in {path}", file=sys.stderr)
        return 1

    print(f"{'benchmark':24} {'median ns/op':>13} {'min':>10} {'max':>10} {'allocs':>7}")
    med = {}
    allocs = {}
    for name in sorted(runs):
        v = sorted(runs[name])
        m = statistics.median(v)
        a = int(round(statistics.median(alloc_runs[name])))
        med[name] = m
        allocs[name] = a
        print(f"{name:24} {m:13.2f} {v[0]:10.2f} {v[-1]:10.2f} {a:7d}")

    print("\nderived:")
    if "OkPath" in med:
        print(f"  E1 ok path            = {med['OkPath']:.2f} ns/op, {allocs.get('OkPath', -1)} allocs (wrapped)")
    if "WideDirect" in med:
        print(f"  E1 direct crossing    = {med['WideDirect']:.2f} ns/op, {allocs.get('WideDirect', -1)} allocs")
    if "ErrSentinel" in med:
        print(f"  E2 sentinel error     = {med['ErrSentinel']:.2f} ns/op, {allocs.get('ErrSentinel', -1)} allocs")
    if "ErrDynamic" in med:
        print(f"  E3 dynamic error      = {med['ErrDynamic']:.2f} ns/op, {allocs.get('ErrDynamic', -1)} allocs")
    if "RustResultLoop" in med:
        print(f"  E6 rust Result (ok)   = {med['RustResultLoop'] / RUST_INNER:.3f} ns/iter")
    if "RustResultLoopErr" in med:
        print(f"  E6 rust Result (err)  = {med['RustResultLoopErr'] / RUST_INNER:.3f} ns/iter")
    if "GoNativeOk" in med and "OkPath" in med:
        print(f"  crossing overhead vs native (T,error) = {med['OkPath'] - med['GoNativeOk']:.2f} ns (wrapped API)")
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("usage: analyze.py <bench_output_path>", file=sys.stderr)
        sys.exit(2)
    sys.exit(main(sys.argv[1]))
