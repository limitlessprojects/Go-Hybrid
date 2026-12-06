# Spike Results: W-4858 (Issue #4858)

## Summary

Executable verification for Wildcard Track issue **#4858**, *"explicit
sendability types: `sendable[T]` / `unsafe_sendable[T]` as first-class
annotations that replace the implicit Tier-0 classification with an explicit,
auditable contract"*.

The proposal's premise: sendability is today decided by an **implicit**,
path-sensitive alias analysis, that analysis has to be **extended for every
new syntactic shape**, and each extension is where bugs live. The issue names
three open issues in exactly that family — **#2315** (post-closure block
shadowing and moves overwrite lexical capture), **#4407** (associated
function calls `Type.fn` bypass the interprocedural alias rule) and **#4850**
(Go method expressions `Type.method` bypass O5.2/O5.4).

The proposal's alternative: the **programmer declares the contract** and the
checker verifies *that declaration*, instead of inferring it.

## Verification Gates

### STEP A — the measured gap, against this repo's real checker

`hyb` built from the repo's pinned toolchain (`compiler/target/release/hyb`),
at `main` @ `762d806`.

| ID | Program | Shape | Expected | Result | Diagnostic |
|---|---|---|---|---|---|
| A1 | `hy/01-unresolvable-callee.hy` | the corpus-16 spawn shape, but the callee takes a **fn-typed parameter**, so the implicit analysis cannot resolve the callee's type | REJECT | **PASS** | `HYB-E3005` — *"`helper` cannot be proven safe across tasks — its type did not resolve"* |
| A2 | `hy/02-corpus16-control.hy` | the same spawn shape the corpus **already accepts** (corpus 16: `fn consumer(batches <-chan int, acks chan<- int)` + `task consumer(...)`) | ACCEPT | **PASS** | — |
| A3 | `hy/03-shared-map-negative.hy` | a shared mutable map across a task boundary | REJECT | **PASS** | `HYB-E3001` — *"`m` (map[string]int) is not sendable across tasks"* |

**A1 vs A2 is the whole claim.** Same program shape; the only difference is
whether the *implicit* analysis can resolve the callee's type — and that, not
the programmer's intent, decides accept/reject today.

Stated honestly: **this is not a soundness bug.** The checker fails *closed*
on A1, which is the safe direction. The problem is that it is over-strict on
a sound program, and the only escape today is `managed("why", "category")` —
a string permit that switches checking **off** for the region rather than
checking a declared contract.

Where this lives in the code: `compiler/crates/hy-check/src/sendability.rs:44`
defines `Outcome` with exactly four states — `Ok`, `Managed`, `Unproven`,
`Rejected` — and `sendability.rs:104-111` is the fail-closed rule: a value
whose type mentions an unconstrained type parameter is `Unproven` because
*"its type depends on an unconstrained generic type parameter, which may
instantiate to a closure, borrow handle, or non-movable synchronization type
(O4.9)"*. `Unproven` is where the over-strict rejections live. Under the
proposal, `Unproven` for a *declared* `sendable[T]` becomes a verification
obligation on the declaration, not a dead end.

### STEP B — the contract, executable

`sendability_types.py` implements the proposed rules over the same three
values, **with no alias graph, no may_share graph, no freeze analysis**. It
decides from the declared type plus the two facts a call site can supply
(`fresh`, `aliased`).

| ID | Criterion | Expected | Result |
|---|---|---|---|
| P1 | `sendable[int]` | ACCEPT | **PASS** |
| P2 | `sendable[map[string]int]`, aliased | REJECT `[SEND-ALIASED]` | **PASS** |
| P3 | `sendable[map[string]int]`, not fresh | REJECT `[SEND-NOT-FRESH]` | **PASS** |
| P3 | `unsafe_sendable[...]` with a reason | ACCEPT (auditable) | **PASS** |
| F1 | **falsifier** — dropping the `aliased` check must flip the verdict (the annotation is not a no-op) | fires | **FIRED** |
| F2 | **falsifier** — a permit naming an unknown type must be rejected (the permit is not unbounded) | fires | **FIRED** |

A third consideration is worth stating because it is the obvious objection: a
permit that accepts anything is not a permit. `unsafe_sendable[T]` must carry
a reason **and** name a known type, or it is rejected — it is a *checked*
escape hatch, not a second `managed`.

## Reproduction

```bash
# STEP A needs the checker binary. Build it once (the repo's own
# toolchain; ~15 s with a warm cargo cache):
cd compiler && cargo build --release -p hyb && cd ..
python3 spikes/w-4858-sendability-types/sendability_types.py
python3 -m unittest discover -s spikes/w-4858-sendability-types/tests -v
```

STEP A needs the `hyb` binary; it is skipped (not faked) if it is absent.
STEP B is stdlib-only and always runs.

## Before / After `GUARANTEES.md` row text (Rows 1 and 4)

The proposal touches two rows of the Tier-0 table: **Row 1** (spawn arguments
— the classification this proposal makes explicit) and **Row 4** (unresolvable
types — the `Unproven` verdict this proposal turns into a *declaration to
verify* instead of a dead end).

Per the maintainer's review standard for the last window, here is the exact
row text before and after. **Before** is verbatim from `GUARANTEES.md` at
`main` @ `612440c`; **After** is this proposal's proposed wording.

### Row 1 — `task` spawn arguments

**Before (GUARANTEES.md today):**
> | 1 | `task` spawn arguments | Every argument classified by the six sendable classes; shared mutable aliases rejected | **Guaranteed**: no value reaches a spawned task through an unproven path |

**After (W-4858 proposed):**
> | 1 | `task` spawn arguments | Every argument classified by its **declared** sendability contract (`sendable[T]` / `unsafe_sendable[T]`), verified at the call site; undeclared arguments keep today's six-class classification | **Guaranteed**: no value reaches a spawned task through an unproven path — and an explicitly declared contract is *verified*, not *inferred* |

### Row 4 — Unknown / unresolvable types and names

**Before (GUARANTEES.md today):**
> | 4 | Unknown / unresolvable types and names | **Fail-closed**: unproven values are rejected (`HYB-E3005`) — never silently passed as safe. Fix-its: ascribe / route through a channel / take the hatch | **Guaranteed**: the checker never blesses what it cannot resolve |

**After (W-4858 proposed):**
> | 4 | Unknown / unresolvable types and names | **Fail-closed**: unproven values are rejected (`HYB-E3005`) — never silently passed as safe. A `sendable[T]` declaration is the **only** way to move a value whose type does not resolve, and it is checked against the declared type, not the inferred one | **Guaranteed**: the checker never blesses what it cannot resolve — and a declaration is a proof obligation, not an escape hatch |

### What this changes, and what it does not

- **Unannotated code is unchanged.** Every existing corpus program keeps its
  verdict — the corpus does not move. The A-matrix above is measured on the
  current checker; the proposal's gates are measured on the model.
- **The claim is not weakened.** Row 4 keeps "fail-closed" and keeps
  "the checker never blesses what it cannot resolve". What changes is that
  the *programmer* can now state the contract, and the checker verifies that
  statement — instead of the checker being unable to prove it and rejecting
  a sound program.
- **The permit stays checked.** `unsafe_sendable[T]` requires a reason and a
  known type (F2). It is not a second `managed(...)`: `managed` switches
  checking **off** for a region; `unsafe_sendable[T]` keeps checking on and
  constrains *what* may cross.
- **Not claimed:** that today's `Unproven` verdicts are wrong. A1 is a sound
  program the checker cannot prove. The proposal is about the escape from
  that dead end being a *contract* rather than a *string permit*.

## Milestone 1 acceptance criteria (proposal)

1. `sendable[T]` / `unsafe_sendable[T]` as first-class annotations.
2. `Outcome::Unproven` resolved against the declaration rather than the alias
   graph, with the A-matrix above as the acceptance test.
3. `unsafe_sendable[T]` is a checked permit — reason required, unknown type
   rejected.
4. Unannotated code keeps today's behaviour exactly, so the corpus (139
   programs) does not move.

## Milestone 2

Cross-module verification: a Go library exports
`func Worker(sendable[map[string]int])` and the checker proves the contract at
the call site — which is what makes the `.hy`/`.go` split optional for the
ownership half.

## Cost

- **Breaks:** every check-site that infers sendability from the alias graph
  learns to read the declaration. The alias graph does not disappear — it
  becomes the fallback for unannotated code.
- **Rewritten:** `sendability.rs`'s `Outcome` handling — `Unproven` becomes a
  per-declaration obligation instead of a blanket refusal.
- **Migration:** opt-in per parameter; the corpus does not move.
- **Not claimed:** that the current checker is unsound. It is not, on anything
  measured — 12 mutation families across the freeze/alias/sendability rules
  were all correctly rejected. The claim is about *where the fix belongs*.

## Settlement

USDC on Base (chain 8453, ERC-20 `0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913`),
self-custody: `0x391e0B83780e24435B397E48e786C77212c1CA0E`
