#!/usr/bin/env python3
"""Independent edge cross-check for the W-4951 verifier.

Deliberately shares no code with verifier.py's objdump parse. It
reads the binary's .text section straight from the ELF section
headers, takes function ranges from `go tool nm`, and scans the raw
bytes for 0xE8/0xE9 (CALL/JMP rel32) opcodes. For every function the verifier
reached while certifying the corpus entries, every direct edge the
verifier recorded must appear among the raw scan's candidate targets
(superset property). A miss means the objdump parse dropped a real
edge and the verdicts built on it cannot be trusted.

The scan also counts 0xFF /2 (CALL r/m) candidates per reached
function and prints them next to the verifier's indirect-edge count:
the byte scan over-counts (0xFF bytes inside other instructions), so
exact agreement is not required - but a function where the verifier
reports an indirect edge must show at least one raw candidate.

Usage:
    python3 crosscheck.py [--go /path/to/go] [--build build]
"""

import argparse
import json
import os
import struct
import subprocess
import sys


def text_section(path):
    with open(path, "rb") as fh:
        data = fh.read()
    if data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        raise SystemExit("not a 64-bit little-endian ELF")
    shoff = struct.unpack_from("<Q", data, 0x28)[0]
    shentsize = struct.unpack_from("<H", data, 0x3A)[0]
    shnum = struct.unpack_from("<H", data, 0x3C)[0]
    shstrndx = struct.unpack_from("<H", data, 0x3E)[0]

    def header(i):
        off = shoff + i * shentsize
        name, _typ = struct.unpack_from("<II", data, off)
        addr, offset, size = struct.unpack_from("<QQQ", data, off + 16)
        return name, addr, offset, size

    _, _, stroff, _ = header(shstrndx)
    for i in range(shnum):
        nameoff, addr, offset, size = header(i)
        end = data.index(b"\x00", stroff + nameoff)
        name = data[stroff + nameoff:end].decode()
        if name == ".text":
            return addr, data[offset:offset + size]
    raise SystemExit("no .text section")


def nm_ranges(go, binary):
    out = subprocess.run([go, "tool", "nm", binary], check=True,
                         stdout=subprocess.PIPE, text=True).stdout
    syms = []
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[1] in ("T", "t"):
            try:
                syms.append((int(parts[0], 16), parts[2]))
            except ValueError:
                pass
    syms.sort()
    # Several symbols can share one address (a function plus the
    # runtime.text section symbol at 0x401000, for instance). Every
    # symbol at an address gets the range up to the next DISTINCT
    # address; a naive addr->next-addr map would hand one of them an
    # empty range and silently scan nothing.
    distinct = sorted({a for a, _ in syms})
    next_distinct = {a: (distinct[i + 1] if i + 1 < len(distinct)
                         else None)
                     for i, a in enumerate(distinct)}
    ranges = {name: (addr, next_distinct[addr]) for addr, name in syms}
    return ranges, {a: n for a, n in syms}


def scan_function(text_addr, text, start, end):
    """Candidate direct-call targets and FF /2 candidates in a range."""
    lo = start - text_addr
    hi = (end - text_addr) if end is not None else len(text)
    body = text[lo:hi]
    direct_targets = set()
    ff_candidates = 0
    for i in range(len(body) - 4):
        b = body[i]
        if b in (0xE8, 0xE9):  # CALL rel32 / JMP rel32
            rel = struct.unpack_from("<i", body, i + 1)[0]
            direct_targets.add(start + i + 5 + rel)
        elif b == 0xFF and i + 1 < len(body):
            modrm = body[i + 1]
            if (modrm >> 3) & 7 in (2, 4):  # /2 CALL r/m, /4 JMP r/m
                ff_candidates += 1
    return direct_targets, ff_candidates


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--go", default=os.environ.get("GO", "go"))
    ap.add_argument("--build", default=os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "build"))
    args = ap.parse_args()

    binary = os.path.join(args.build, "corpus")
    with open(os.path.join(args.build, "verdicts.json")) as fh:
        verdicts = json.load(fh)["verdicts"]
    with open(os.path.join(args.build, "graph.json")) as fh:
        graph = json.load(fh)

    reached = set()
    noteworthy = set()
    for v in verdicts:
        reached.update(v.get("reached", []))
        reached.add(v["entry"])
        noteworthy.add(v["entry"])
        if v["verdict"] == "CERTIFIED":
            noteworthy.update(v.get("reached", []))
    text_addr, text = text_section(binary)
    ranges, addr_to_name = nm_ranges(args.go, binary)

    violations = []
    notes = []
    for fn in sorted(reached):
        if fn not in ranges or fn not in graph:
            continue
        start, end = ranges[fn]
        if end is None or end > text_addr + len(text):
            end = text_addr + len(text)
        candidates, ff = scan_function(text_addr, text, start, end)
        for target in graph[fn]["direct"]:
            if target not in ranges:
                continue
            if ranges[target][0] not in candidates:
                violations.append(
                    f"{fn}: verifier edge to {target} "
                    f"(0x{ranges[target][0]:x}) missing from raw scan")
        objdump_indirect = len(graph[fn]["indirect"])
        if objdump_indirect > 0 and ff == 0:
            violations.append(
                f"{fn}: verifier reports {objdump_indirect} indirect "
                f"edge(s) but raw scan finds no FF candidate")
        if fn in noteworthy:
            notes.append(f"{fn}: raw E8/E9 targets={len(candidates)}, "
                         f"FF candidates={ff}, verifier indirect="
                         f"{objdump_indirect}")
    for n in notes:
        print(n)
    if violations:
        print("CROSS-CHECK VIOLATIONS:")
        for v in violations:
            print(f"  - {v}")
        return 1
    print(f"cross-check OK: superset property holds for "
          f"{len(reached)} reached functions")
    return 0


if __name__ == "__main__":
    sys.exit(main())
