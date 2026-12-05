#!/usr/bin/env python3
"""Heap-freedom verifier for linked Go artifacts (W-4951 spike).

Reads a built corpus binary with the pinned toolchain's own tools
(`go tool nm`, `go tool objdump`), recovers the direct call graph,
and certifies entry points under the rule set frozen in
PREREGISTRATION.md. Python 3 standard library only.

A certificate says: in this exact binary (SHA-256 recorded), the
closed reachable set from the entry point contains no indirect or
unresolved call edge, no path to a Go heap allocator, no cycle
(so the stack-growth exemption stays bounded), and no unreviewed
non-corpus symbol. Anything else is a rejection with a witness.

Usage:
    python3 verifier.py [--go /path/to/go] [--out build]
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from collections import defaultdict, deque

PINNED_VERSION = "go1.26.9"
PINNED_TARGET = "linux/amd64"

# Trusted symbols: the only exemptions. See PREREGISTRATION.md.
# Stack pair: cut nodes, justified by the acyclicity rule.
TRUSTED_STACK = {
    "runtime.morestack",
    "runtime.morestack.abi0",
    "runtime.morestack_noctxt",
    "runtime.morestack_noctxt.abi0",
}
# Leaf family: trusted only while the recovered graph proves each is
# closed inside this set (edges, if any, stay in the set), has no
# indirect edges and no unknown jumps. Checked mechanically below.
# Deliberately absent: runtime.memclrHasPointers, runtime.typedmemmove
# and runtime.typedmemclr. The recovered graph shows all three calling
# runtime.bulkBarrierPreWrite (the GC write barrier), so they are not
# leaves and this rule set does not exempt them; a kernel that reaches
# one is rejected, and RESULTS.md reports this as a finding.
TRUSTED_LEAF = {
    "runtime.memmove",
    "runtime.memclrNoHeapPointers",
    "runtime.duffzero",
    "runtime.duffcopy",
}
TRUSTED = TRUSTED_STACK | TRUSTED_LEAF

ALLOC_SEED_RE = re.compile(r"^runtime\.mallocgc")
TEXT_HDR_RE = re.compile(r"^TEXT (\S+)\(SB\)\s*(.*)$")
NM_RE = re.compile(r"^\s*([0-9a-f]+)\s+([A-Za-z])\s+(\S+)\s*$")
SB_OPERAND_RE = re.compile(r"^(\S+)\(SB\)$")
HEX_OPERAND_RE = re.compile(r"^0x[0-9a-f]+$")


def run(cmd, env=None, cwd=None):
    return subprocess.run(cmd, env=env, cwd=cwd, check=True,
                          stdout=subprocess.PIPE, text=True).stdout


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def build_corpus(go, corpus_dir, out_path):
    env = dict(os.environ)
    env.update({
        "CGO_ENABLED": "0",
        "GOTOOLCHAIN": "local",
        "GOPROXY": "off",
    })
    run([go, "build", "-trimpath", "-buildvcs=false", "-o", out_path, "."],
        env=env, cwd=corpus_dir)
    return sha256_of(out_path)


def parse_nm(go, binary):
    """Text symbol name -> start address, from `go tool nm`."""
    addrs = {}
    for line in run([go, "tool", "nm", binary]).splitlines():
        m = NM_RE.match(line)
        if m and m.group(2) in ("T", "t"):
            addrs[m.group(3)] = int(m.group(1), 16)
    return addrs


def parse_objdump(go, binary, addrs):
    """Recover per-function edges from `go tool objdump`.

    Returns {name: {"direct": set(names), "indirect": [texts],
                    "unknown_jmp": [texts], "addr_min": int,
                    "addr_max": int}}.

    Edge rules (amd64, Go 1.26.9 output):
    - CALL <sym>(SB)            -> direct edge
    - CALL <anything else>      -> indirect/unresolved edge
    - JMP <sym>(SB) to another -> direct (tail-call) edge
    - JMP <sym>(SB) to itself   -> morestack re-entry idiom after a
      stack check; control never leaves the function and no frame is
      created, so it is not a call edge (documented in RESULTS.md)
    - JMP/Jcc 0x<addr>          -> local if inside this function or
      equal to its entry; direct edge if it is another function's
      entry; otherwise an unknown jump
    - JMP <register/memory>     -> indirect/unresolved edge
    """
    # Pass 1: collect raw instructions per function. Edges are only
    # resolved in pass 2, once every function's full address range is
    # known - a forward jump target cannot be classified against a
    # half-read function body.
    raw_fns = {}
    proc = subprocess.Popen([go, "tool", "objdump", binary],
                            stdout=subprocess.PIPE, text=True)
    cur = None
    for raw in proc.stdout:
        line = raw.rstrip("\n")
        hdr = TEXT_HDR_RE.match(line)
        if hdr:
            cur = hdr.group(1)
            raw_fns.setdefault(cur, [])
            continue
        if cur is None:
            continue
        parts = [p for p in line.split("\t") if p.strip()]
        if len(parts) < 4 or not parts[1].startswith("0x"):
            continue
        try:
            addr = int(parts[1], 16)
        except ValueError:
            continue
        text = parts[3].strip()
        fields = text.split(None, 1)
        mnemonic = fields[0]
        operand = fields[1].strip() if len(fields) > 1 else ""
        raw_fns[cur].append((addr, mnemonic, operand, text))
    proc.wait()
    if proc.returncode != 0:
        raise SystemExit("go tool objdump failed")

    # Pass 2: resolve edges with complete address ranges. Numeric
    # jump targets are owned by the symbol at that address that has
    # a real TEXT body - section symbols such as runtime.text share
    # an address with the first function and own nothing.
    addr_to_func = {}
    for name, addr in addrs.items():
        if name in raw_fns:
            addr_to_func.setdefault(addr, name)
    for name, addr in addrs.items():
        addr_to_func.setdefault(addr, name)
    graph = {}
    for name, insns in raw_fns.items():
        addrs = [a for a, _, _, _ in insns]
        g = {"direct": set(), "indirect": [], "unknown_jmp": [],
             "addr_min": min(addrs) if addrs else None,
             "addr_max": max(addrs) if addrs else None}
        graph[name] = g
        for addr, mnemonic, operand, text in insns:
            if mnemonic == "CALL":
                m = SB_OPERAND_RE.match(operand)
                if m:
                    g["direct"].add(m.group(1))
                else:
                    g["indirect"].append(text)
            elif mnemonic.startswith("J"):
                m = SB_OPERAND_RE.match(operand)
                if m:
                    if m.group(1) != name:
                        g["direct"].add(m.group(1))
                    # JMP to self: morestack re-entry, not a call edge.
                    continue
                if HEX_OPERAND_RE.match(operand):
                    tgt = int(operand, 16)
                    if g["addr_min"] <= tgt <= g["addr_max"]:
                        continue  # local branch
                    owner = addr_to_func.get(tgt)
                    if owner is not None and owner != name:
                        g["direct"].add(owner)  # tail transfer
                    elif owner == name:
                        continue
                    else:
                        g["unknown_jmp"].append(text)
                    continue
                if mnemonic == "JMP":
                    g["indirect"].append(text)  # JMP <register/memory>
                # A conditional jump with a non-numeric, non-symbol
                # operand does not occur in Go output; ignore others.
    return graph


def validate_trusted(graph):
    """Fail the whole run if the trusted set does not hold up."""
    problems = []
    for name in sorted(TRUSTED):
        targets = [f for f, g in graph.items() if name in g["direct"]]
        if name not in graph:
            if targets:
                problems.append(
                    f"trusted symbol {name} is called but has no "
                    f"recovered body")
            continue
        if name in TRUSTED_STACK:
            continue  # cut node, exempt by the stack rule
        g = graph[name]
        if g["indirect"]:
            problems.append(f"trusted leaf {name} has indirect edges: "
                            f"{g['indirect'][:2]}")
        if g["unknown_jmp"]:
            problems.append(f"trusted leaf {name} has unknown jumps: "
                            f"{g['unknown_jmp'][:2]}")
        outside = g["direct"] - TRUSTED
        if outside:
            problems.append(f"trusted leaf {name} calls outside the "
                            f"trusted set: {sorted(outside)}")
    return problems


def allocating_set(graph):
    """Functions that reach a mallocgc seed without crossing trusted."""
    reverse = defaultdict(set)
    for f, g in graph.items():
        for t in g["direct"]:
            reverse[t].add(f)
    seeds = [n for n in graph if ALLOC_SEED_RE.match(n)]
    allocating = set(seeds)
    dq = deque(seeds)
    while dq:
        cur = dq.popleft()
        for prev in reverse[cur]:
            if prev in TRUSTED or prev in allocating:
                continue
            allocating.add(prev)
            dq.append(prev)
    return allocating


def find_cycle(nodes, graph):
    """Kosaraju SCC over the visited subgraph; returns a cycle or None."""
    nodes = set(nodes)
    fwd = {n: [t for t in graph[n]["direct"] if t in nodes] for n in nodes}
    order = []
    seen = set()
    for start in nodes:
        if start in seen:
            continue
        stack = [(start, 0)]
        while stack:
            n, i = stack[-1]
            if i == 0:
                if n in seen:
                    stack.pop()
                    continue
                seen.add(n)
            if i < len(fwd[n]):
                stack[-1] = (n, i + 1)
                nxt = fwd[n][i]
                if nxt not in seen:
                    stack.append((nxt, 0))
            else:
                order.append(n)
                stack.pop()
    rev = defaultdict(list)
    for n in nodes:
        for t in fwd[n]:
            rev[t].append(n)
    assigned = set()
    for start in reversed(order):
        if start in assigned:
            continue
        comp = []
        stack = [start]
        assigned.add(start)
        while stack:
            n = stack.pop()
            comp.append(n)
            for t in rev[n]:
                if t not in assigned:
                    assigned.add(t)
                    stack.append(t)
        if len(comp) > 1:
            return sorted(comp)
        n = comp[0]
        if n in fwd[n]:
            return [n, n]  # self call: recursion
    return None


def certify(graph, allocating, entry):
    """Apply the frozen rule set to one entry point."""
    if entry not in graph:
        return {"entry": entry, "verdict": "REJECTED",
                "kind": "unknown entry", "witness": entry}
    visited = []
    seen = {entry}
    trusted_used = set()
    parent = {entry: None}
    dq = deque([entry])
    while dq:
        f = dq.popleft()
        if f not in graph:
            continue  # unknown symbol: reported by check 2, not expanded
        visited.append(f)
        for t in sorted(graph[f]["direct"]):
            if t in TRUSTED:
                trusted_used.add(t)
                continue
            if t not in seen:
                seen.add(t)
                parent[t] = f
                dq.append(t)
    visited_set = set(visited)

    def path_to(target):
        path = []
        n = target
        while n is not None:
            path.append(n)
            n = parent.get(n)
        return list(reversed(path))

    # Collect every rejection reason that applies, in the frozen
    # priority order. A certificate is refused if the list is
    # non-empty; reporting all reasons matters because a case can be
    # refused on independent grounds (SumRecursive is: see RESULTS).
    reasons = []

    # 1. Allocator reachability (witness: shortest path to a seed).
    seeds_hit = [f for f in visited if ALLOC_SEED_RE.match(f)]
    if seeds_hit:
        seed = min(seeds_hit, key=lambda s: len(path_to(s)))
        reasons.append({"kind": "allocator reachable",
                        "witness": " -> ".join(path_to(seed))})
    # 2. Indirect / unresolved edges and unknown symbols.
    for f in visited:
        g = graph[f]
        if g["indirect"]:
            reasons.append({"kind": "indirect call edge",
                            "witness": f"{f}: {g['indirect'][0]}"})
        if g["unknown_jmp"]:
            reasons.append({"kind": "unknown jump target",
                            "witness": f"{f}: {g['unknown_jmp'][0]}"})
        for t in sorted(g["direct"]):
            if t not in TRUSTED and t not in graph:
                reasons.append({"kind": "unknown symbol",
                                "witness": f"{f} -> {t} "
                                           f"(no recovered body)"})
    # 3. Cycle: stack growth no rule here can bound. Self-calls are
    # reported individually; any other SCC follows.
    self_cycles = [f for f in visited if f in graph[f]["direct"]]
    for f in self_cycles:
        reasons.append({"kind": "cycle in reachable set",
                        "witness": f"{f} -> {f}"})
    if not self_cycles:
        cycle = find_cycle(visited_set, graph)
        if cycle:
            reasons.append({"kind": "cycle in reachable set",
                            "witness": " -> ".join(cycle)})
    # 4. Unreviewed non-corpus symbols (first few, plus the count).
    unreviewed = [f for f in visited
                  if f != entry and not f.startswith("main.")]
    for f in unreviewed[:3]:
        reasons.append({"kind": "unreviewed symbol", "witness": f})
    if len(unreviewed) > 3:
        reasons.append({"kind": "unreviewed symbol",
                        "witness": f"... and {len(unreviewed) - 3} "
                                   f"more non-corpus symbols"})

    if reasons:
        return {"entry": entry, "verdict": "REJECTED",
                "kind": reasons[0]["kind"],
                "witness": reasons[0]["witness"],
                "reasons": reasons,
                "reached": sorted(visited_set),
                "trusted_used": sorted(trusted_used)}
    return {"entry": entry, "verdict": "CERTIFIED",
            "reasons": [],
            "reached": sorted(visited_set),
            "trusted_used": sorted(trusted_used)}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--go", default=os.environ.get("GO", "go"))
    ap.add_argument("--out", default=os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "build"))
    ap.add_argument("--entries", default=os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "entries.txt"))
    args = ap.parse_args()

    here = os.path.dirname(os.path.abspath(__file__))
    corpus_dir = os.path.join(here, "corpus")
    os.makedirs(args.out, exist_ok=True)

    version = run([args.go, "version"]).strip()
    print(f"toolchain: {version}")
    if PINNED_VERSION not in version or PINNED_TARGET not in version:
        print(f"ABORT: pinned toolchain is {PINNED_VERSION} "
              f"{PINNED_TARGET}, got: {version}")
        return 2

    bin1 = os.path.join(args.out, "corpus")
    bin2 = os.path.join(args.out, "corpus-rebuild")
    digest1 = build_corpus(args.go, corpus_dir, bin1)
    digest2 = build_corpus(args.go, corpus_dir, bin2)
    print(f"build 1 sha256: {digest1}")
    print(f"build 2 sha256: {digest2}")
    if digest1 != digest2:
        print("ABORT: rebuilds are not byte-identical; no certificate "
              "means anything without a pinned artifact.")
        return 2

    addrs = parse_nm(args.go, bin1)
    graph = parse_objdump(args.go, bin1, addrs)
    print(f"recovered {len(graph)} function bodies")

    problems = validate_trusted(graph)
    if problems:
        print("RULE SET REJECTS ITSELF (trusted set does not hold):")
        for p in problems:
            print(f"  - {p}")
        return 2

    allocating = allocating_set(graph)
    entries = [ln.strip() for ln in open(args.entries)
               if ln.strip() and not ln.startswith("#")]
    verdicts = []
    for entry in entries:
        v = certify(graph, allocating, entry)
        v["binary_sha256"] = digest1
        verdicts.append(v)
        line = f"{entry}: {v['verdict']}"
        if v["verdict"] == "CERTIFIED":
            line += (f" (reached {len(v['reached'])}: "
                     f"{', '.join(v['reached'])}; trusted: "
                     f"{', '.join(v['trusted_used']) or 'none'})")
        else:
            line += f" [{v['kind']}] witness: {v['witness']}"
            if len(v["reasons"]) > 1:
                line += f" (+{len(v['reasons']) - 1} more reason(s))"
        print(line)

    with open(os.path.join(args.out, "verdicts.json"), "w") as fh:
        json.dump({"toolchain": version, "binary_sha256": digest1,
                   "rebuild_sha256": digest2, "verdicts": verdicts},
                  fh, indent=1)
    serial = {name: {"direct": sorted(g["direct"]),
                     "indirect": g["indirect"],
                     "unknown_jmp": g["unknown_jmp"],
                     "addr_min": g["addr_min"], "addr_max": g["addr_max"]}
              for name, g in graph.items()}
    with open(os.path.join(args.out, "graph.json"), "w") as fh:
        json.dump(serial, fh)
    return 0


if __name__ == "__main__":
    sys.exit(main())
