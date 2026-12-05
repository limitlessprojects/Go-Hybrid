# W-5082 spike preregistration: enum rollback budgets

Issue: https://github.com/limitlessprojects/Go-Hybrid/issues/5082

## Question

Can a closed, payload-free enum upgrade publish a deterministic rollback
budget and enough sidecar information to reconstruct the original old tag,
while generated adapters fail closed on malformed ranks or the wrong schema
pair?

## Pre-registered scope

- Old and new tags have unique stable `uint16` wire IDs. Declaration order is
  not semantic.
- The mapping is total for old tags. A new tag with no old predecessor is
  represented explicitly and cannot be downgraded by this model.
- Sidecars cover values produced by this one old-to-new upgrade. They do not
  model later edits, open enums, payloads, chained upgrades, or records that
  already lost their sidecar.
- A result group with `k` old tags uses the minimal fixed width
  `ceil(log2(k))`; its rank is the old tag's position after sorting group
  members by old wire ID. A one-member group therefore uses zero bits.
- The sidecar is self-describing: version, old/new schema IDs, a digest of the
  complete mapping, record count, and payload length precede the bit pack.
  The header is fixed at 48 bytes so the payload starts on an 8-byte boundary.
- Generated adapters are ordinary dependency-free Go and use the stable IDs,
  not declaration order.

## Hypotheses

**H1, exact reconstruction.** For every mapping with 1-6 old tags and 1-4 new
tags, encoding and decoding one value per old tag recovers the same old wire
ID. Every rank fits its minimal width, and reordering declarations while
holding wire IDs fixed produces the same budget.

**H2, fail closed.** Decoding rejects an out-of-group rank, the wrong schema
pair, the wrong complete-mapping digest, a bad header/version, a record-count
mismatch, truncation, trailing payload, and nonzero padding bits.

**H3, generated equivalence.** Generated `Upgrade` and `Downgrade` adapters
agree with the source mapping for every old tag. Invalid downgrade ranks and
new-only tags return errors. The generated package builds and its generated
tests pass under the repository's Go toolchain.

**H4, cost accounting.** For the five-tag fixture `[0,0,0,1,2]`, the sidecar
reports widths `[2,0,0]`. We will compare its real byte count (header and
padding included) with bit-packed old wire IDs and state break-even record
counts rather than claiming a storage win from entropy alone.

## Falsifiers

The spike is false if any finite case is recovered incorrectly; any malformed
rank or schema pair is accepted; declaration order changes a rank or width;
generated adapters disagree with the table or fail to build; or the reported
byte totals omit header, alignment, or padding.

An unfavorable storage result is still a useful finding. In that case the
compile-time release report may remain useful while the runtime codec should
be declined.

## Implementation plan

1. Add a stdlib-only Go package containing mapping validation, minimal-budget
   planning, bit packing, a self-describing sidecar decoder, and an adapter
   generator.
2. Add exhaustive finite-model tests, targeted mutation tests, and generated
   adapter build/behavior tests.
3. Record actual counts, byte comparisons, limitations, and a go/no-go
   recommendation here before opening the evidence PR.

AI assistance: the implementation, tests, and measurements will be prepared
with Codex acting for the submitting GitHub account.
