# Spike Results — #5104: exact, checked unit contract for integer foreign calls

**Proposal:** [#5104](https://github.com/limitlessprojects/Go-Hybrid/issues/5104) `[wildcard] Make integer foreign-call units an exact, checked ABI contract`
**Track:** Wildcard (M1 proof review + M2 mock bridge). Independent verification package, not the proposal itself.
**Scope:** the arithmetic predicate and a synthesized adapter. No Hybrid compiler change: interval/congruence facts must still be inferred by the checker, which is out of this package's reach.

## Pre-registered hypotheses and declared falsifiers

Committed before any code in this directory ran (AGENTS.md prime directive: pre-register, then measure).

| ID | Hypothesis | Declared falsifier | Status |
|----|------------|--------------------|--------|
| **H1** | The certificate predicate (dimensions match, nonempty admitted domain `L <= x <= U, x = r mod s`, `(a*f+b) % d == 0`, `a*s % d == 0` for two or more inputs, endpoint outputs inside the destination range) agrees with an exact-rational enumerating oracle on every one of the **63,000** small-domain contracts (`lo,hi in [-4,4]`, `s in [1,4]`, `r in [0,s)`, `a in [-3,3]`, `b in [-2,2]`, `d in [1,4]`, destination `[-4,3]`). | Any contract where `certify` and the oracle disagree. | **PASS** |
| **H1b** | An empty admitted domain is refused with its own reason (the proposal's prototype accepts it vacuously; the proposal itself says a real binding should flag it as unreachable). | An empty domain reported accepted, or reported with any other reason. | **PASS** |
| **H2** | The generated Go adapter, using 128-bit magnitude intermediates (`math/bits`, no `big.Int`, no `cgo`), returns exactly the oracle answer for **every admitted input** of every accepted contract in the same 63,000-contract sweep, and never wraps: inputs outside the certified domain are refused, and any obligation failure is an error rather than a value. | Any adapter value that differs from the exact rational oracle, any silent wraparound, any accepted nonintegral or overflowing conversion. | **PASS** |
| **H2b** | The adapter is exact at the signed 64-bit edges: a product that overflows `int64` but has an exact representable quotient is accepted and converted; destination overflow, negation of `MinInt64`, and an empty domain at `MaxInt64` are refused by the certificate, not by a runtime panic. | Any panic, any wrap, any accepted out-of-range endpoint. | **PASS** |
| **H3** | The four M2 scenarios behave as the proposal requires: milliseconds **known** to be a multiple of 1000 are accepted at the mock bridge; the same range with an **unconstrained** millisecond step (`s=1`) is refused; scaling `0..65535` seconds to milliseconds into a `u16` destination is refused; the affine Fahrenheit->Celsius conversion is accepted on its exact residue class and refused on its unrestricted twin. | Any wrong verdict, or a refused value that still reaches the foreign function. | **PASS** |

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

Environment: Windows 11, Go 1.26.5 windows/amd64, Python 3.14.7. The numbers reported
in the issue thread (63,000 contracts, 17,112 accepted, 11,900 empty domains, 33,988
witnesses) reproduce here; the empty-domain policy is the one intentional divergence (H1b).

### H1 / H1b — certificate vs exact-rational oracle

```
$ python3 spikes/w5104-exact-unit-abi/unit_contract.py --check --live-go
contracts: 63000
accepted: 17112
empty_domains_refused: 11900
witnesses: 33988
  [PASS] accept ms(0..60000, step 1000) -> s
  [PASS] reject ms(0..60000, step 1) -> s
  [PASS] reject s(0..65535) -> ms into u16
  [PASS] accept F(-40..212, step 9, r=32) -> C
  [PASS] reject F(-40..212) -> C unrestricted
live Go: PASS
verified: True
```

Zero disagreements on the full 63,000-contract sweep (H1), every empty domain refused
with its own reason (H1b), and every refusal witness is an admitted input whose
conversion genuinely fails (checked in both languages).

### H2 / H2b — the generated Go adapter, 128-bit intermediates, no big.Int, no cgo

```
$ cd spikes/w5104-exact-unit-abi/work && go test -count=1 -v .
=== RUN   TestH2ExhaustiveSmallDomains
    contract_test.go:116: contracts=63000 accepted=17112 empty=11900 witnesses=33988 adapter_inputs=25424
--- PASS: TestH2ExhaustiveSmallDomains (0.06s)
=== RUN   TestH2bSigned64BitEdges
--- PASS: TestH2bSigned64BitEdges (0.00s)
=== RUN   TestH2SeededWideContracts
    contract_test.go:245: wide contracts: accepted=10013 refused=9987 adapter_samples=577738, oracle agreement
--- PASS: TestH2SeededWideContracts (0.48s)
=== RUN   TestU128AgainstBigInt
--- PASS: TestU128AgainstBigInt (0.01s)
=== RUN   TestH3MockBridgeScenarios
--- PASS: TestH3MockBridgeScenarios (0.00s)
PASS
ok  	hybrid/spikes/w5104-exact-unit-abi	0.633s
```

- Every admitted input of every accepted contract (25,424 adapter calls) equals the
  `math/big` rational oracle; 577,738 further samples across 10,013 wider accepted
  contracts agree; 9,987 constructed inexact contracts are refused and agree with the
  oracle about it.
- Signed-64-bit edges: `MaxInt64*2/2 = MaxInt64` converts (the product overflows
  int64; the 128-bit magnitude does not), `MaxInt64*4/2` is refused as destination
  overflow, `-MinInt64` is refused, `MinInt64*-1/2 = 2^62` converts, `MinInt64^2`
  is refused by the 128-bit path, and `MaxInt64` at step 2 is an empty domain.
- `MinInt64` as an admitted bound with a step above 1 certifies and converts (the
  `i128` subtraction path adds 2^63 rather than negating it); regression
  `TestH2bMinInt64AdmittedDomain`.
- `u128.mod`, `u128.divMod` and `mulU128` agree with `math/big` on 20,000 random
  128-bit operands including the overflow-boundary values.
- `go test -race`: `ok  hybrid/spikes/w5104-exact-unit-abi  4.087s`; `gofmt` and
  `go vet` clean.

### H3 — M2 mock bridge

The four scenarios pass end-to-end through `TimeoutBinding`: milliseconds known to be
multiples of 1000 convert and reach the foreign routine; an off-residue value (1500 ms)
is refused and the foreign routine never sees it; an unconstrained millisecond binding
(`Step 1`) and the `u16` seconds-to-milliseconds binding are refused at construction;
the Fahrenheit->Celsius binding converts F(-40)= -40, F(32)=0, F(212)=100 and its
unrestricted twin is refused as nonintegral.

### Python suite

```
$ python3 -m unittest discover -s spikes/w5104-exact-unit-abi/tests -p 'test_*.py' -v
Ran 8 tests in 1.149s
OK
```

## What this does NOT show (cost honesty)

- **No compiler integration.** The adapter is generated by hand in this spike. A real
  feature needs the Hybrid checker to infer interval and congruence facts
  (`L`, `U`, `s`, `r`) for the caller's admitted domain; unknown facts must yield
  no certificate (the explicitly fallible adapter is the fallback). That propagation is
  the hard part and is untouched here.
- **Foreign metadata is trusted**, as the proposal states. The declaration only says
  what the binding author claims; a lying foreign implementation is out of scope.
- **No Rust leg.** The Rust toolchain on this host is unusable (permission denied), so
  the mock bridge is Go-side only, per the proposal's "one Go/Rust mock bridge"
  latitude. A Rust caller of the same generated adapter is the same arithmetic.
- **No performance claim.** Conversion cost was not measured; the 128-bit path is
  branchy by construction and only matters on coarse boundary calls.
- **The adapter re-checks at runtime** what the certificate proved statically. That is
  deliberate defence in depth for this spike; a production lowering could drop the
  redundant checks once the certificate is trusted end to end.

