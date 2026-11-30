#!/usr/bin/env python3
"""witness_model.py - executable model of the mutex-category gradual
ownership witness proposed in issue #4899.

Reads real .hy sources, finds managed(..., "mutex", ...) frontiers,
extracts managed bindings / guard mutexes / task spawns / lock /
unlock / mutation / escape ops with a narrow line-based reader for
the corpus idiom, and simulates task interleavings against the
witness contract:

  R1 (lockset): a mutation of a managed binding is legal only while
      the mutating task holds that binding's guard mutex.
  R2 (owner epoch): after the frontier exits, any mutation of a
      managed binding is a violation.
  R3 (escape seal): a reference stashed outside the block is
      tracked; mutating through it after exit is an R2 violation
      that names the escape site.

Every violation blames the file:line of the managed declaration.
Categories other than "mutex" are DECLINED (not measured).

Python 3 standard library only. See README.md for scope and limits.
"""

import json
import re
import sys
import time
from pathlib import Path

LOOP_UNROLL = 2
SCHEDULES = ("seq", "rev", "rr")

MANAGED_RE = re.compile(r'managed\("([^"]*)",\s*"([^"]*)",\s*"([^"]*)"\)')
FN_RE = re.compile(r"^\s*fn\s+(\w+)\(([^)]*)\)")
STRUCT_RE = re.compile(r"^\s*struct\s+(\w+)\s*\{")
VAR_RE = re.compile(r"^\s*var\s+(\w+)\b")
BINDING_RE = re.compile(r"^\s*(\w+)\s*:=\s*(map\[|(\w+)\s*\{\})")
SPAWN_RE = re.compile(r"\btask\s+(\w+)\((.*)\)")
LOCK_RE = re.compile(r"\b(\w+)\.(\w+)\.lock\(\)")
UNLOCK_RE = re.compile(r"\b(\w+)\.(\w+)\.unlock\(\)")
MUT_FIELD_RE = re.compile(r"\b(\w+)\.(\w+)\s*(\+\+|--|=(?!=))")
MUT_INDEX_RE = re.compile(r"\b(\w+)\[[^\]]*\]\s*(\+\+|--|=(?!=))")
ESCAPE_RE = re.compile(r"^\s*(\w+)\s*(?<![:=])=(?!=)\s*&?\s*(\w+)\s*$")
CONST_RE = re.compile(r"^\s*const\s+(\w+)\s*=\s*(\d+)")
FOR_RANGE_RE = re.compile(r"^\s*for\s+\w+\s+in\s+0\.\.(\w+)\s*\{\s*$")
FOR_RE = re.compile(r"^\s*for\b.*\{\s*$")


def mask_source(src):
    """Blank comments and string literals, preserving length/newlines."""
    out = []
    i, n = 0, len(src)
    while i < n:
        ch = src[i]
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            while i < n and src[i] != "\n":
                out.append(" ")
                i += 1
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            out.append("  ")
            i += 2
            while i < n and not (src[i] == "*" and i + 1 < n and src[i + 1] == "/"):
                out.append("\n" if src[i] == "\n" else " ")
                i += 1
            if i < n:
                out.append("  ")
                i += 2
            continue
        if ch == '"' or ch == "`":
            quote = ch
            out.append(" ")
            i += 1
            while i < n and src[i] != quote:
                if quote == '"' and src[i] == "\\" and i + 1 < n:
                    out.append("  ")
                    i += 2
                    continue
                out.append("\n" if src[i] == "\n" else " ")
                i += 1
            if i < n:
                out.append(" ")
                i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def span_from(masked_lines, start):
    """Brace-count from line `start` (0-based) to its matching close."""
    depth = 0
    seen = False
    for i in range(start, len(masked_lines)):
        depth += masked_lines[i].count("{") - masked_lines[i].count("}")
        if "{" in masked_lines[i]:
            seen = True
        if seen and depth == 0:
            return i
    return len(masked_lines) - 1


def split_args(text):
    args, depth, cur = [], 0, ""
    for ch in text:
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        if ch == "," and depth == 0:
            args.append(cur)
            cur = ""
        else:
            cur += ch
    if cur.strip():
        args.append(cur)
    return [a.strip() for a in args]


class Op:
    def __init__(self, kind, task, line, binding=None, mutex=None,
                 via_alias=False, loop_group=None):
        self.kind = kind
        self.task = task
        self.line = line
        self.binding = binding
        self.mutex = mutex
        self.via_alias = via_alias
        self.loop_group = loop_group

    def __repr__(self):
        return f"Op({self.kind},task={self.task},line={self.line},b={self.binding},m={self.mutex})"


class Program:
    def __init__(self, path):
        self.path = Path(path)
        self.src = self.path.read_text()
        self.raw_lines = self.src.splitlines()
        self.masked_lines = mask_source(self.src).splitlines()
        self.functions = {}   # name -> {params, start, end}
        self.structs = {}     # name -> [mutex field names]
        self.consts = {}      # name -> int value
        self.blocks = []      # managed blocks
        self._parse()

    def _parse(self):
        ml = self.masked_lines
        for i, line in enumerate(ml):
            m = FN_RE.match(line)
            if m:
                params = []
                if m.group(2).strip():
                    for p in split_args(m.group(2)):
                        params.append(p.split()[0])
                self.functions[m.group(1)] = {
                    "params": params, "start": i, "end": span_from(ml, i)}
            c = CONST_RE.match(line)
            if c:
                self.consts[c.group(1)] = int(c.group(2))
            s = STRUCT_RE.match(line)
            if s:
                end = span_from(ml, i)
                fields = []
                for j in range(i + 1, end):
                    fm = re.match(r"^\s*(\w+)\s+(\S+)", ml[j])
                    if fm and fm.group(2) == "sync.mutex":
                        fields.append(fm.group(1))
                self.structs[s.group(1)] = fields
        # managed blocks: regex on raw lines, verified against masked
        # lines so comment mentions of managed(...) do not count.
        for i, raw in enumerate(self.raw_lines):
            for m in MANAGED_RE.finditer(raw):
                if self.masked_lines[i][m.start():m.start() + 7] != "managed":
                    continue
                self.blocks.append({
                    "line": i + 1,
                    "reason": m.group(1),
                    "category": m.group(2),
                    "ticket": m.group(3),
                    "start": i,
                    "end": span_from(ml, i),
                })

    # -- extraction helpers -------------------------------------------

    def _resolve(self, var, param_map, aliases):
        """Map a variable (param, local, or alias) to a binding name."""
        if var in param_map:
            return param_map[var]
        if var in aliases:
            return aliases[var]
        return var  # may itself be a binding; caller checks membership

    def _ops_in(self, start, end, task, param_map, bindings, aliases,
                loop_unroll=True):
        """Extract lock/unlock/mutate/escape ops in a line range."""
        ml = self.masked_lines
        # for-loop spans for group unrolling
        loop_spans = []
        for i in range(start, end + 1):
            if FOR_RE.match(ml[i]):
                loop_spans.append((i, span_from(ml, i)))

        def loop_group_of(idx):
            best = None
            for k, (s, e) in enumerate(loop_spans):
                if s < idx <= e:
                    best = k
            return best

        ops = []
        for i in range(start, end + 1):
            line = ml[i]
            lineno = i + 1
            g = loop_group_of(i)
            for m in LOCK_RE.finditer(line):
                b = self._resolve(m.group(1), param_map, aliases)
                if b in bindings:
                    ops.append(Op("lock", task, lineno, binding=b,
                                  mutex=f"{b}.{m.group(2)}", loop_group=g))
            for m in UNLOCK_RE.finditer(line):
                b = self._resolve(m.group(1), param_map, aliases)
                if b in bindings:
                    ops.append(Op("unlock", task, lineno, binding=b,
                                  mutex=f"{b}.{m.group(2)}", loop_group=g))
            for m in MUT_FIELD_RE.finditer(line):
                b = self._resolve(m.group(1), param_map, aliases)
                if b in bindings:
                    ops.append(Op("mutate", task, lineno, binding=b,
                                  via_alias=(m.group(1) in aliases),
                                  loop_group=g))
            for m in MUT_INDEX_RE.finditer(line):
                b = self._resolve(m.group(1), param_map, aliases)
                if b in bindings:
                    ops.append(Op("mutate", task, lineno, binding=b,
                                  via_alias=(m.group(1) in aliases),
                                  loop_group=g))
        if loop_unroll:
            ops = self._unroll(ops)
        return ops

    @staticmethod
    def _unroll(ops):
        out = []
        i = 0
        while i < len(ops):
            g = ops[i].loop_group
            if g is None:
                out.append(ops[i])
                i += 1
            else:
                j = i
                group = []
                while j < len(ops) and ops[j].loop_group == g:
                    group.append(ops[j])
                    j += 1
                out.extend(group * LOOP_UNROLL)
                i = j
        return out


class BlockAnalysis:
    def __init__(self, program, block):
        self.program = program
        self.block = block
        self.bindings = {}    # name -> {kind, guard}
        self.aliases = {}     # alias var -> binding name
        self.violations = []
        self.guarded_mutations = 0
        self.witness_ops = 0
        self.verdict = None
        self.schedule_sets_equal = None
        self._extract()
        self._run()

    def _extract(self):
        prog, blk = self.program, self.block
        ml = prog.masked_lines
        main = prog.functions.get("main", {"start": 0, "end": len(ml) - 1})
        # outer names: top-level vars + main locals declared before block
        outer = set()
        for i, line in enumerate(ml):
            if VAR_RE.match(line) and not any(
                    f["start"] <= i <= f["end"] for f in prog.functions.values()):
                outer.add(VAR_RE.match(line).group(1))
        for i in range(main["start"], blk["start"]):
            m = re.match(r"^\s*(\w+)\s*:=", ml[i])
            if m:
                outer.add(m.group(1))
        # bindings declared inside the block
        for i in range(blk["start"], blk["end"] + 1):
            m = BINDING_RE.match(ml[i])
            if m:
                name = m.group(1)
                if m.group(2).startswith("map["):
                    self.bindings[name] = {"kind": "map", "guard": None}
                else:
                    struct_name = m.group(3)
                    mutex_fields = prog.structs.get(struct_name, [])
                    guard = f"{name}.{mutex_fields[0]}" if mutex_fields else None
                    self.bindings[name] = {"kind": "struct", "guard": guard}
        # escapes: outer var assigned a binding inside the block
        self.escape_sites = {}
        for i in range(blk["start"], blk["end"] + 1):
            if ":=" in ml[i]:
                continue
            m = ESCAPE_RE.match(ml[i])
            if m and m.group(1) in outer and m.group(2) in self.bindings:
                self.aliases[m.group(1)] = m.group(2)
                self.escape_sites[m.group(1)] = i + 1
        # main in-block ops (excluding spawn lines) + spawns
        self.main_ops = []
        self.tasks = []       # (instance_name, [ops])
        spawn_count = {}
        # spawn sites inside a `for i in 0..N` loop replicate N times
        main_loops = []
        for i in range(blk["start"], blk["end"] + 1):
            fm = FOR_RANGE_RE.match(ml[i])
            if fm:
                bound = fm.group(1)
                trips = prog.consts.get(bound)
                if trips is None and bound.isdigit():
                    trips = int(bound)
                main_loops.append((i, span_from(ml, i), trips))

        def trip_count(idx):
            for s, e, trips in main_loops:
                if s < idx <= e and trips:
                    return trips
            return 1

        for i in range(blk["start"], blk["end"] + 1):
            sm = SPAWN_RE.search(ml[i])
            if sm:
                callee = sm.group(1)
                args = split_args(sm.group(2))
                fn = prog.functions.get(callee)
                if fn is None:
                    continue
                param_map = {}
                for pos, arg in enumerate(args):
                    a = arg
                    if a.startswith("move "):
                        a = a[5:]
                    a = a.lstrip("&")
                    if a in self.bindings and pos < len(fn["params"]):
                        param_map[fn["params"][pos]] = a
                for _ in range(trip_count(i)):
                    k = spawn_count.get(callee, 0)
                    spawn_count[callee] = k + 1
                    inst = f"{callee}#{k}"
                    ops = prog._ops_in(fn["start"], fn["end"], inst,
                                       param_map, self.bindings, self.aliases)
                    self.tasks.append((inst, ops))
                self.main_ops.append(Op("spawn", "main", i + 1))
            elif ESCAPE_RE.match(ml[i]) and self._is_escape_line(i):
                lhs = ESCAPE_RE.match(ml[i]).group(1)
                self.main_ops.append(Op("escape", "main", i + 1,
                                        binding=self.aliases.get(lhs)))
        # main's own non-spawn ops inside the block
        own = prog._ops_in(blk["start"], blk["end"], "main", {},
                           self.bindings, self.aliases)
        # merge own ops and spawn/escape markers in line order
        merged = []
        markers = {op.line: op for op in self.main_ops}
        own_by_line = {}
        for op in own:
            own_by_line.setdefault(op.line, []).append(op)
        for ln in sorted(set(markers) | set(own_by_line)):
            if ln in markers:
                merged.append(markers[ln])
            merged.extend(own_by_line.get(ln, []))
        self.main_ops = merged
        # post-block main ops
        self.post_ops = prog._ops_in(blk["end"] + 1, main["end"], "main",
                                     {}, self.bindings, self.aliases,
                                     loop_unroll=False)

    def _is_escape_line(self, i):
        m = ESCAPE_RE.match(self.program.masked_lines[i])
        return bool(m and m.group(1) in self.aliases)

    # -- simulation ----------------------------------------------------

    def _stream(self, schedule):
        prefix, suffix = [], []
        seen_spawn = False
        for op in self.main_ops:
            if op.kind == "spawn":
                seen_spawn = True
                continue
            (suffix if seen_spawn else prefix).append(op)
        if schedule == "seq":
            task_ops = [op for _, ops in self.tasks for op in ops]
        elif schedule == "rev":
            task_ops = [op for _, ops in reversed(self.tasks) for op in ops]
        else:  # rr: round-robin across task op lists
            task_ops = []
            lists = [ops for _, ops in self.tasks]
            idx = 0
            while any(idx < len(l) for l in lists):
                for l in lists:
                    if idx < len(l):
                        task_ops.append(l[idx])
                idx += 1
        stream = prefix + task_ops + suffix
        stream.append(Op("exit", "main", self.block["end"] + 1))
        stream.extend(self.post_ops)
        return stream

    def _simulate(self, stream):
        held = {}
        exited = False
        violations = []
        guarded = 0
        witness_ops = 0
        for op in stream:
            if op.kind == "exit":
                exited = True
                witness_ops += len(self.bindings)  # epoch bump per binding
                continue
            if op.kind == "spawn":
                continue
            if op.kind == "escape":
                witness_ops += 1
                continue
            held.setdefault(op.task, set())
            if op.kind == "lock":
                held[op.task].add(op.mutex)
                witness_ops += 1
            elif op.kind == "unlock":
                held[op.task].discard(op.mutex)
                witness_ops += 1
            elif op.kind == "mutate":
                witness_ops += 3  # held check + epoch check + counter
                guard = self.bindings[op.binding]["guard"]
                if exited:
                    violations.append({
                        "rule": "R2-post-exit",
                        "binding": op.binding,
                        "op_line": op.line,
                        "task": op.task,
                        "via_alias": op.via_alias,
                        "escape_line": self.escape_sites.get(
                            self._alias_of(op), None) if op.via_alias else None,
                        "blame": f"{self.program.path}:{self.block['line']}",
                    })
                elif guard is None or guard not in held[op.task]:
                    violations.append({
                        "rule": "R1-unguarded",
                        "binding": op.binding,
                        "op_line": op.line,
                        "task": op.task,
                        "guard": guard,
                        "held": sorted(held[op.task]),
                        "blame": f"{self.program.path}:{self.block['line']}",
                    })
                else:
                    guarded += 1
        return violations, guarded, witness_ops

    def _alias_of(self, op):
        for alias, binding in self.aliases.items():
            if binding == op.binding:
                return alias
        return None

    def _run(self):
        if self.block["category"] != "mutex":
            self.verdict = "DECLINED"
            return
        sets = []
        for sched in SCHEDULES:
            v, g, w = self._simulate(self._stream(sched))
            sets.append({(x["rule"], x["binding"], x["op_line"]) for x in v})
            if sched == "seq":
                self.violations, self.guarded_mutations, self.witness_ops = v, g, w
        self.schedule_sets_equal = all(s == sets[0] for s in sets)
        self.verdict = "VIOLATIONS" if self.violations else "CLEAN"


def analyze(path):
    prog = Program(path)
    return prog, [BlockAnalysis(prog, b) for b in prog.blocks]


def lower(path, witnesses):
    """Lowered op stream for Gate 1: base ops, plus witness markers
    when witnesses are on. A program with no managed block lowers
    identically either way."""
    prog = Program(path)
    if not prog.blocks:
        main = prog.functions.get("main")
        ops = []
        if main:
            for i in range(main["start"], main["end"] + 1):
                line = prog.masked_lines[i]
                if SPAWN_RE.search(line):
                    ops.append(f"spawn@{i + 1}")
                elif "<-" in line and "make(" not in line:
                    ops.append(f"chanop@{i + 1}")
        return ops
    _, analyses = analyze(path)
    a = analyses[0]
    stream = a._stream("seq")
    out = [f"{op.kind}@{op.line}" for op in stream if op.kind != "exit"]
    if witnesses and a.block["category"] == "mutex":
        out.extend(["witness:bookkeeping"] * a.witness_ops)
    return out


def bench(n=200_000):
    """Python proxy for the guard's per-mutation bookkeeping cost.
    NOT the Gate 1 Go measurement - see README.md."""
    d = {"x": 0}
    t0 = time.perf_counter()
    for _ in range(n):
        d["x"] += 1
    t1 = time.perf_counter()
    held = {"guard.mu"}
    guard, epoch, current, count = "guard.mu", 0, 0, 0
    for _ in range(n):
        ok = guard in held          # held-set check
        ok = ok and epoch == current  # epoch check
        count += 1                  # witness counter
        d["x"] += 1
    t2 = time.perf_counter()
    raw = (t1 - t0) / n * 1e9
    guarded = (t2 - t1) / n * 1e9
    print(f"bench (Python proxy, NOT the Gate 1 Go number): "
          f"raw mutation {raw:.1f} ns/op, guarded {guarded:.1f} ns/op, "
          f"bookkeeping adds {guarded - raw:.1f} ns/op "
          f"({(guarded / raw - 1) * 100:.0f}% on this Python micro-op)")
    print("The <25% Gate 1 leg is a Go wall-clock claim about hy-emit "
          "output; it is NOT MEASURED by this spike.")


def main(argv):
    spike_dir = Path(__file__).resolve().parent
    repo = spike_dir.parents[1]
    if "--bench" in argv:
        bench()
        return 0
    files = [
        repo / "tests/checker-corpus/02-shared-map-managed.hy",
        repo / "tests/checker-corpus/18-pool-shared-struct-managed.hy",
        spike_dir / "fixtures/fx1-wrong-mutex.hy",
        spike_dir / "fixtures/fx2-escaped-after-exit.hy",
        spike_dir / "fixtures/fx3-actor-two-tokens.hy",
    ]
    as_json = "--json" in argv
    report = []
    for f in files:
        prog, analyses = analyze(f)
        for a in analyses:
            rel = f.relative_to(repo) if f.is_relative_to(repo) else f.name
            entry = {
                "file": str(rel),
                "block": f"{rel}:{a.block['line']}",
                "category": a.block["category"],
                "ticket": a.block["ticket"],
                "verdict": a.verdict,
                "violations": a.violations,
                "guarded_mutations": a.guarded_mutations,
                "witness_ops": a.witness_ops,
                "schedules_checked": len(SCHEDULES),
                "schedule_violation_sets_equal": a.schedule_sets_equal,
            }
            report.append(entry)
            if not as_json:
                print(f"{rel}:{a.block['line']} managed "
                      f"\"{a.block['category']}\" ticket {a.block['ticket']} "
                      f"-> {a.verdict} (guarded mutations: "
                      f"{a.guarded_mutations}, witness ops: {a.witness_ops}, "
                      f"schedules: {len(SCHEDULES)}, violation sets equal: "
                      f"{a.schedule_sets_equal})")
                for v in a.violations:
                    print(f"  {v['rule']}: mutation of {v['binding']} at "
                          f"line {v['op_line']} (task {v['task']}) "
                          f"blames {v['blame']}")
    if as_json:
        print(json.dumps({"files": report}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
