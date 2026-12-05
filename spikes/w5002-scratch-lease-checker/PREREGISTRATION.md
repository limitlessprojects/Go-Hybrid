# Pre-registration

Recorded before implementation.

## Admitted fragment

- A bounded, monomorphic schedule of scratch requirements.
- Every requirement names a lease and supplies size, alignment, and a
  half-open lifetime in schedule units.
- A certificate supplies one byte offset for every requirement.
- Accepted programs have a fixed scratch byte count, power-of-two alignments,
  call effects with known zero heap allocations, and no escaped lease.
- Unknown callees, nonzero allocation counts, missing or duplicate placements,
  live overlap, misalignment, arithmetic overflow, and out-of-bounds spans are
  rejected.

## Hypotheses

### P1 - certificate validity

The checker accepts all three positive fixture families:

1. a linear schedule where an expired slot is reused;
2. a fan-out/fan-in schedule where both branches remain live and a later lease
   reuses an earlier offset; and
3. a bounded loop where each iteration ends before the next begins.

It rejects every declared mutation with a stable diagnostic code.

### P2 - independent overlap decision

For a deterministic exhaustive/random corpus of small leases, the checker's
overlap decision must match an independent byte-by-time oracle. The corpus must
include zero-size spans, adjacent lifetimes, adjacent addresses, equal offsets,
and negated comparison boundaries.

### P3 - the motivating runtime fixture

For all 256 byte seeds, the fan-out/fan-in kernel built through a valid
placements plan must match a three-array reference. Forcing the two live branch
leases to offset zero must change every output while continuing to allocate zero
bytes per kernel call. This demonstrates why allocation counting alone is not a
valid placement check.

## Mandatory falsifiers

1. Any accepted live overlap falsifies P1/P2.
2. Any accepted escape, unknown call effect, nonzero allocation summary, or
   out-of-range offset falsifies P1.
3. Any mismatch with the three-array reference falsifies P3.
4. If the deliberately overlapping layout happens to agree, the negative
   control is invalid.
5. A byte-at-a-time oracle disagreement falsifies P2.

## Scope limits

The spike models certificate checking, not lifetime extraction from Hybrid and
not arbitrary Go call-graph analysis. Zero allocations after setup does not prove
the buffer remains off the heap for every caller. The runtime figure is limited
to this fixture, Go version, and host.

