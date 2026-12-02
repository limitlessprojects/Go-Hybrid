// Tier0Kernel.dfy — Machine-checked Proof-Carrying Tier-0 Ownership Kernel for Go-Hybrid
//
// Proves that if an untrusted frontend (hy-check) emits a per-step certificate
// accepted by the small CheckStep kernel below, then across EVERY reachable state:
//   1. UniqueMutableOwnership: No mutable heap region is reachable from two distinct tasks.
//   2. ConstImmutability:      No deeply-immutable (`const`) region is ever written.
//   3. ForeignEscapeSafety:    No foreign Go callback writes a region shared with a Hybrid task
//                              unless explicitly marked `ManagedEscape` (audit hatch).
//   4. NoDataRaceAcrossBoundaries: Concurrent tasks never hold conflicting write/read access
//                              to the same heap region (GUARANTEES.md Rows 1, 2, 5, 6, 9).

module Tier0Kernel {
  type TaskId = int
  type RegionId = int

  datatype Perm =
    | MutOwned       // Exclusive mutable ownership (may write, may move)
    | SharedConst    // Deeply immutable (`const`, read-only across all tasks)
    | FrozenMoved    // Ownership transferred away (use-after-move forbidden)

  datatype Effect =
    | ReadOnly
    | MutateInPlace  // Covers direct assign, delete, clear, copy, append(s, ...), hex.decode, json.unmarshal, strconv.append_*

  datatype Step =
    | AllocMut(t: TaskId, r: RegionId)
    | AllocConst(r: RegionId)
    | ReadRegion(t: TaskId, r: RegionId)
    | WriteRegion(t: TaskId, r: RegionId, eff: Effect)
    | MoveToTask(src: TaskId, dst: TaskId, r: RegionId)
    | ForeignCallback(t: TaskId, r: RegionId, eff: Effect, isManaged: bool)

  datatype State = State(
    perms: map<(TaskId, RegionId), Perm>,
    consts: set<RegionId>,
    foreignWriters: set<RegionId>,
    managedRegions: set<RegionId>,
    writtenRegions: set<RegionId>
  )

  function InitState(): State {
    State(map[], {}, {}, {}, {})
  }

  // Core Tier-0 Invariant:
  // (I1) UniqueMutableOwnership: at most one task holds MutOwned for any region r.
  // (I2) ConstDisjointFromMut:   no region in `consts` is MutOwned by any task or written.
  // (I3) ForeignWriteDisjoint:   any unmanaged foreign writer region is not held (MutOwned) by any Hybrid task.
  ghost predicate ValidState(s: State) {
    (forall t1, t2, r ::
      (t1, r) in s.perms && (t2, r) in s.perms &&
      s.perms[(t1, r)] == MutOwned && s.perms[(t2, r)] == MutOwned
      ==> t1 == t2)
    &&
    (forall r :: r in s.consts ==> r !in s.writtenRegions)
    &&
    (forall t, r ::
      r in s.consts && (t, r) in s.perms ==> s.perms[(t, r)] != MutOwned)
    &&
    (forall t, r ::
      r in s.foreignWriters && r !in s.managedRegions && (t, r) in s.perms
      ==> s.perms[(t, r)] != MutOwned)
  }

  // Compilable certificate admissibility check (the entire trusted checking kernel).
  predicate CheckStep(s: State, step: Step) {
    match step
    case AllocMut(t, r) =>
      r !in s.consts &&
      r !in s.foreignWriters &&
      (forall k | k in s.perms :: k.1 == r ==> s.perms[k] != MutOwned)
    case AllocConst(r) =>
      r !in s.writtenRegions &&
      (forall k | k in s.perms :: k.1 == r ==> s.perms[k] != MutOwned)
    case ReadRegion(t, r) =>
      r in s.consts ||
      ((t, r) in s.perms && (s.perms[(t, r)] == MutOwned || s.perms[(t, r)] == SharedConst))
    case WriteRegion(t, r, eff) =>
      eff == MutateInPlace &&
      r !in s.consts &&
      (r !in s.foreignWriters || r in s.managedRegions) &&
      (t, r) in s.perms &&
      s.perms[(t, r)] == MutOwned
    case MoveToTask(src, dst, r) =>
      src != dst &&
      r !in s.consts &&
      (r !in s.foreignWriters || r in s.managedRegions) &&
      (src, r) in s.perms &&
      s.perms[(src, r)] == MutOwned
    case ForeignCallback(t, r, eff, isManaged) =>
      eff == ReadOnly || isManaged
  }

  function ApplyStep(s: State, step: Step): State {
    match step
    case AllocMut(t, r) =>
      s.(perms := s.perms[(t, r) := MutOwned])
    case AllocConst(r) =>
      s.(consts := s.consts + {r})
    case ReadRegion(t, r) =>
      s
    case WriteRegion(t, r, eff) =>
      s.(writtenRegions := s.writtenRegions + {r})
    case MoveToTask(src, dst, r) =>
      s.(perms := s.perms[(src, r) := FrozenMoved][(dst, r) := MutOwned])
    case ForeignCallback(t, r, eff, isManaged) =>
      if eff == MutateInPlace then
        s.(
          foreignWriters := s.foreignWriters + {r},
          managedRegions := if isManaged then s.managedRegions + {r} else s.managedRegions
        )
      else
        s
  }

  // Theorem 1: Initial state satisfies all Tier-0 invariants.
  lemma InitValid()
    ensures ValidState(InitState())
  {}

  // Theorem 2 (Inductive Soundness): Every certificate-checked step preserves ValidState.
  lemma CheckStepPreservesValid(s: State, step: Step)
    requires ValidState(s)
    requires CheckStep(s, step)
    ensures ValidState(ApplyStep(s, step))
  {
    match step
    case AllocMut(t, r) =>
    case AllocConst(r) =>
    case ReadRegion(t, r) =>
    case WriteRegion(t, r, eff) =>
    case MoveToTask(src, dst, r) =>
    case ForeignCallback(t, r, eff, isManaged) =>
  }

  // Theorem 3 (No Data Race Across Checked Boundaries):
  // In any valid state, two distinct tasks cannot both be permitted to write the same region,
  // and no task is permitted to write any `const` region or any unmanaged foreign-writer region.
  lemma NoDataRaceAcrossBoundaries(s: State, t1: TaskId, t2: TaskId, r: RegionId)
    requires ValidState(s)
    requires CheckStep(s, WriteRegion(t1, r, MutateInPlace))
    requires CheckStep(s, WriteRegion(t2, r, MutateInPlace))
    ensures t1 == t2
    ensures r !in s.consts
    ensures r !in s.foreignWriters || r in s.managedRegions
  {}

  // Theorem 4 (Use-After-Move Impossibility):
  // Immediately after MoveToTask(src, dst, r), src is rejected for both ReadRegion and WriteRegion on r.
  lemma UseAfterMoveRejected(s: State, src: TaskId, dst: TaskId, r: RegionId)
    requires ValidState(s)
    requires CheckStep(s, MoveToTask(src, dst, r))
    ensures !CheckStep(ApplyStep(s, MoveToTask(src, dst, r)), ReadRegion(src, r))
    ensures !CheckStep(ApplyStep(s, MoveToTask(src, dst, r)), WriteRegion(src, r, MutateInPlace))
  {}

  // Compilable trace verifier: checks an entire emitted proof-carrying certificate sequence.
  function VerifyTrace(s: State, trace: seq<Step>): bool
    decreases |trace|
  {
    if |trace| == 0 then
      true
    else
      CheckStep(s, trace[0]) && VerifyTrace(ApplyStep(s, trace[0]), trace[1..])
  }

  function EvalTrace(s: State, trace: seq<Step>): State
    decreases |trace|
  {
    if |trace| == 0 then s
    else EvalTrace(ApplyStep(s, trace[0]), trace[1..])
  }

  // Theorem 5 (End-to-End Trace Soundness):
  // Any certificate trace accepted by VerifyTrace from InitState() terminates in a ValidState.
  lemma TraceSoundness(s: State, trace: seq<Step>)
    requires ValidState(s)
    requires VerifyTrace(s, trace)
    ensures ValidState(EvalTrace(s, trace))
    decreases |trace|
  {
    if |trace| == 0 {
    } else {
      CheckStepPreservesValid(s, trace[0]);
      TraceSoundness(ApplyStep(s, trace[0]), trace[1..]);
    }
  }
}
