#!/usr/bin/env python3
"""Spike 5 bench analysis: median + spread + alloc counts."""
import re
import sys
from collections import defaultdict

RUST_INNER = 1 << 20


def _median(values):
    v = sorted(values)
    n = len(v)
    return v[n // 2] if n % 2 else (v[n // 2 - 1] + v[n // 2]) / 2


def main(path):
    pat = re.compile(
        r"^Benchmark(\S+?)(?:-\d+)?\s+\d+\s+([\d.]+) ns/op\s+(\d+) B/op\s+(\d+) allocs/op")
    runs = defaultdict(list)
    alloc_runs = defaultdict(list)
    try:
        with open(path, encoding="utf-8") as fh:
            for line in fh:
                m = pat.match(line)
                if m:
                    runs[m.group(1)].append(float(m.group(2)))
                    alloc_runs[m.group(1)].append(int(m.group(4)))
    except (OSError, UnicodeDecodeError) as exc:
        print(f"error: failed to read {path}: {exc}", file=sys.stderr)
        return 2

    if not runs:
        print(f"error: no benchmark lines found in {path}", file=sys.stderr)
        return 1

    print(f"{'benchmark':24} {'median ns/op':>13} {'min':>10} {'max':>10} {'allocs':>7}")
    med = {}
    allocs = {}
    for name in sorted(runs):
        v = sorted(runs[name])
        m = _median(v)
        med[name] = m
        allocs[name] = int(round(_median(alloc_runs[name])))
        print(f"{name:24} {m:13.2f} {v[0]:10.2f} {v[-1]:10.2f} {allocs[name]:7d}")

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


def cli(argv=None):
    args = sys.argv[1:] if argv is None else list(argv)
    if len(args) != 1 or not args[0] or args[0].startswith("-"):
        print("usage: analyze.py <bench-output-file>", file=sys.stderr)
        return 2
    return main(args[0])


if __name__ == "__main__":
    sys.exit(cli())
