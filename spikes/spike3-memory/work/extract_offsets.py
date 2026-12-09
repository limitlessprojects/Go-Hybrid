#!/usr/bin/env python3
"""Extract runtime.g / runtime.m field offsets from a Go binary's DWARF.

Usage: python3 extract_offsets.py <go-binary>
Output: hardcoded offsets for the g0-switch trampoline (PINNED go1.26.9).
"""
import re
import subprocess
import sys


def _parse_int(token: str) -> int:
    return int(token, 0)


def _parse_attr_name(line: str) -> str | None:
    m = re.search(r"DW_AT_name\s*:\s*(.+?)\s*$", line)
    if m is None:
        return None
    val = m.group(1)
    # GNU readelf formats indirect strings as:
    #   (indirect string, offset: 0x1234): runtime.g
    ind = re.match(r"^\([^)]*\)\s*:\s*(.+?)\s*$", val)
    if ind is not None:
        return ind.group(1)
    return val


def _parse_member_offset(line: str) -> int | None:
    m = re.search(r"DW_AT_data_member_location\s*:\s*(.+?)\s*$", line)
    if m is None:
        return None
    val = m.group(1)
    expr = re.search(r"DW_OP_plus_uconst\s*:\s*(0x[0-9a-fA-F]+|\d+)", val)
    if expr is not None:
        return _parse_int(expr.group(1))
    num = re.match(r"^(0x[0-9a-fA-F]+|\d+)\b", val)
    if num is not None:
        return _parse_int(num.group(1))
    return None


def _parse_byte_size(line: str) -> int | None:
    m = re.search(r"DW_AT_byte_size\s*:\s*(0x[0-9a-fA-F]+|\d+)\b", line)
    if m is None:
        return None
    return _parse_int(m.group(1))


def main(binpath: str) -> int:
    try:
        proc = subprocess.run(
            ["readelf", "--debug-dump=info", binpath],
            capture_output=True,
            text=True,
            errors="replace",
            timeout=600,
        )
    except FileNotFoundError:
        print("FAILED: readelf not found on PATH", file=sys.stderr)
        sys.exit(1)
    except subprocess.TimeoutExpired:
        print(f"FAILED: readelf timed out inspecting {binpath}", file=sys.stderr)
        sys.exit(1)

    if proc.returncode != 0:
        err = (proc.stderr or "").strip()
        print(
            f"FAILED: readelf exited {proc.returncode} for {binpath}"
            + (f": {err}" if err else ""),
            file=sys.stderr,
        )
        sys.exit(1)

    out = proc.stdout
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
        nm = _parse_attr_name(line)
        off = _parse_member_offset(line)
        sz = _parse_byte_size(line)
        if nm is not None:
            cur["name"] = nm
        if off is not None:
            cur["off"] = off
        if sz is not None:
            cur["size"] = sz

    def members_of(struct_name: str):
        for i, d in enumerate(dies):
            if d["tag"] == "DW_TAG_structure_type" and d.get("name") == struct_name:
                base = d["depth"]
                mem = {}
                for e in dies[i + 1:]:
                    if e["depth"] <= base:
                        break
                    if e["tag"] == "DW_TAG_member" and "name" in e:
                        mem[e["name"]] = e.get("off")
                return d.get("size"), mem
        return None, None

    gsize, g = members_of("runtime.g")
    msize, m = members_of("runtime.m")
    if g is None or m is None:
        print("FAILED: runtime.g / runtime.m not found in DWARF", file=sys.stderr)
        sys.exit(1)

    offsets = (
        ("g_m", g.get("m")),
        ("g_stackguard0", g.get("stackguard0")),
        ("g_stack_lo", g.get("stack")),
        ("g_stack_hi", None if g.get("stack") is None else g["stack"] + 8),
        ("m_g0", m.get("g0")),
        ("m_curg", m.get("curg")),
        ("m_id", m.get("id")),
        ("m_locks", m.get("locks")),
    )
    missing = [name for name, off in offsets if off is None]
    if missing:
        print(
            f"FAILED: missing required DWARF fields: {', '.join(missing)}",
            file=sys.stderr,
        )
        sys.exit(1)

    print(f"# runtime.g size={gsize}  runtime.m size={msize}  (from {binpath})")
    for name, off in offsets:
        print(f"{name:16} = {off}")
    return 0


def _cli(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 1 or not args[0] or args[0] in ("-h", "--help"):
        print("Usage: python3 extract_offsets.py <go-binary>", file=sys.stderr)
        return 2
    return main(args[0])


if __name__ == "__main__":
    sys.exit(_cli())
