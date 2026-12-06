#!/usr/bin/env python3
"""W-5091 reference model: defaultability plus definite initialization.

This is an isolated feasibility spike for
https://github.com/limitlessprojects/Go-Hybrid/issues/5091.  It deliberately
does not modify the Hybrid compiler.  The model has three executable layers:

1. a structural defaultability judgment, including named recursive types;
2. a path-sensitive definite-initialization analysis over a small typed AST;
3. a deterministic generator, exhaustive path oracle, and live-Go emitter.

The admitted AST fragment is intentionally small: map-valued bindings, explicit
construction, reads/writes, nested conditionals, early returns, and loops.  A
map write is the runtime canary because writing to an uninitialized map panics
in Go.  The emitter never inserts N5's auto-allocation prelude.
"""

from __future__ import annotations

import argparse
import itertools
import json
import random
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterable, Mapping, Sequence


# ---------------------------------------------------------------------------
# Types and defaultability


@dataclass(frozen=True)
class HType:
    """A compact structural type descriptor.

    ``kind`` is one of the lowercase tags handled by ``is_defaultable``.
    Named types are resolved through a separate definition table.
    """

    kind: str
    children: tuple["HType", ...] = ()
    fields: tuple[tuple[str, "HType"], ...] = ()
    size: int | None = None
    name: str | None = None


def primitive() -> HType:
    return HType("primitive")


def option_ty(inner: HType) -> HType:
    return HType("option", (inner,))


def slice_ty(inner: HType) -> HType:
    return HType("slice", (inner,))


def array_ty(size: int, inner: HType) -> HType:
    return HType("array", (inner,), size=size)


def struct_ty(fields: Mapping[str, HType]) -> HType:
    return HType("struct", fields=tuple(fields.items()))


def enum_ty(payload_free: bool) -> HType:
    return HType("enum", size=1 if payload_free else 0)


def map_ty() -> HType:
    return HType("map")


def function_ty() -> HType:
    return HType("function")


def interface_ty() -> HType:
    return HType("interface")


def channel_ty(inner: HType = primitive()) -> HType:
    return HType("channel", (inner,))


def named_ty(name: str) -> HType:
    return HType("named", name=name)


def is_defaultable(
    ty: HType,
    definitions: Mapping[str, HType] | None = None,
    *,
    chan_defaultable: bool = True,
    visiting: frozenset[str] = frozenset(),
) -> bool:
    """Return whether ``ty`` has a value the compiler may synthesize.

    ``option`` and slices are defaultable without consulting their element:
    their default value contains no element.  Arrays of length zero likewise
    need no element.  A named cycle is accepted only when a defaultable
    constructor terminates the recursion (for example ``struct node { next:
    option[node] }``).
    """

    definitions = definitions or {}
    kind = ty.kind

    if kind == "primitive":
        return True
    if kind == "option":
        return True
    if kind == "slice":
        return True
    if kind == "array":
        if ty.size is None or ty.size < 0:
            raise ValueError("array length must be non-negative")
        return ty.size == 0 or is_defaultable(
            ty.children[0], definitions, chan_defaultable=chan_defaultable, visiting=visiting
        )
    if kind == "struct":
        return all(
            is_defaultable(field_ty, definitions, chan_defaultable=chan_defaultable, visiting=visiting)
            for _, field_ty in ty.fields
        )
    if kind == "enum":
        return ty.size == 1
    if kind in {"map", "function", "interface"}:
        return False
    if kind == "channel":
        # #5091 leaves the channel row open.  Preserve Go's useful zero channel
        # by default, while making the alternative measurable.
        return chan_defaultable
    if kind == "named":
        if not ty.name or ty.name not in definitions:
            raise KeyError(f"unknown named type {ty.name!r}")
        if ty.name in visiting:
            return False
        return is_defaultable(
            definitions[ty.name],
            definitions,
            chan_defaultable=chan_defaultable,
            visiting=visiting | {ty.name},
        )
    raise ValueError(f"unsupported type kind {kind!r}")


# ---------------------------------------------------------------------------
# Small typed AST


@dataclass(frozen=True)
class Stmt:
    kind: str
    name: str = ""
    typ: HType | None = None
    initialized: bool = False
    uses: tuple[str, ...] = ()
    body: tuple["Stmt", ...] = ()
    else_body: tuple["Stmt", ...] = ()
    cond_id: int = -1
    loop_id: int = -1


def decl(name: str, typ: HType, *, initialized: bool = False) -> Stmt:
    return Stmt("decl", name=name, typ=typ, initialized=initialized)


def assign(name: str, *, uses: Iterable[str] = ()) -> Stmt:
    return Stmt("assign", name=name, uses=tuple(uses))


def use(*names: str) -> Stmt:
    return Stmt("use", uses=tuple(names))


def if_(
    cond_id: int,
    then_body: Sequence[Stmt],
    else_body: Sequence[Stmt],
    *,
    uses: Iterable[str] = (),
) -> Stmt:
    return Stmt(
        "if",
        uses=tuple(uses),
        body=tuple(then_body),
        else_body=tuple(else_body),
        cond_id=cond_id,
    )


def while_(
    loop_id: int,
    body: Sequence[Stmt],
    *,
    uses: Iterable[str] = (),
) -> Stmt:
    return Stmt("while", uses=tuple(uses), body=tuple(body), loop_id=loop_id)


def return_(*names: str) -> Stmt:
    return Stmt("return", uses=tuple(names))


@dataclass(frozen=True)
class Diagnostic:
    code: str
    message: str
    path: tuple[int, ...]


@dataclass(frozen=True)
class AnalysisResult:
    accepted: bool
    diagnostics: tuple[Diagnostic, ...]


InitState = frozenset[str]


@dataclass
class DefiniteInitializationAnalyzer:
    """Path-sensitive definite-initialization analysis for the spike AST.

    A state is the set of bindings definitely initialized on one reachable
    path.  Keeping a set of states (rather than one may-initialized state) is
    how a branch join intersects the definite-initialization facts.

    ``mutation`` is test-only.  It lets the mutation tests demonstrate that the
    branch-join and loop-fixed-point rules are load-bearing; production calls
    leave it as ``None``.
    """

    types: Mapping[str, HType]
    definitions: Mapping[str, HType] | None = None
    chan_defaultable: bool = True
    mutation: str | None = None

    def analyze(self, program: Sequence[Stmt]) -> AnalysisResult:
        exits, diagnostics = self._block(program, {frozenset()}, ())
        del exits
        return AnalysisResult(not diagnostics, tuple(diagnostics))

    def _check_uses(
        self,
        states: set[InitState],
        names: Sequence[str],
        path: tuple[int, ...],
        diagnostics: list[Diagnostic],
    ) -> None:
        for name in names:
            if name not in self.types:
                diagnostics.append(Diagnostic("W5091_UNKNOWN", f"unknown binding {name!r}", path))
                continue
            if any(name not in state for state in states):
                diagnostics.append(
                    Diagnostic(
                        "W5091_USE_BEFORE_INIT",
                        f"binding {name!r} is not definitely initialized on every path",
                        path,
                    )
                )

    @staticmethod
    def _merge_mutation(states: set[InitState]) -> set[InitState]:
        if not states:
            return set()
        merged: set[str] = set()
        for state in states:
            merged.update(state)
        return {frozenset(merged)}

    def _block(
        self,
        statements: Sequence[Stmt],
        entry_states: set[InitState],
        base_path: tuple[int, ...],
    ) -> tuple[set[InitState], list[Diagnostic]]:
        states = set(entry_states)
        diagnostics: list[Diagnostic] = []

        for index, statement in enumerate(statements):
            if not states:
                break
            path = base_path + (index,)

            if statement.uses:
                self._check_uses(states, statement.uses, path, diagnostics)

            if statement.kind == "decl":
                if statement.typ is None:
                    raise ValueError("declaration is missing a type")
                if statement.initialized or is_defaultable(
                    statement.typ,
                    self.definitions,
                    chan_defaultable=self.chan_defaultable,
                ):
                    states = {state | {statement.name} for state in states}

            elif statement.kind == "assign":
                if statement.name not in self.types:
                    diagnostics.append(
                        Diagnostic("W5091_UNKNOWN", f"assignment to unknown binding {statement.name!r}", path)
                    )
                else:
                    states = {state | {statement.name} for state in states}

            elif statement.kind == "use":
                # The use check above is the complete semantics for a probe.
                pass

            elif statement.kind == "if":
                then_exits, then_diags = self._block(statement.body, set(states), path + (0,))
                else_exits, else_diags = self._block(statement.else_body, set(states), path + (1,))
                diagnostics.extend(then_diags)
                diagnostics.extend(else_diags)
                states = then_exits | else_exits
                if self.mutation == "branch_union":
                    states = self._merge_mutation(states)

            elif statement.kind == "while":
                if self.mutation == "loop_at_least_once":
                    # Incorrectly assume every loop executes at least once.
                    body_exits, body_diags = self._block(statement.body, set(states), path + (0,))
                    diagnostics.extend(body_diags)
                    states = body_exits
                    continue

                header_states = set(states)
                while True:
                    body_exits, body_diags = self._block(statement.body, set(header_states), path + (0,))
                    next_states = header_states | body_exits
                    if self.mutation == "loop_once" and body_diags:
                        diagnostics.extend(body_diags)
                        states = next_states
                        break
                    if next_states == header_states:
                        diagnostics.extend(body_diags)
                        states = next_states
                        break
                    header_states = next_states

            elif statement.kind == "return":
                states = set()

            else:
                raise ValueError(f"unsupported statement kind {statement.kind!r}")

            if self.mutation == "skip_use_check" and statement.kind == "use":
                # No effect: this intentionally documents that the targeted
                # mutation is implemented by the test calling _check_uses off.
                pass

        return states, diagnostics


def analyze(program: Sequence[Stmt], types: Mapping[str, HType]) -> AnalysisResult:
    return DefiniteInitializationAnalyzer(types).analyze(program)


# ---------------------------------------------------------------------------
# Concrete exhaustive oracle


def max_condition_id(program: Sequence[Stmt]) -> int:
    highest = -1
    for stmt in program:
        if stmt.cond_id >= 0:
            highest = max(highest, stmt.cond_id)
        highest = max(highest, max_condition_id(stmt.body), max_condition_id(stmt.else_body))
    return highest


def max_loop_id(program: Sequence[Stmt]) -> int:
    highest = -1
    for stmt in program:
        if stmt.loop_id >= 0:
            highest = max(highest, stmt.loop_id)
        highest = max(highest, max_loop_id(stmt.body), max_loop_id(stmt.else_body))
    return highest


@dataclass
class RunOutcome:
    safe: bool
    reached_end: bool
    initialized: InitState


def _concrete_block(
    program: Sequence[Stmt],
    initialized: InitState,
    branch_bits: Sequence[bool],
    trip_counts: Mapping[int, int],
    types: Mapping[str, HType],
    definitions: Mapping[str, HType] | None,
    *,
    chan_defaultable: bool,
) -> RunOutcome:
    state = set(initialized)

    for stmt in program:
        if any(name not in state for name in stmt.uses):
            return RunOutcome(False, False, frozenset(state))

        if stmt.kind == "decl":
            if stmt.typ is None:
                raise ValueError("declaration is missing a type")
            if stmt.initialized or is_defaultable(
                stmt.typ, definitions, chan_defaultable=chan_defaultable
            ):
                state.add(stmt.name)
        elif stmt.kind == "assign":
            state.add(stmt.name)
        elif stmt.kind == "use":
            pass
        elif stmt.kind == "if":
            branch = stmt.body if branch_bits[stmt.cond_id] else stmt.else_body
            outcome = _concrete_block(
                branch,
                frozenset(state),
                branch_bits,
                trip_counts,
                types,
                definitions,
                chan_defaultable=chan_defaultable,
            )
            if not outcome.safe:
                return outcome
            if not outcome.reached_end:
                return outcome
            state = set(outcome.initialized)
        elif stmt.kind == "while":
            for _ in range(trip_counts[stmt.loop_id]):
                outcome = _concrete_block(
                    stmt.body,
                    frozenset(state),
                    branch_bits,
                    trip_counts,
                    types,
                    definitions,
                    chan_defaultable=chan_defaultable,
                )
                if not outcome.safe:
                    return outcome
                if not outcome.reached_end:
                    return outcome
                state = set(outcome.initialized)
        elif stmt.kind == "return":
            return RunOutcome(True, False, frozenset(state))
        else:
            raise ValueError(f"unsupported statement kind {stmt.kind!r}")

    return RunOutcome(True, True, frozenset(state))


@dataclass(frozen=True)
class OracleResult:
    accepted: bool
    checked_paths: int
    unsafe_paths: int


def exhaustive_oracle(
    program: Sequence[Stmt],
    types: Mapping[str, HType],
    *,
    max_trip_count: int = 4,
) -> OracleResult:
    """Execute all condition and bounded-loop combinations.

    Initialization facts are monotone: a nondefaultable binding never becomes
    uninitialized again.  With V bindings, exploring V+1 loop trips reaches the
    finite-state closure even when the loop body has nested conditionals.
    """

    cond_count = max_condition_id(program) + 1
    loop_count = max_loop_id(program) + 1
    checked = 0
    unsafe = 0
    trip_range = range(max_trip_count + 1)

    for bits in itertools.product((False, True), repeat=cond_count):
        for trips in itertools.product(trip_range, repeat=loop_count):
            trip_map = {index: trips[index] for index in range(loop_count)}
            outcome = _concrete_block(
                program,
                frozenset(),
                bits,
                trip_map,
                types,
                None,
                chan_defaultable=True,
            )
            checked += 1
            if not outcome.safe:
                unsafe += 1

    return OracleResult(unsafe == 0, checked, unsafe)


# ---------------------------------------------------------------------------
# Deterministic random program generator


@dataclass
class GeneratedProgram:
    seed: int
    statements: tuple[Stmt, ...]
    types: Mapping[str, HType]


def generate_program(seed: int, *, max_trip_sites: int = 1) -> GeneratedProgram:
    rng = random.Random(seed)
    variable_count = rng.choice((1, 2, 2, 3))
    variables = tuple(f"m{index}" for index in range(variable_count))
    types = {name: map_ty() for name in variables}
    statements: list[Stmt] = []
    counters = {"if": 0, "loop": 0}

    for name in variables:
        statements.append(decl(name, map_ty(), initialized=rng.random() < 0.42))

    def pick_var() -> str:
        return rng.choice(variables)

    def gen_block(depth: int, count: int) -> list[Stmt]:
        block: list[Stmt] = []
        for _ in range(count):
            choices = [0, 1, 1, 2, 3]
            kind = rng.choice(choices)
            if kind == 0:
                block.append(assign(pick_var()))
            elif kind == 1:
                # Reading a map without writing is safe in Go even when nil, so
                # the probe deliberately writes.
                block.append(use(pick_var()))
            elif kind == 2 and depth < 2 and counters["if"] < 6:
                cond_id = counters["if"]
                counters["if"] += 1
                left_count = rng.randint(0, 2)
                right_count = rng.randint(0, 2)
                block.append(
                    if_(
                        cond_id,
                        gen_block(depth + 1, left_count),
                        gen_block(depth + 1, right_count),
                    )
                )
            elif kind == 3 and depth < 2 and counters["loop"] < max_trip_sites:
                loop_id = counters["loop"]
                counters["loop"] += 1
                block.append(while_(loop_id, gen_block(depth + 1, rng.randint(0, 2))))
            else:
                block.append(assign(pick_var()))
        return block

    statements.extend(gen_block(0, rng.randint(2, 6)))
    if rng.random() < 0.35:
        statements.append(return_(pick_var()) if rng.random() < 0.5 else return_())

    # Keep path enumeration bounded while retaining nested control flow.
    if max_condition_id(statements) >= 4:
        statements = [stmt for stmt in statements if stmt.kind != "return"]

    return GeneratedProgram(seed=seed, statements=tuple(statements), types=types)


@dataclass(frozen=True)
class DifferentialReport:
    cases: int
    checker_accepts: int
    oracle_accepts: int
    both_accept: int
    both_reject: int
    unsound_accepts: int
    false_rejects: int
    oracle_paths: int


def run_differential(cases: int, *, seed: int = 5091) -> DifferentialReport:
    checker_accepts = 0
    oracle_accepts = 0
    both_accept = 0
    both_reject = 0
    unsound_accepts = 0
    false_rejects = 0
    oracle_paths = 0

    for index in range(cases):
        generated = generate_program(seed + index)
        checker = analyze(generated.statements, generated.types)
        oracle = exhaustive_oracle(generated.statements, generated.types)
        checker_accepts += checker.accepted
        oracle_accepts += oracle.accepted
        oracle_paths += oracle.checked_paths
        if checker.accepted and oracle.accepted:
            both_accept += 1
        elif not checker.accepted and not oracle.accepted:
            both_reject += 1
        elif checker.accepted and not oracle.accepted:
            unsound_accepts += 1
        else:
            false_rejects += 1

    return DifferentialReport(
        cases=cases,
        checker_accepts=checker_accepts,
        oracle_accepts=oracle_accepts,
        both_accept=both_accept,
        both_reject=both_reject,
        unsound_accepts=unsound_accepts,
        false_rejects=false_rejects,
        oracle_paths=oracle_paths,
    )


def collect_accepted_programs(cases: int, *, seed: int, limit: int) -> list[GeneratedProgram]:
    accepted: list[GeneratedProgram] = []
    for index in range(cases):
        generated = generate_program(seed + index)
        if analyze(generated.statements, generated.types).accepted:
            accepted.append(generated)
            if len(accepted) >= limit:
                break
    return accepted


# ---------------------------------------------------------------------------
# Live Go emitter


def _emit_statements(statements: Sequence[Stmt], indent: str = "\t") -> list[str]:
    lines: list[str] = []
    for stmt in statements:
        if stmt.kind == "decl":
            if stmt.typ is None or stmt.typ.kind != "map":
                raise ValueError("live-Go emitter currently admits map declarations only")
            if stmt.initialized:
                lines.append(f"{indent}{stmt.name} := make(map[string]int)")
            else:
                lines.append(f"{indent}var {stmt.name} map[string]int")
            # Keep the generated Go build-clean even when a random program does
            # not read every declared binding.  This is not a semantic use and
            # cannot initialize the nil map.
            lines.append(f"{indent}_ = {stmt.name}")
        elif stmt.kind == "assign":
            lines.append(f"{indent}{stmt.name} = make(map[string]int)")
        elif stmt.kind == "use":
            for name in stmt.uses:
                lines.append(f'{indent}{name}["probe"]++')
        elif stmt.kind == "if":
            lines.append(f"{indent}if sel[{stmt.cond_id}] {{")
            lines.extend(_emit_statements(stmt.body, indent + "\t"))
            lines.append(f"{indent}}} else {{")
            lines.extend(_emit_statements(stmt.else_body, indent + "\t"))
            lines.append(f"{indent}}}")
        elif stmt.kind == "while":
            lines.append(f"{indent}for i := 0; i < trips[{stmt.loop_id}]; i++ {{")
            lines.extend(_emit_statements(stmt.body, indent + "\t"))
            lines.append(f"{indent}}}")
        elif stmt.kind == "return":
            lines.append(f"{indent}return")
        else:
            raise ValueError(f"unsupported statement kind {stmt.kind!r}")
    return lines


def emit_live_go(programs: Sequence[GeneratedProgram]) -> str:
    if not programs:
        raise ValueError("no accepted programs to emit")

    lines = ["package main", "", 'import "fmt"', ""]
    call_count = 0
    max_conditions = 0
    max_loops = 0

    for index, generated in enumerate(programs):
        conds = max_condition_id(generated.statements) + 1
        loops = max_loop_id(generated.statements) + 1
        max_conditions = max(max_conditions, conds)
        max_loops = max(max_loops, loops)
        lines.append(f"func case_{index}(sel []bool, trips []int) {{")
        lines.extend(_emit_statements(generated.statements))
        lines.extend(("}", ""))

    lines.append("func main() {")
    lines.append("\tfor mask := 0; mask < (1 << maxConditions); mask++ {")
    lines.append("\t\tsel := make([]bool, maxConditions)")
    lines.append("\t\tfor bit := range sel {")
    lines.append("\t\t\tsel[bit] = mask&(1<<bit) != 0")
    lines.append("\t\t}")
    lines.append("\t\ttripCount := 1")
    lines.append("\t\tfor i := 0; i < maxLoops; i++ { tripCount *= 4 }")
    lines.append("\t\tfor encoded := 0; encoded < tripCount; encoded++ {")
    lines.append("\t\t\ttrips := make([]int, maxLoops)")
    lines.append("\t\t\tvalue := encoded")
    lines.append("\t\t\tfor i := range trips {")
    lines.append("\t\t\t\ttrips[i] = value % 4")
    lines.append("\t\t\t\tvalue /= 4")
    lines.append("\t\t\t}")
    for index in range(len(programs)):
        lines.append(f"\t\t\tcase_{index}(sel, trips)")
        call_count += 1
    lines.append("\t\t}")
    lines.append("\t}")
    total_cases = (1 << max_conditions) * (4**max_loops)
    lines.append(
        f'\tfmt.Printf("live-go cases={total_cases} calls-per-branch-trip-combination={call_count}\\n")'
    )
    lines.append("}")
    lines.append("")
    lines.append("const maxConditions = " + str(max_conditions))
    lines.append("const maxLoops = " + str(max_loops))
    return "\n".join(lines)


@dataclass(frozen=True)
class LiveGoResult:
    status: str
    programs: int
    stdout: str


def validate_live_go(
    cases: int,
    *,
    seed: int,
    sample: int,
    timeout_seconds: int = 45,
) -> LiveGoResult:
    go = shutil.which("go")
    if not go:
        return LiveGoResult("SKIP", 0, "go executable not found")
    programs = collect_accepted_programs(cases, seed=seed, limit=sample)
    if not programs:
        raise RuntimeError("generator produced no accepted programs for live Go")
    source = emit_live_go(programs)
    with tempfile.TemporaryDirectory(prefix="w5091-live-go-") as directory:
        path = Path(directory) / "main.go"
        path.write_text(source, encoding="utf-8")
        proc = subprocess.run(
            [go, "run", str(path)],
            text=True,
            capture_output=True,
            timeout=timeout_seconds,
            check=False,
        )
    if proc.returncode != 0:
        raise RuntimeError(f"live Go failed ({proc.returncode}):\n{proc.stdout}\n{proc.stderr}")
    return LiveGoResult("PASS", len(programs), proc.stdout.strip())


# ---------------------------------------------------------------------------
# Self-checks and mutation demonstrations


def defaultability_cases() -> list[tuple[str, bool, HType, Mapping[str, HType]]]:
    defs = {
        "node": struct_ty({"next": option_ty(named_ty("node")), "label": primitive()}),
        "boxed": struct_ty({"next": slice_ty(named_ty("boxed")), "count": primitive()}),
        "bad_cycle_a": struct_ty({"b": named_ty("bad_cycle_b")}),
        "bad_cycle_b": struct_ty({"a": named_ty("bad_cycle_a")}),
        "map_record": struct_ty({"values": map_ty()}),
        "function_record": struct_ty({"callback": function_ty()}),
        "zero_map_array": array_ty(0, map_ty()),
        "map_array": array_ty(1, map_ty()),
    }
    return [
        ("primitive", True, primitive(), {}),
        ("option of map", True, option_ty(map_ty()), {}),
        ("slice of function", True, slice_ty(function_ty()), {}),
        ("zero-length array of map", True, defs["zero_map_array"], defs),
        ("nonempty array of map", False, defs["map_array"], defs),
        ("map", False, map_ty(), {}),
        ("function", False, function_ty(), {}),
        ("interface", False, interface_ty(), {}),
        ("payload-free enum", True, enum_ty(True), {}),
        ("payload-carrying enum", False, enum_ty(False), {}),
        ("zero channel default kept", True, channel_ty(), {}),
        ("struct without map", True, struct_ty({"x": primitive()}), {}),
        ("struct with map", False, defs["map_record"], defs),
        ("struct with function", False, defs["function_record"], defs),
        ("option-terminated recursion", True, named_ty("node"), defs),
        ("slice-terminated recursion", True, named_ty("boxed"), defs),
        ("unterminated mutual cycle", False, named_ty("bad_cycle_a"), defs),
    ]


def load_bearing_fixtures() -> list[tuple[str, list[Stmt], bool]]:
    map_type = map_ty()
    return [
        (
            "conditional initialization of only one branch",
            [decl("m", map_type), if_(0, [assign("m")], []), use("m")],
            False,
        ),
        (
            "both branches initialize",
            [decl("m", map_type), if_(0, [assign("m")], [assign("m")]), use("m")],
            True,
        ),
        (
            "early return leaves initialized fallthrough",
            [decl("m", map_type), if_(0, [return_()], [assign("m")]), use("m")],
            True,
        ),
        (
            "loop may execute zero times",
            [decl("m", map_type), while_(0, [assign("m")]), use("m")],
            False,
        ),
        (
            "loop reads before first-iteration construction",
            [decl("m", map_type), while_(0, [use("m"), assign("m")])],
            False,
        ),
        (
            "loop assigns before every use",
            [decl("m", map_type), while_(0, [assign("m"), use("m")])],
            True,
        ),
    ]


def run_selfcheck() -> dict[str, object]:
    type_failures: list[str] = []
    for name, expected, ty, definitions in defaultability_cases():
        actual = is_defaultable(ty, definitions)
        if actual != expected:
            type_failures.append(f"{name}: expected {expected}, got {actual}")

    flow_failures: list[str] = []
    for name, program, expected in load_bearing_fixtures():
        actual = analyze(program, {"m": map_ty()}).accepted
        if actual != expected:
            flow_failures.append(f"{name}: expected {expected}, got {actual}")

    if type_failures or flow_failures:
        raise AssertionError("self-check failed: " + "; ".join(type_failures + flow_failures))

    return {
        "defaultability_cases": len(defaultability_cases()),
        "flow_fixtures": len(load_bearing_fixtures()),
        "status": "PASS",
    }


def demonstrate_mutations() -> dict[str, str]:
    map_type = map_ty()
    branch_program = [decl("m", map_type), if_(0, [assign("m")], []), use("m")]
    loop_program = [decl("m", map_type), while_(0, [assign("m")]), use("m")]
    results: dict[str, str] = {}

    normal_branch = DefiniteInitializationAnalyzer({"m": map_type}).analyze(branch_program)
    weak_branch = DefiniteInitializationAnalyzer({"m": map_type}, mutation="branch_union").analyze(
        branch_program
    )
    results["branch_join"] = "KILLED" if not normal_branch.accepted and weak_branch.accepted else "SURVIVED"

    normal_loop = DefiniteInitializationAnalyzer({"m": map_type}).analyze(loop_program)
    weak_loop = DefiniteInitializationAnalyzer({"m": map_type}, mutation="loop_at_least_once").analyze(
        loop_program
    )
    results["loop_fixed_point"] = "KILLED" if not normal_loop.accepted and weak_loop.accepted else "SURVIVED"

    class SkipUseAnalyzer(DefiniteInitializationAnalyzer):
        def _check_uses(self, states, names, path, diagnostics):  # type: ignore[no-untyped-def]
            return None

    skip_use = SkipUseAnalyzer({"m": map_type}).analyze([decl("m", map_type), use("m")])
    results["use_before_init"] = "KILLED" if not analyze(
        [decl("m", map_type), use("m")], {"m": map_type}
    ).accepted and skip_use.accepted else "SURVIVED"
    return results


def run_all(cases: int, seed: int, live_sample: int) -> dict[str, object]:
    selfcheck = run_selfcheck()
    differential = run_differential(cases, seed=seed)
    false_reject_rate = differential.false_rejects / differential.cases
    if differential.unsound_accepts:
        raise AssertionError(f"unsound accepts: {differential.unsound_accepts}")
    if false_reject_rate > 0.05:
        raise AssertionError(f"false-reject rate {false_reject_rate:.3%} exceeds 5%")
    live = validate_live_go(cases, seed=seed, sample=live_sample)
    mutations = demonstrate_mutations()
    if any(result != "KILLED" for result in mutations.values()):
        raise AssertionError(f"mutation sensitivity failed: {mutations}")
    return {
        "selfcheck": selfcheck,
        "differential": differential.__dict__,
        "false_reject_rate": false_reject_rate,
        "live_go": live.__dict__,
        "mutations": mutations,
    }


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="run the complete pre-registered check")
    parser.add_argument("--random-cases", type=int, default=10_000)
    parser.add_argument("--seed", type=int, default=5091)
    parser.add_argument("--live-sample", type=int, default=120)
    parser.add_argument("--live-go-only", action="store_true")
    args = parser.parse_args(argv)

    if not args.check and not args.live_go_only:
        parser.error("select --check or --live-go-only")

    if args.live_go_only:
        live = validate_live_go(args.random_cases, seed=args.seed, sample=args.live_sample)
        print(json.dumps(live.__dict__, indent=2, sort_keys=True))
        return 0

    report = run_all(args.random_cases, args.seed, args.live_sample)
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
