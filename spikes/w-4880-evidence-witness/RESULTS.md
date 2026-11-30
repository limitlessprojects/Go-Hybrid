# Spike Results: W-4880 (Issue #4880)

## Summary

Executable verification for Wildcard Track issue **#4880**, *"bind a computed
result to the identity of the inputs it was computed from"* — re-grounded in
the one surface in this repo where that is already true and already broken:
**the corpus's own evidence binding**.

The gap, measured here:

- A guarantee row in `GUARANTEES.md` cites a corpus program as its evidence.
- `tools/check_claims_links.py` resolves that link and checks the cited
  file's `EXPECTED-VERDICT` marker against the row's `(accept)` / `(reject)` /
  `(managed)` marker.
- **What is bound:** the evidence → a **path**, and a **comment**.
  **What is not:** the program's **content**, and the **checker build** that
  produced the verdict.
- Consequence: edit a cited corpus program's **code**, leave its verdict
  marker byte-identical, and the guarantee row still passes every evidence
  tool — while the row now points at a program that no longer demonstrates
  what the row claims.
- This is measured against **both** tools that read the corpus:
  `tools/check_claims_links.py` (the claims table) **and**
  `tools/corpus_harness.py` (which re-runs the checker over every corpus
  program). Both pass on the mutated corpus — see A1 and A4.

The proposal replaces the prose marker, for machine-checking purposes, with a
**derived witness** over `(program content hash, checker build id)`, minted
**alongside** the human marker — never instead of it. The human marker stays
authoritative for the verdict (it is the pre-registered ruling, QUESTIONS.md
Q1); the witness is authoritative for *"is this still the program I
reviewed"*.

## Verification Gates

Measured at `main` @ `762d806`, with this repo's own tools.

| ID | Gate | Expected | Result | Evidence |
|---|---|---|---|---|
| A0 | baseline: `check_claims_links.py` on the pristine repo | clean | **PASS** | `GUARANTEES evidence: 20 row(s), 14 link(s), 1 inline ref(s), 0 issue(s)` |
| A1 | edit the **code** of the corpus program cited by claims row 1 (`01-shared-map-across-tasks.hy`: `const n_shards = 4` → `8`), verdict marker **byte-identical** | the claims table still passes | **PASS** | `check_claims_links.py` → **exit 0** |
| A2 | control: also flip the cited program's verdict **class** to `ACCEPT` | the tool fails | **PASS** | `check_claims_links.py` → **exit 1**, row 1 reported |
| A3 | what the tool actually binds | the marker, not the program | **PASS** | marker `sha256[:16] = f84ba529d82933bd`; program body `sha256[:16] = 40ba8310f0107140` (not checked); program code `sha256[:16] = 2ce62d81a89789e7` (would be checked by a witness) |
| A4 | the **second** evidence tool on the same mutation: `corpus_harness.py` re-runs the checker over the corpus | it also passes | **PASS** | `corpus_harness.py` → **exit 0** |
| P1 | a witness for an **unchanged** program | `VALID` | **PASS** | `evidence_witness.py` |
| P2 | a witness for an **edited** program | `STALE` | **PASS** | *"the program's code changed since the witness was minted"* |
| P3 | a witness from a **different checker build** | `STALE-BUILD` | **PASS** | *"the verdict was produced by checker build `hyb-main-af9d985`, not `hyb-main-762d806`"* |
| P4 | a guarantee row whose witness is stale | `STALE-EVIDENCE`, never silently `SATISFIED` | **PASS** | `evidence_witness.py` |
| F1 | **falsifier** — today's marker-only scheme must **miss** the edited program | fires | **FIRED** | the gap is real, so there is something to close |
| F2 | **falsifier** — a content hash **alone** wrongly **accepts** a foreign build | fires | **FIRED** | the binding needs the build id too |

## Reproduction

```bash
# The spike measures the REAL repo's tools, so it must run inside a
# clone of the repo (or with HYBRID_REPO_ROOT pointing at one).
python3 spikes/w-4880-evidence-witness/evidence_witness.py
python3 -m unittest discover -s spikes/w-4880-evidence-witness/tests -v
```

Both are stdlib-only and need no compiler. `evidence_witness.py` copies the
repo into a temporary sandbox before mutating anything, so running it does
not touch the working tree.

## Before / After `GUARANTEES.md` row text (Row 1)

The proposal does not change what row 1 *claims* — it changes what the row's
evidence cell is **bound to**. Today the cell cites a path and a marker; the
proposal adds a derived witness over `(program content hash, checker build id)`
next to the human marker, never instead of it.

**Before** (verbatim from `GUARANTEES.md` at `main` @ `762d806`):

> | 1 | `task` spawn arguments | Every argument classified by the six sendable classes; shared mutable aliases rejected | **Guaranteed**: no value reaches a spawned task through an unproven path | [§8.4 C5](SPEC-LANGUAGE.md), [§9.3 O4](SPEC-LANGUAGE.md); corpus [01](tests/checker-corpus/01-shared-map-across-tasks.hy) (reject) / [15](tests/checker-corpus/15-fanin-per-task-state.hy) (accept) |

**After** (this proposal's proposed wording):

> | 1 | `task` spawn arguments | Every argument classified by the six sendable classes; shared mutable aliases rejected | **Guaranteed**: no value reaches a spawned task through an unproven path | [§8.4 C5](SPEC-LANGUAGE.md), [§9.3 O4](SPEC-LANGUAGE.md); corpus [01](tests/checker-corpus/01-shared-map-across-tasks.hy) (reject) / [15](tests/checker-corpus/15-fanin-per-task-state.hy) (accept) — witness `w-2ce62d81a89789e7@hyb-main-762d806` |

The `EXPECTED-VERDICT:` marker stays authoritative for the verdict (it is the
pre-registered ruling, QUESTIONS.md Q1). The witness is authoritative for
"is this still the program I reviewed". A row whose cited program was edited
without re-minting reports `STALE-EVIDENCE` instead of silently satisfying.

## Milestone 1 acceptance criteria (proposal)

1. A minted witness per corpus program, over `(content hash, build id)`.
2. `check_claims_links.py` reports `STALE-EVIDENCE` when a cited program's
   code changed since the witness was minted.
3. The `GUARANTEES.md` claims table's evidence cells cite the witness, not a
   bare path.
4. The human `EXPECTED-VERDICT` markers are **unchanged** — they are the
   pre-registered ruling and must not become derived.

## Milestone 2

The same binding applied to the claims table's **rule text**: a row whose
cited program no longer exhibits the rule it names is caught before the row
is cited in a release note.

## Cost

- **Breaks:** `check_claims_links.py` gains a second check; 139 corpus
  programs need a minted witness (one-time, mechanical).
- **Rewritten:** 20 claims-table evidence cells, from a path to path+witness.
- **Migration:** witnesses are minted by CI from the current tree. A program
  edited without re-minting reports stale — the intended behaviour.
- **Not claimed:** that any guarantee row is currently wrong. A2 shows the
  class check works; A1 shows the content is not covered. This closes a hole
  in the **evidence mechanism**, not a hole in a guarantee.

## Settlement

USDC on Base (chain 8453, ERC-20 `0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913`),
self-custody: `0x391e0B83780e24435B397E48e786C77212c1CA0E`
