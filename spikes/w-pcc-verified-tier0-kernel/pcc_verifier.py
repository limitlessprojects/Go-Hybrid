#!/usr/bin/env python3
"""Executable Proof-Carrying Tier-0 Kernel Reference Runner (mirrors Tier0Kernel.dfy).

Pre-registered hypotheses:
  H1 (A5 backing-array write):   PCC kernel REJECTS Repro 1 (`append(buf, 1)` inside unmanaged foreign callback).
  H2 (Const foreign mutator):    PCC kernel REJECTS Repro 2 (`hex.decode(dst, src)` writing a `const` region).
  H3 (Clean exclusive move):     PCC kernel ACCEPTS Repro 3 (move to worker task) and REJECTS subsequent use-after-move.
  F4 (Predicted falsifier):      An unannotated third-party Go function with hidden interior mutation CANNOT be certified
                                 by the PCC kernel alone without an explicit effect summary or `managed("...", "interop")`;
                                 fail-closed rejection FIRES as predicted.
"""
from dataclasses import dataclass, field
from typing import Dict, List, Set, Tuple, Union


@dataclass(frozen=True)
class AllocMut:
    t: int
    r: int


@dataclass(frozen=True)
class AllocConst:
    r: int


@dataclass(frozen=True)
class ReadRegion:
    t: int
    r: int


@dataclass(frozen=True)
class WriteRegion:
    t: int
    r: int
    eff: str  # "ReadOnly" | "MutateInPlace"


@dataclass(frozen=True)
class MoveToTask:
    src: int
    dst: int
    r: int


@dataclass(frozen=True)
class ForeignCallback:
    t: int
    r: int
    eff: str  # "ReadOnly" | "MutateInPlace" | "UnknownOpaque"
    is_managed: bool = False


Step = Union[AllocMut, AllocConst, ReadRegion, WriteRegion, MoveToTask, ForeignCallback]


@dataclass
class State:
    perms: Dict[Tuple[int, int], str] = field(default_factory=dict)
    consts: Set[int] = field(default_factory=set)
    foreign_writers: Set[int] = field(default_factory=set)
    managed_regions: Set[int] = field(default_factory=set)
    written_regions: Set[int] = field(default_factory=set)


def check_step(s: State, step: Step) -> Tuple[bool, str]:
    if isinstance(step, AllocMut):
        if step.r in s.consts or step.r in s.foreign_writers:
            return False, "region already const or foreign-written"
        if any(r == step.r and p == "MutOwned" for (_, r), p in s.perms.items()):
            return False, "region already MutOwned by another task"
        return True, "ok"
    if isinstance(step, AllocConst):
        if step.r in s.written_regions:
            return False, "region already written"
        if any(r == step.r and p == "MutOwned" for (_, r), p in s.perms.items()):
            return False, "region already MutOwned"
        return True, "ok"
    if isinstance(step, ReadRegion):
        if step.r in s.consts:
            return True, "ok"
        p = s.perms.get((step.t, step.r))
        if p in ("MutOwned", "SharedConst"):
            return True, "ok"
        return False, f"task {step.t} lacks read permission on region {step.r} (perm={p})"
    if isinstance(step, WriteRegion):
        if step.eff != "MutateInPlace":
            return False, "write step requires MutateInPlace effect"
        if step.r in s.consts:
            return False, f"HYB-E3006: cannot mutate const region {step.r}"
        if step.r in s.foreign_writers and step.r not in s.managed_regions:
            return False, f"HYB-E3013: region {step.r} has unmanaged foreign writer"
        if s.perms.get((step.t, step.r)) != "MutOwned":
            return False, f"task {step.t} lacks MutOwned on region {step.r}"
        return True, "ok"
    if isinstance(step, MoveToTask):
        if step.src == step.dst:
            return False, "move src == dst"
        if step.r in s.consts:
            return False, "cannot move const region"
        if step.r in s.foreign_writers and step.r not in s.managed_regions:
            return False, "cannot move unmanaged foreign-written region"
        if s.perms.get((step.src, step.r)) != "MutOwned":
            return False, f"task {step.src} does not uniquely own region {step.r}"
        return True, "ok"
    if isinstance(step, ForeignCallback):
        if step.eff == "ReadOnly" or step.is_managed:
            return True, "ok"
        if step.eff == "UnknownOpaque":
            return False, "FALSIFIER-F4: opaque foreign Go call without effect summary requires managed('...', 'interop')"
        return False, f"HYB-E3013: unmanaged foreign callback mutates captured region {step.r}"
    return False, "unknown step"


def apply_step(s: State, step: Step) -> State:
    ns = State(
        perms=dict(s.perms),
        consts=set(s.consts),
        foreign_writers=set(s.foreign_writers),
        managed_regions=set(s.managed_regions),
        written_regions=set(s.written_regions),
    )
    if isinstance(step, AllocMut):
        ns.perms[(step.t, step.r)] = "MutOwned"
    elif isinstance(step, AllocConst):
        ns.consts.add(step.r)
    elif isinstance(step, WriteRegion):
        ns.written_regions.add(step.r)
    elif isinstance(step, MoveToTask):
        ns.perms[(step.src, step.r)] = "FrozenMoved"
        ns.perms[(step.dst, step.r)] = "MutOwned"
    elif isinstance(step, ForeignCallback) and step.eff == "MutateInPlace":
        ns.foreign_writers.add(step.r)
        if step.is_managed:
            ns.managed_regions.add(step.r)
    return ns


def verify_trace(trace: List[Step]) -> Tuple[bool, int, str]:
    s = State()
    for idx, step in enumerate(trace):
        ok, reason = check_step(s, step)
        if not ok:
            return False, idx, reason
        s = apply_step(s, step)
    return True, len(trace), "ACCEPTED"


def main() -> int:
    # H1: Repro 1 — A5 append(buf, 1) inside unmanaged http.handle_func
    h1_ok, h1_idx, h1_msg = verify_trace([
        AllocMut(t=0, r=1),
        ForeignCallback(t=0, r=1, eff="MutateInPlace", is_managed=False),
    ])
    assert not h1_ok and "HYB-E3013" in h1_msg, (h1_ok, h1_msg)

    # H2: Repro 2 — hex.decode(dst, src) mutating `const dst`
    h2_ok, h2_idx, h2_msg = verify_trace([
        AllocConst(r=2),
        WriteRegion(t=0, r=2, eff="MutateInPlace"),
    ])
    assert not h2_ok and "HYB-E3006" in h2_msg, (h2_ok, h2_msg)

    # H3a: Repro 3 — Clean move to worker task
    h3a_ok, _, h3a_msg = verify_trace([
        AllocMut(t=0, r=3),
        MoveToTask(src=0, dst=1, r=3),
        WriteRegion(t=1, r=3, eff="MutateInPlace"),
    ])
    assert h3a_ok, (h3a_ok, h3a_msg)

    # H3b: Use-after-move immediately rejected
    h3b_ok, _, h3b_msg = verify_trace([
        AllocMut(t=0, r=3),
        MoveToTask(src=0, dst=1, r=3),
        ReadRegion(t=0, r=3),
    ])
    assert not h3b_ok and "FrozenMoved" in h3b_msg, (h3b_ok, h3b_msg)

    # F4 (Predicted Falsifier): Opaque third-party Go function without effect summary
    f4_ok, _, f4_msg = verify_trace([
        AllocMut(t=0, r=4),
        ForeignCallback(t=0, r=4, eff="UnknownOpaque", is_managed=False),
    ])
    assert not f4_ok and "FALSIFIER-F4" in f4_msg, (f4_ok, f4_msg)

    print("H1 (Repro 1 A5 append race):       REJECTED as expected ->", h1_msg)
    print("H2 (Repro 2 const foreign write):  REJECTED as expected ->", h2_msg)
    print("H3a (Repro 3 clean move):          ACCEPTED as expected ->", h3a_msg)
    print("H3b (Repro 3 use-after-move):      REJECTED as expected ->", h3b_msg)
    print("F4 (Predicted falsifier — opaque): FIRED as predicted   ->", f4_msg)
    print("ALL 5 PRE-REGISTERED CHECKS PASSED.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
