#!/usr/bin/env python3
"""Extract runtime.g / runtime.m field offsets from a Go binary's DWARF.

Usage: python3 extract_offsets.py <go-binary>
Output: the trampoline offsets (PINNED go1.26.9).

Arch note (row 16): the offset that matters to the bridge is
g.stackguard0; run this against a binary built for the target arch —
  amd64: GOOS=linux GOARCH=amd64 go build ...   (call_amd64.s)
  arm64: GOOS=linux GOARCH=arm64 go build ...   (call_arm64.s)
DWARF member layout is arch-neutral to parse; the extractor reads
whatever binary it is handed. Both arches pin 16; the toolchain's own
arm64 stacksplit (cmd/internal/obj/arm64/obj7.go) independently emits
2*PtrSize for the same field.
"""
import re
import subprocess
import sys

_DIE_HEADER_RE = re.compile(
    r"\s*<(\d+)><[0-9a-fA-F]+>:\s*Abbrev Number:\s*\d+\s*\((DW_TAG_\w+)\)"
)
_ATTR_NAME_RE = re.compile(
    r"DW_AT_name\s*:\s*(?:\((?:indirect|indexed)\s+string[^)]*\)\s*:\s*)?(.+?)\s*$"
)
_ATTR_LOC_EXPR_RE = re.compile(
    r"DW_AT_data_member_location\s*:.*\(DW_OP_plus_uconst:\s*(0x[0-9a-fA-F]+|\d+)\)"
)
_ATTR_LOC_CONST_RE = re.compile(
    r"DW_AT_data_member_location\s*:\s*(0x[0-9a-fA-F]+|\d+)\s*$"
)
_ATTR_BYTE_SIZE_RE = re.compile(
    r"DW_AT_byte_size\s*:\s*(0x[0-9a-fA-F]+|\d+)\s*$"
)
_ATTR_DECL_RE = re.compile(
    r"DW_AT_declaration\s*:\s*(1|true)\b", re.IGNORECASE
)


def parse_dwarf_info(out):
    """Parse `readelf --debug-dump=info` text into a list of DIE dicts."""
    dies = []
    cur = None
    for line in out.splitlines():
        h = _DIE_HEADER_RE.match(line)
        if h:
            cur = {"depth": int(h.group(1)), "tag": h.group(2)}
            dies.append(cur)
            continue
        if cur is None:
            continue
        nm = _ATTR_NAME_RE.search(line)
        if nm is not None:
            cur["name"] = nm.group(1)
            continue
        loc_expr = _ATTR_LOC_EXPR_RE.search(line)
        if loc_expr is not None:
            cur["off"] = int(loc_expr.group(1), 0)
            continue
        loc_const = _ATTR_LOC_CONST_RE.search(line)
        if loc_const is not None:
            cur["off"] = int(loc_const.group(1), 0)
            continue
        sz = _ATTR_BYTE_SIZE_RE.search(line)
        if sz is not None:
            cur["size"] = int(sz.group(1), 0)
            continue
        if _ATTR_DECL_RE.search(line) is not None:
            cur["declaration"] = True
    return dies


def members_of(dies, struct_name):
    """Return (byte_size, {member_name: offset}) for the complete struct DIE."""
    for i, d in enumerate(dies):
        if (
            d["tag"] == "DW_TAG_structure_type"
            and d.get("name") == struct_name
            and not d.get("declaration")
        ):
            base = d["depth"]
            mem = {}
            for e in dies[i + 1:]:
                if e["depth"] <= base:
                    break
                if e["depth"] == base + 1 and e["tag"] == "DW_TAG_member" and "name" in e:
                    mem[e["name"]] = e.get("off")
            if mem or d.get("size") is not None:
                return d.get("size"), mem
    return None, None


def main(binpath):
    try:
        proc = subprocess.run(["readelf", "--debug-dump=info", binpath],
                              capture_output=True, text=True, timeout=600)
    except (OSError, subprocess.TimeoutExpired) as exc:
        print(f"FAILED: readelf could not be executed: {exc}", file=sys.stderr)
        sys.exit(1)

    if proc.returncode != 0:
        err = proc.stderr.strip()
        msg = f"readelf failed with exit code {proc.returncode}"
        if err:
            msg += f": {err}"
        print(f"FAILED: {msg}", file=sys.stderr)
        sys.exit(proc.returncode or 1)

    dies = parse_dwarf_info(proc.stdout)

    gsize, g = members_of(dies, "runtime.g")
    msize, m = members_of(dies, "runtime.m")
    if g is None or m is None:
        missing_structs = []
        if g is None:
            missing_structs.append("runtime.g")
        if m is None:
            missing_structs.append("runtime.m")
        print(f"FAILED: {' / '.join(missing_structs)} not found in DWARF", file=sys.stderr)
        sys.exit(1)

    required_g = ("m", "stackguard0", "stack")
    required_m = ("g0", "curg", "id", "locks")
    missing = []
    for f in required_g:
        if g.get(f) is None:
            missing.append(f"runtime.g.{f}")
    for f in required_m:
        if m.get(f) is None:
            missing.append(f"runtime.m.{f}")

    if missing:
        print(f"FAILED: missing required field(s): {', '.join(missing)}", file=sys.stderr)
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
        ("m locks", m.get("locks")),
    ):
        print(f"{name:16} = {off}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python3 extract_offsets.py <go-binary>", file=sys.stderr)
        sys.exit(1)
    main(sys.argv[1])
