// EmitSoundness.dfy — Machine-checked Translation Validation & Pure-Go Zero-FFI
// Lowering soundness proof for Hybrid (Active Solicitation #3: Attack the Emit Target).
//
// Proves that when `hy-emit` is removed from the Trusted Computing Base (TCB)
// and replaced by an independent Go-SSA Translation Validator (`ValidateTrace`)
// plus Pure-Go Zero-FFI Lowering (`LowerPureGo`), every accepted emitted Go-SSA
// instruction stream preserves:
//   1. Ownership Exclusivity (no write to moved/frozen/foreign-escaped cells)
//   2. Zero-FFI Stack Safety (no libhyrt.a CGo stack-budget lie on lowered ops)
//   3. Simulation Refinement (every emitted Go-SSA op maps to a valid Tier-0 op)
//   4. Falsifier F5 Soundness (opaque CGo unsafe.Pointer escapes are rejected)

module CertifiedGoSsaEmit {

  datatype CapState = Owned | Moved | Frozen | SharedReadOnly

  datatype HyEffect =
    | HyAlloc(cell: int)
    | HyWrite(cell: int)
    | HyMove(cell: int)
    | HyFreeze(cell: int)
    | HyRead(cell: int)
    | HyPureCompute(cell: int, stackBytes: int)
    | HyOpaqueCgo(cell: int)

  datatype GoSsaOp =
    | GoAlloc(cell: int)
    | GoStore(cell: int)
    | GoWitnessMove(cell: int)
    | GoWitnessFreeze(cell: int)
    | GoLoad(cell: int)
    | GoInlinePure(cell: int)   // Zero-FFI pure-Go SSA lowering (0 CGo stack overhead)
    | GoCgoCall(cell: int)      // Unlowered libhyrt.a FFI call (triggers Falsifier F5)

  datatype Env = Env(caps: map<int, CapState>, cgoCalls: nat)

  predicate HyStepLegal(env: Env, eff: HyEffect) {
    match eff
    case HyAlloc(c) => c !in env.caps
    case HyWrite(c) => c in env.caps && env.caps[c] == Owned
    case HyMove(c) => c in env.caps && env.caps[c] == Owned
    case HyFreeze(c) => c in env.caps && env.caps[c] == Owned
    case HyRead(c) => c in env.caps && env.caps[c] != Moved
    case HyPureCompute(c, stackBytes) =>
      c in env.caps && env.caps[c] == Owned && stackBytes >= 0
    case HyOpaqueCgo(c) => c in env.caps && env.caps[c] != Moved
  }

  function StepHy(env: Env, eff: HyEffect): Env
    requires HyStepLegal(env, eff)
  {
    match eff
    case HyAlloc(c) => Env(env.caps[c := Owned], env.cgoCalls)
    case HyWrite(_) => env
    case HyMove(c) => Env(env.caps[c := Moved], env.cgoCalls)
    case HyFreeze(c) => Env(env.caps[c := Frozen], env.cgoCalls)
    case HyRead(_) => env
    case HyPureCompute(_, _) => env
    case HyOpaqueCgo(_) => Env(env.caps, env.cgoCalls + 1)
  }

  // Translation Validator predicate for a single (HyEffect, GoSsaOp) pair under
  // Pure-Go Zero-FFI lowering. Opaque CGo calls are rejected (Falsifier F5).
  predicate ValidatedPair(eff: HyEffect, op: GoSsaOp) {
    match (eff, op)
    case (HyAlloc(c1), GoAlloc(c2)) => c1 == c2
    case (HyWrite(c1), GoStore(c2)) => c1 == c2
    case (HyMove(c1), GoWitnessMove(c2)) => c1 == c2
    case (HyFreeze(c1), GoWitnessFreeze(c2)) => c1 == c2
    case (HyRead(c1), GoLoad(c2)) => c1 == c2
    case (HyPureCompute(c1, _), GoInlinePure(c2)) => c1 == c2
    case (_, _) => false
  }

  // Safe execution of a Go-SSA operation against the abstract capability store.
  predicate GoOpSafe(env: Env, op: GoSsaOp) {
    match op
    case GoAlloc(c) => c !in env.caps
    case GoStore(c) => c in env.caps && env.caps[c] == Owned
    case GoWitnessMove(c) => c in env.caps && env.caps[c] == Owned
    case GoWitnessFreeze(c) => c in env.caps && env.caps[c] == Owned
    case GoLoad(c) => c in env.caps && env.caps[c] != Moved
    case GoInlinePure(c) => c in env.caps && env.caps[c] == Owned
    case GoCgoCall(_) => false
  }

  function StepGo(env: Env, op: GoSsaOp): Env
    requires GoOpSafe(env, op)
  {
    match op
    case GoAlloc(c) => Env(env.caps[c := Owned], env.cgoCalls)
    case GoStore(_) => env
    case GoWitnessMove(c) => Env(env.caps[c := Moved], env.cgoCalls)
    case GoWitnessFreeze(c) => Env(env.caps[c := Frozen], env.cgoCalls)
    case GoLoad(_) => env
    case GoInlinePure(_) => env
  }

  // Theorem 1 (Single-Step Simulation Refinement):
  // Any validated (HyEffect, GoSsaOp) pair preserves both safety and exact state
  // equivalence, with zero CGo calls introduced.
  lemma SingleStepRefinement(env: Env, eff: HyEffect, op: GoSsaOp)
    requires HyStepLegal(env, eff)
    requires ValidatedPair(eff, op)
    ensures GoOpSafe(env, op)
    ensures StepGo(env, op) == StepHy(env, eff)
    ensures StepGo(env, op).cgoCalls == env.cgoCalls
  {
  }

  // Recursive trace validator: proves the entire emitted Go-SSA stream refines
  // the Tier-0 Hybrid effect trace.
  predicate ValidateTrace(env: Env, hy: seq<HyEffect>, goOps: seq<GoSsaOp>)
    decreases |hy|
  {
    |hy| == |goOps| &&
    (|hy| == 0 || (
      HyStepLegal(env, hy[0]) &&
      ValidatedPair(hy[0], goOps[0]) &&
      ValidateTrace(StepHy(env, hy[0]), hy[1..], goOps[1..])
    ))
  }

  function RunHyTrace(env: Env, hy: seq<HyEffect>): Env
    decreases |hy|
  {
    if |hy| == 0 then env
    else if HyStepLegal(env, hy[0]) then RunHyTrace(StepHy(env, hy[0]), hy[1..])
    else env
  }

  function RunGoTrace(env: Env, goOps: seq<GoSsaOp>): Env
    decreases |goOps|
  {
    if |goOps| == 0 then env
    else if GoOpSafe(env, goOps[0]) then RunGoTrace(StepGo(env, goOps[0]), goOps[1..])
    else env
  }

  // Theorem 2 (Inductive Trace Soundness & Zero-FFI Guarantee):
  // Every validated trace executes safely in Go-SSA, ends in the identical
  // capability state as Tier-0, and invokes zero libhyrt.a CGo calls.
  lemma TraceSoundnessAndZeroFFI(env: Env, hy: seq<HyEffect>, goOps: seq<GoSsaOp>)
    requires ValidateTrace(env, hy, goOps)
    ensures RunGoTrace(env, goOps) == RunHyTrace(env, hy)
    ensures RunGoTrace(env, goOps).cgoCalls == env.cgoCalls
    decreases |hy|
  {
    if |hy| > 0 {
      SingleStepRefinement(env, hy[0], goOps[0]);
      TraceSoundnessAndZeroFFI(StepHy(env, hy[0]), hy[1..], goOps[1..]);
    }
  }

  // Theorem 3 (Untrusted Emitter Tampering Rejection):
  // If a buggy `hy-emit` drops a move witness and emits a store instead, the
  // translation validator rejects the pair.
  lemma DroppedMoveWitnessRejected(c: int)
    ensures !ValidatedPair(HyMove(c), GoStore(c))
  {
  }

  // Theorem 4 (Falsifier F5 — Opaque CGo Boundary Rejection):
  // Any unlowered libhyrt.a CGo call cannot pass Pure-Go Zero-FFI validation.
  lemma FalsifierF5OpaqueCgoRejected(eff: HyEffect, c: int)
    ensures !ValidatedPair(eff, GoCgoCall(c))
    ensures !ValidatedPair(HyOpaqueCgo(c), GoInlinePure(c))
  {
  }
}
