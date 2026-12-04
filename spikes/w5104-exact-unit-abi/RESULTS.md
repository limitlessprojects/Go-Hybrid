# Spike Results — #5104: exact, checked unit contract for integer foreign calls

**Proposal:** [#5104](https://github.com/limitlessprojects/Go-Hybrid/issues/5104) `[wildcard] Make integer foreign-call units an exact, checked ABI contract`
**Track:** Wildcard (M1 proof review + M2 mock bridge). Independent verification package, not the proposal itself.
**Scope:** the arithmetic predicate and a synthesized adapter. No Hybrid compiler change: interval/congruence facts must still be inferred by the checker, which is out of this package's reach.

## Pre-registered hypotheses and declared falsifiers

Committed before any code in this directory ran (AGENTS.md prime directive: pre-register, then measure).

| ID | Hypothesis | Declared falsifier | Status |
|----|------------|--------------------|--------|
| **H1** | The certificate predicate (dimensions match, nonempty admitted domain `L <= x <= U, x = r mod s`, `(a*f+b) % d == 0`, `a*s % d == 0` for two or more inputs, endpoint outputs inside the destination range) agrees with an exact-rational enumerating oracle on every one of the **63,000** small-domain contracts (`lo,hi in [-4,4]`, `s in [1,4]`, `r in [0,s)`, `a in [-3,3]`, `b in [-2,2]`, `d in [1,4]`, destination `[-4,3]`). | Any contract where `certify` and the oracle disagree. | PENDING |
| **H1b** | An empty admitted domain is refused with its own reason (the proposal's prototype accepts it vacuously; the proposal itself says a real binding should flag it as unreachable). | An empty domain reported accepted, or reported with any other reason. | PENDING |
| **H2** | The generated Go adapter, using 128-bit magnitude intermediates (`math/bits`, no `big.Int`, no `cgo`), returns exactly the oracle answer for **every admitted input** of every accepted contract in the same 63,000-contract sweep, and never wraps: inputs outside the certified domain are refused, and any obligation failure is an error rather than a value. | Any adapter value that differs from the exact rational oracle, any silent wraparound, any accepted nonintegral or overflowing conversion. | PENDING |
| **H2b** | The adapter is exact at the signed 64-bit edges: a product that overflows `int64` but has an exact representable quotient is accepted and converted; destination overflow, negation of `MinInt64`, and an empty domain at `MaxInt64` are refused by the certificate, not by a runtime panic. | Any panic, any wrap, any accepted out-of-range endpoint. | PENDING |
| **H3** | The four M2 scenarios behave as the proposal requires: milliseconds **known** to be a multiple of 1000 are accepted at the mock bridge; the same range with an **unconstrained** millisecond step (`s=1`) is refused; scaling `0..65535` seconds to milliseconds into a `u16` destination is refused; the affine Fahrenheit->Celsius conversion is accepted on its exact residue class and refused on its unrestricted twin. | Any wrong verdict, or a refused value that still reaches the foreign function. | PENDING |

Agreement with the prototype in the issue is deliberate on the predicate, but **not assumed**: this package re-derives it and compares it to an independent enumerating rational oracle. The one intentional divergence is H1b (empty domains are refused, not vacuously accepted).

## Layout

| Path | What it is |
|------|------------|
| `unit_contract.py` | Certificate predicate (checker stand-in), exact-rational oracle, M2 scenarios, `--check [--live-go]` runner |
| `tests/test_w5104_contract.py` | H1/H1b exhaustive agreement, witnesses, boundaries, H3 scenarios, live Go integration |
| `work/contract.go` | Go certificate + adapter with 128-bit `math/bits` intermediates |
| `work/mock_bridge.go` | Mock foreign call with explicit unit declarations |
| `work/contract_test.go` | H2/H2b/H3 in Go |

## How to run

```bash
python3 spikes/w5104-exact-unit-abi/unit_contract.py --check --live-go
python3 -m unittest discover -s spikes/w5104-exact-unit-abi/tests -p 'test_*.py' -v
cd spikes/w5104-exact-unit-abi/work && go test ./... && go vet ./...
```

## Results

*(filled in after the runs below; nothing in this section existed when the hypotheses above were committed.)*
