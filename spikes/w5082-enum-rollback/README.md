# Enum rollback budget — standalone Go feasibility prototype for Go-Hybrid #5082

This AI-assisted prototype implements the finite closed-enum model in https://github.com/limitlessprojects/Go-Hybrid/issues/5082. It is not a modification of the Hybrid compiler, an accepted bounty submission, or a claim of authorship of the original proposal.

## Algorithm

Validate distinct immutable version identifiers, distinct stable wire IDs in each closed schema, and a total map from old IDs to known new IDs. Group old IDs by destination and sort each group in increasing numeric wire ID order. For a nonempty group of size k the fixed width is `bits.Len(uint(k-1))`. An empty group has no possible downgrade. A group of size one needs no rank. A requested zero-bit rollback rejects a map containing any group of size greater than one.

The inverse lookup takes the new ID and the rank. It rejects unknown/unreachable IDs and unused bit patterns (for example rank 3 in a group of size 3). The schema pair fingerprint uses a domain-separated SHA-256 digest of length-delimited version identifiers, the sorted new ID set, and the sorted old-to-new mapping; declaration and mapping order cannot change it. This is an identity check, not cryptographic authentication.

The frame contains a 32-byte fingerprint followed by MSB-first ranks, with zero padding to the next byte. The decoder requires unchanged new records in their original order and rejects truncated frames, trailing bytes, nonzero padding and mismatched fingerprints. It cannot detect all changed/reordered records or arbitrary corruption of valid ranks. External framing must associate the correct records and sidecars and keep them together across rollback. Version identifiers must represent immutable schemas. Open enums, payloads, edited records, chained upgrades, generated compiler adapters, persistence and production wire compatibility are out of scope.

## Cost

For the five-tag example, the three reachable destination groups have widths 2, 0, 0. For seven example records with five ambiguous records, the encoded ranks occupy 10 bits, rounded to two bytes. Adding the 32-byte fingerprint yields 34 bytes, versus 28 bytes for seven raw uint32 old IDs; a compact fixed-width ordinal baseline for five old tags uses only 21 bits (3 bytes), excluding metadata. The prototype therefore does not claim universal savings. For N records and A ambiguous records in this fixture, the total sidecar cost is 32 + ceil(2A/8) bytes. Against raw uint32 old IDs the comparison is 4N; against a packed three-bit ordinal it is ceil(3N/8), before that baseline's own schema metadata. Compare equivalent metadata and framing in real deployment. Shared schema metadata could reduce overhead but is not implemented here. If framing defeats savings, the budget report is still useful.

## Reproduce

Requires Go 1.23 or later; standard library only.

```sh
go test -v ./...
go vet ./...
```

Tests cover independent construction of two bridge instances from differently ordered declarations/mappings, invalid ranks, wrong schema pairs, unknown IDs, malformed frames, invalid maps, zero-bit groups and exhaustive maps for 1–6 old and 1–4 new tags. This checks the fixed-width per-group lower bound, not optimal variable-length, stream or entropy coding. No Hybrid compiler build or upstream CI has been run.
