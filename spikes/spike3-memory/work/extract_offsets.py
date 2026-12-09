#!/usr/bin/env python3
"""Extract runtime.g / runtime.m field offsets from a Go binary's DWARF.

Usage: python3 extract_offsets.py <go-binary>
Output: hardcoded offsets for the g0-switch trampoline (PINNED go1.26.9).
"""
import re
import subprocess
import sys


def _normalize_dwarf_name(raw: str) -> str:
    m = re.match(r"^\(indirect string,\s*offset:\s*0x[0-9a-fA-F]+\):\s*(.+)$", raw)
    return m.group(1).strip() if m else raw.strip()


def parse_dwarf_dies(out: str):
    dies = []
    cur = None
    for line in out.splitlines():
        h = re.match(r"\s*<(\d+)><[0-9a-f]+>: Abbrev Number: \d+ \((DW_TAG_\w+)\)", line)
        if h:
            cur = {"depth": int(h.group(1)), "tag": h.group(2)}
            dies.append(cur)
            continue
        if cur is None:
            continue
        nm = re.search(r"DW_AT_name\s*:\s*(.+?)\s*$", line)
        off = re.search(r"DW_AT_data_member_location\s*:\s*(\d+)", line)
        sz = re.search(r"DW_AT_byte_size\s*:\s*(\d+)", line)
        if nm is not None:
            cur["name"] = _normalize_dwarf_name(nm.group(1))
        if off is not None:
            cur["off"] = int(off.group(1))
        if sz is not None:
            cur["size"] = int(sz.group(1))
    return dies


def members_of(dies, struct_name):
    for i, d in enumerate(dies):
        if d["tag"] == "DW_TAG_structure_type" and d.get("name") == struct_name:
            base = d["depth"]
            mem = {}
            for e in dies[i + 1:]:
                if e["depth"] <= base:
                    break
                if e["depth"] == base + 1 and e["tag"] == "DW_TAG_member" and "name" in e:
                    mem[e["name"]] = e.get("off")
            return d.get("size"), mem
    return None, None


def main(binpath):
    try:
        res = subprocess.run(
            ["readelf", "--debug-dump=info", binpath],
            capture_output=True,
            text=True,
            timeout=600,
        )
    except FileNotFoundError:
        print("FAILED: readelf not found on PATH", file=sys.stderr)
        sys.exit(1)
    except subprocess.TimeoutExpired:
        print(f"FAILED: readelf timed out on {binpath}", file=sys.stderr)
        sys.exit(1)
    if res.returncode != 0:
        print(f"FAILED: readelf exited {res.returncode}: {res.stderr.strip()}", file=sys.stderr)
        sys.exit(1)

    dies = parse_dwarf_dies(res.stdout)
    gsize, g = members_of(dies, "runtime.g")
    msize, m = members_of(dies, "runtime.m")
    if g is None or m is None:
        print("FAILED: runtime.g / runtime.m not found in DWARF", file=sys.stderr)
        sys.exit(1)

    print(f"# runtime.g size={gsize}  runtime.m size={msize}  (from {binpath})")
    for name, off in (
        ("g_m", g.get("m")),
        ("g_stackguard0", g.get("stackguard0")),
        ("g_stack_lo", g.get("stack")),
        ("g_stack_hi", None if g.get("stack") is None else g["stack"] + 8),
        ("m_g0", m.get("g0")),
        ("m_curg", m.get("curg")),
        ("m_id", m.get("id")),
        ("m_locks", m.get("locks")),
    ):
        print(f"{name:16} = {off}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("Usage: python3 extract_offsets.py <go-binary>", file=sys.stderr)
        sys.exit(2)
    main(sys.argv[1])
