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

## Results

### Exact reconstruction and declaration-order stability

The exhaustive test enumerated **6,684 mappings** with 1-6 old tags and 1-4
new tags, matching the count in the proposal. It encoded **37,626 records**,
decoded every record, and recovered the original old wire ID with **0
mismatches**. Every rank fit its reported width, every width was minimal, and
rotating both tag declarations while holding wire IDs fixed left the mapping
digest, groups, ranks, and widths unchanged.

The `[0,0,0,1,2]` shape uses widths `2,0,0` bits. The concrete fixture in
`codec_test.go` has three old tags collapsing into one new tag and two
one-to-one results, so only the three-way result consumes rollback bits.

### Fail-closed decoder and generated adapters

The decoder rejected all targeted malformed cases: bad magic, version, flags,
reserved bytes, schema counts, schema pair, mapping digest, record count,
payload length, truncation, trailing bytes, out-of-group rank, and nonzero
padding bits. A new-only result is explicitly recognized but cannot be
downgraded. A mapping with the same schema pair but different relationships is
rejected by the digest check.

`GenerateGo` emitted a dependency-free package with `Upgrade`, `Downgrade`,
`RollbackWidth`, and pinned metadata constants. That generated package was
parsed, checked for gofmt-stable output, built from a temporary module, and
executed its generated tests successfully. `GenerateGo` also rejected invalid
package names and a nil plan.

### Cost with metadata and padding included

The comparison uses a 48-byte sidecar header and a deliberately favorable
direct control: old wire IDs bit-packed at their minimal width with no header.
The tie column is the first complete repetition of the sorted old-ID sequence
for which total sidecar bytes are no larger than the direct control.

| Fixture | Groups | One cycle, sidecar | One cycle, raw IDs | First tie |
|---|---:|---:|---:|---:|
| Issue-style five tags | 3 / 1 / 1 | 49 bytes | 4 bytes | 16 cycles (60 = 60) |
| 32 tags | four groups of 8 | 60 bytes | 28 bytes | 3 cycles (84 = 84) |
| 256 tags | two groups of 128 | 272 bytes | 320 bytes | 1 cycle (272 < 320) |

This is intentionally not a universal storage win. A tiny mapping that retains
only one or a few values pays 48 metadata bytes and should store the old ID (or
use the compile-time report alone). Once a group has enough members and the
sidecar covers enough records, the rank stream overtakes that overhead.

### Verification commands

Run from this spike directory:

```sh
go test ./... -v
go test -race ./...
go vet ./...
go test -cover ./...
```

Observed on Go 1.27.4 linux/amd64:

- `go test ./... -v`: pass; 6,684 mappings / 37,626 records / 0 mismatches.
- Exhaustive test repeated five times: pass.
- `go test -race ./...`: pass in 2.643 s.
- `go test -run '^$' -fuzz FuzzDecodeNeverPanics -fuzztime=5s`: pass;
  **188,702 executions**, no panic or crash.
- `go vet ./...`: pass.
- `go test -cover ./...`: pass, **92.0% statement coverage**.
- `gofmt -l spikes/w5082-enum-rollback-budget` and scoped
  `git diff --check`: clean.

The module declares Go 1.22 and uses no newer language feature, but the
repository-pinned Go 1.26.9 binary was not installed in this environment. No
Hybrid compiler, runtime ABI, or release path changed, so this spike does not
claim a compiler-suite result.

## Verdict

**M1 feasibility: pass, with a narrow runtime recommendation.**

The mapping can publish a deterministic, minimal per-result rollback budget;
generated forward and inverse adapters can agree with it; and malformed or
wrong-schema sidecars can fail closed. This is enough to justify comparison
with an ordinary wrapper inside the compiler.

The codec should remain opt-in for bounded rollback windows with enough
records to amortize the metadata. Small mappings should publish and review the
budget while retaining direct old IDs. A compiler integration must add policy
for sidecar lifetime, recovery when the primary record and sidecar diverge,
schema distribution/signatures, and generated-code ownership before this can
become a shipped runtime format.

## Limitations

- The 64-bit mapping digest is for accidental-mismatch detection, not
  adversarial collision resistance or authenticity.
- The model covers one upgrade from an unchanged old record. Later edits,
  chained upgrades, open enums, payloads, partial sidecar loss, and garbage
  collection of expired sidecars remain open.
- The sidecar and primary upgraded record must be committed atomically for a
  real storage adapter. This spike models their byte accounting, not a durable
  transaction protocol.
- The direct-ID control is a minimal bit pack. A format that normally stores a
  full `uint16` wire ID may save more bytes, so deployment must measure against
  its actual framing.
- This is a standalone Go model and generator. It does not prove that a useful
  Hybrid enum/API subset can be recovered from source without extra metadata.

AI assistance: the implementation, tests, measurements, and this write-up were
prepared with Codex for the submitting GitHub account.
