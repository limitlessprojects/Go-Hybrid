# Pre-registration

Recorded before implementing or running the spike.

## Admitted fragment

- Read-only, finite `float64` inputs.
- One `total += value` per element, copied in source order by the reference.
- The only observable result is `total > limit` for one finite threshold.
- Parallel workers maintain an approximate sum and the maximum input magnitude.
- Non-finite input or threshold, an unavailable bound, cancellation near the
  threshold, or unsupported arithmetic must select the source-order replay.

## Hypotheses

### P1 - certified decisions equal source order

For every generated array, worker count, and finite threshold, if the guarded
path certifies a Boolean, that Boolean must equal the source-order result. A
single disagreement or a safety panic fails the hypothesis.

The correctness corpus will include:

- the `[2^53, 1, -2^53]` cancellation witness from #4992;
- all ordered triples over `{-2^53, -1, 0, 1, 2^53}`;
- signed zero, subnormal, near-maximum finite, empty, singleton, and mixed
  magnitude cases;
- deterministic pseudo-random arrays over several lengths and worker counts.

### P2 - the uncertain band replays

For the cancellation witness and near-threshold controls, thresholds one ULP
around the source result must not be certified when the source and an alternate
addition tree can disagree across the comparison. The returned value must still
equal the source-order decision, and the fallback counter must increase.

Far thresholds must certify at least once so the test does not pass by always
replaying.

### P3 - benchmark the complete operation

On a 1,000,000-element deterministic mixed-sign corpus, measure the complete
operation: worker launch, approximate sum, maximum tracking, certificate
construction, and any replay. Compare source order with 2, 4, and 8 workers for
two far thresholds and thresholds one ULP below and above the source result.

The measurement is evidence for this host only. There is no pre-committed speed
requirement: a failure to beat source order is a valid result and must be
reported. The correctness gates remain mandatory.

## Mandatory falsifiers

1. Any certified Boolean different from source order falsifies P1.
2. A threshold inside the claimed uncertainty being certified when alternate
   trees disagree falsifies P2.
3. Deleting the guard must be caught by the correctness corpus.
4. Treating a NaN or infinity as a finite certificate input must be caught.
5. If no far threshold certifies, the positive control is broken.

## Scope limits

The bound and tree are properties of this spike, not a proof for arbitrary
Hybrid lowering. Timing on this machine does not establish behavior on another
architecture, compiler version, dataset, or threshold distribution.

