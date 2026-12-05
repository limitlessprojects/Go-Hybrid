package unitcontract

import (
	"errors"
	"math"
	"math/big"
	"math/rand"
	"testing"
)

// H2: an independent Go oracle. Enumerates every admitted input and compares
// the exact rational value, using math/big (deliberately a different arithmetic
// path from the adapter's math/bits intermediates). An empty domain is a
// distinct third answer, so a vacuous accept cannot be mistaken for agreement.
func goOracle(d Declaration) (accepted, nonempty bool) {
	// Walk the admitted residue class only (f, f+s, f+2s, ... <= l); for the
	// larger seeded ranges walking every integer would take hours.
	first := d.Lo + ((d.Residue-d.Lo)%d.Step+d.Step)%d.Step
	last := d.Hi - ((d.Hi-d.Residue)%d.Step+d.Step)%d.Step
	for x := first; x <= last; x += d.Step {
		nonempty = true
		n := new(big.Int).Mul(big.NewInt(d.Conv.Scale), big.NewInt(x))
		n.Add(n, big.NewInt(d.Conv.Offset))
		q, r := new(big.Int).QuoRem(n, big.NewInt(d.Conv.Divisor), new(big.Int))
		if r.Sign() != 0 || q.Cmp(big.NewInt(d.OutLo)) < 0 || q.Cmp(big.NewInt(d.OutHi)) > 0 {
			return false, true
		}
		if last-x < d.Step {
			break
		}
	}
	return nonempty, nonempty
}

func TestH2ExhaustiveSmallDomains(t *testing.T) {
	contracts, accepted, empty, witnesses, converted := 0, 0, 0, 0, 0
	for lo := int64(-4); lo <= 4; lo++ {
		for hi := lo; hi <= 4; hi++ {
			for s := int64(1); s <= 4; s++ {
				for r := int64(0); r < s; r++ {
					for a := int64(-3); a <= 3; a++ {
						for b := int64(-2); b <= 2; b++ {
							for dv := int64(1); dv <= 4; dv++ {
								d := Declaration{"time", "time", lo, hi, r, s, Rational{a, b, dv}, -4, 3}
								contracts++
								ref := Certify(d)
								wantAccepted, nonempty := goOracle(d)
								if ref != nil && ref.Input != nil {
									witnesses++
									// A witness must itself be an admitted, failing input.
									x := *ref.Input
									if x < d.Lo || x > d.Hi || (x-d.Residue)%d.Step != 0 {
										t.Fatalf("witness %d not admitted: %+v", x, d)
									}
									n := new(big.Int).Mul(big.NewInt(d.Conv.Scale), big.NewInt(x))
									n.Add(n, big.NewInt(d.Conv.Offset))
									q, rem := new(big.Int).QuoRem(n, big.NewInt(d.Conv.Divisor), new(big.Int))
									if rem.Sign() == 0 && q.Cmp(big.NewInt(d.OutLo)) >= 0 && q.Cmp(big.NewInt(d.OutHi)) <= 0 {
										t.Fatalf("witness %d does not fail: %+v", x, d)
									}
								}
								if !nonempty {
									empty++
									if ref == nil || ref.Code != "empty admitted domain" {
										t.Fatalf("empty domain not refused: %+v -> %v", d, ref)
									}
									continue
								}
								if (ref == nil) != wantAccepted {
									t.Fatalf("certificate disagrees with oracle: %+v ref=%v want=%v", d, ref, wantAccepted)
								}
								if ref != nil {
									continue
								}
								accepted++
								adapter, err := NewAdapter(d)
								if err != nil {
									t.Fatalf("accepted declaration refused by adapter: %+v %v", d, err)
								}
								for x := lo; ; x++ {
									if (x-d.Residue)%d.Step == 0 {
										y, err := adapter.Convert(x)
										if err != nil {
											t.Fatalf("adapter refused admitted input: %+v x=%d %v", d, x, err)
										}
										n := new(big.Int).Mul(big.NewInt(d.Conv.Scale), big.NewInt(x))
										n.Add(n, big.NewInt(d.Conv.Offset))
										q := new(big.Int).Quo(n, big.NewInt(d.Conv.Divisor))
										if q.Cmp(big.NewInt(y)) != 0 {
											t.Fatalf("adapter value %d != oracle %s: %+v x=%d", y, q, d, x)
										}
										converted++
									}
									if x == hi {
										break
									}
								}
								// Inputs outside the certified residue class are refused.
								for _, bad := range []int64{lo - 1, hi + 1} {
									if _, err := adapter.Convert(bad); !errors.Is(err, ErrOutsideDomain) {
										t.Fatalf("out-of-domain input accepted: %+v x=%d", d, bad)
									}
								}
							}
						}
					}
				}
			}
		}
	}
	if contracts != 63000 {
		t.Fatalf("sweep is %d contracts, pre-registered 63000", contracts)
	}
	t.Logf("contracts=%d accepted=%d empty=%d witnesses=%d adapter_inputs=%d",
		contracts, accepted, empty, witnesses, converted)
}

// H2b: signed 64-bit edges. A product that overflows int64 but has an exact
// representable quotient must convert; the impossible declarations must be
// refused by the certificate, never by a wrap or a panic.
func TestH2bSigned64BitEdges(t *testing.T) {
	// 2 * MaxInt64 overflows int64; its quotient by 2 is MaxInt64.
	d := Declaration{"count", "count", math.MaxInt64, math.MaxInt64, 0, 1,
		Rational{2, 0, 2}, 0, math.MaxInt64}
	a, err := NewAdapter(d)
	if err != nil {
		t.Fatalf("overflow-safe exact declaration refused: %v", err)
	}
	if y, err := a.Convert(math.MaxInt64); err != nil || y != math.MaxInt64 {
		t.Fatalf("MaxInt64*2/2 = %d, %v", y, err)
	}

	// Destination overflow: MaxInt64 * 4 / 2 = 2*MaxInt64 exceeds any int64.
	d.Conv = Rational{4, 0, 2}
	if ref := Certify(d); ref == nil || ref.Code != "destination range exceeded" {
		t.Fatalf("destination overflow not refused: %v", ref)
	}

	// Negation of MinInt64 has no int64 representation.
	d = Declaration{"count", "count", math.MinInt64, math.MinInt64, 0, 1,
		Rational{-1, 0, 1}, math.MinInt64, math.MaxInt64}
	if ref := Certify(d); ref == nil || ref.Code != "destination range exceeded" {
		t.Fatalf("MinInt64 negation not refused: %v", ref)
	}

	// MinInt64 * -1 / 2 = 2^62, exactly representable.
	d = Declaration{"count", "count", math.MinInt64, math.MinInt64, 0, 1,
		Rational{-1, 0, 2}, math.MinInt64, math.MaxInt64}
	a, err = NewAdapter(d)
	if err != nil {
		t.Fatalf("MinInt64 negation with exact quotient refused: %v", err)
	}
	if y, err := a.Convert(math.MinInt64); err != nil || y != 1<<62 {
		t.Fatalf("MinInt64*-1/2 = %d, %v", y, err)
	}

	// An endpoint residue sweep at MaxInt64 is empty: nothing pairs.
	d = Declaration{"count", "count", math.MaxInt64, math.MaxInt64, 0, 2,
		Rational{1, 0, 1}, math.MinInt64, math.MaxInt64}
	if ref := Certify(d); ref == nil || ref.Code != "empty admitted domain" {
		t.Fatalf("empty domain at MaxInt64 not refused: %v", ref)
	}

	// The widest magnitude pair: MinInt64 * MinInt64 = 2^126 must be detected
	// by the 128-bit path, not wrapped to 0 by a 64-bit multiply.
	d = Declaration{"count", "count", math.MinInt64, math.MinInt64, 0, 1,
		Rational{math.MinInt64, 0, 1}, math.MinInt64, math.MaxInt64}
	if ref := Certify(d); ref == nil || ref.Code != "destination range exceeded" {
		t.Fatalf("2^126 product not refused: %v", ref)
	}

	// MinInt64 * -1 / 8 = 2^60, exact through the 128-bit intermediates.
	d = Declaration{"count", "count", math.MinInt64, math.MinInt64, 0, 1,
		Rational{-1, 0, 8}, 0, math.MaxInt64}
	a, err = NewAdapter(d)
	if err != nil {
		t.Fatalf("MinInt64 / -8 refused: %v", err)
	}
	if y, err := a.Convert(math.MinInt64); err != nil || y != 1<<60 {
		t.Fatalf("MinInt64/-8 = %d, %v", y, err)
	}
}

// The MinInt64 bound is the one place -v overflows int64: subtracting it must
// add 2^63. It must not turn a nonempty admitted domain into an empty one, or
// reject an admitted input whose residue is spelled as MinInt64.
func TestH2bMinInt64AdmittedDomain(t *testing.T) {
	// MinInt64 is admitted by step 3 (MinInt64 mod 3 = 1).
	d := Declaration{"count", "count", math.MinInt64, math.MinInt64, math.MinInt64, 3,
		Rational{1, 0, 1}, math.MinInt64, math.MaxInt64}
	a, err := NewAdapter(d)
	if err != nil {
		t.Fatalf("nonempty MinInt64 domain refused: %v", err)
	}
	if y, err := a.Convert(math.MinInt64); err != nil || y != math.MinInt64 {
		t.Fatalf("MinInt64 identity = %d, %v", y, err)
	}
	// Residue spelled as MinInt64 names the same class as 1 mod 3; the domain
	// check must normalize it the same way the certificate does.
	d = Declaration{"count", "count", 1, 1, math.MinInt64, 3, Rational{1, 0, 1}, 0, 10}
	if a, err = NewAdapter(d); err != nil {
		t.Fatalf("adapter refused: %v", err)
	}
	if y, err := a.Convert(1); err != nil || y != 1 {
		t.Fatalf("residue spelling rejected an admitted input: %d, %v", y, err)
	}
}

// H2 randomization: larger signed ranges checked against the math/big oracle.
// Half the contracts are built to satisfy the divisibility obligations (so the
// accept path is exercised, not just rejection), half are random and mostly
// refused. Both halves must agree with the oracle.
func TestH2SeededWideContracts(t *testing.T) {
	rng := rand.New(rand.NewSource(5104))
	accepted, refused, checked := 0, 0, 0
	for i := 0; i < 20000; i++ {
		lo := int64(rng.Intn(2_000_001) - 1_000_000)
		dv := int64(rng.Intn(1000) + 1)
		s := dv * int64(rng.Intn(4)+1)
		hi := lo + s*int64(rng.Intn(1000)+1)
		res := int64(rng.Intn(int(s)))
		// a and b are multiples of the divisor, so a*s and a*f+b satisfy the
		// obligations: these are the declarations the checker should accept.
		a := int64(rng.Intn(2001)-1000) * dv
		b := int64(rng.Intn(2001)-1000) * dv
		decl := Declaration{"time", "time", lo, hi, res, s, Rational{a, b, dv}, -1 << 40, 1 << 40}
		ref := Certify(decl) // every other contract is turned inexact below
		if i%2 == 0 {
			decl.Conv.Offset = b + 1 // a*f+b leaves the divisor's multiples
			ref = Certify(decl)
		}
		wantAccepted, nonempty := goOracle(decl)
		if !nonempty {
			t.Fatalf("constructor produced an empty domain: %+v", decl)
		}
		if (ref == nil) != wantAccepted {
			t.Fatalf("certificate disagrees: %+v ref=%v want=%v", decl, ref, wantAccepted)
		}
		if ref != nil {
			refused++
			continue
		}
		accepted++
		adapter, err := NewAdapter(decl)
		if err != nil {
			t.Fatalf("adapter refused certified declaration: %+v %v", decl, err)
		}
		first := decl.Lo + ((decl.Residue-decl.Lo)%decl.Step+decl.Step)%decl.Step
		last := decl.Hi - ((decl.Hi-decl.Residue)%decl.Step+decl.Step)%decl.Step
		stride := (last-first)/decl.Step/64 + 1
		for x := first; x <= last; x += stride * decl.Step {
			y, err := adapter.Convert(x)
			n := new(big.Int).Mul(big.NewInt(decl.Conv.Scale), big.NewInt(x))
			n.Add(n, big.NewInt(decl.Conv.Offset))
			q := new(big.Int).Quo(n, big.NewInt(decl.Conv.Divisor))
			if err != nil || q.Cmp(big.NewInt(y)) != 0 {
				t.Fatalf("adapter %d != oracle %s at x=%d: %+v %v", y, q, x, decl, err)
			}
			checked++
			if last-x < stride*decl.Step {
				break
			}
		}
	}
	if accepted < 5000 || refused < 5000 {
		t.Fatalf("seeded mix lopsided: accepted=%d refused=%d", accepted, refused)
	}
	t.Logf("wide contracts: accepted=%d refused=%d adapter_samples=%d, oracle agreement", accepted, refused, checked)
}

// The 128-bit magnitude arithmetic is the load-bearing replacement for
// big.Int; check mod/divMod/mul directly against math/big on random operands,
// including the values nearest the overflow boundaries.
func TestU128AgainstBigInt(t *testing.T) {
	rng := rand.New(rand.NewSource(51040))
	edges := []uint64{0, 1, 2, 3, 1 << 63, 1<<64 - 1, 1<<64 - 2, 1 << 32}
	sample := func() uint64 {
		if rng.Intn(4) == 0 {
			return edges[rng.Intn(len(edges))]
		}
		return rng.Uint64()
	}
	for i := 0; i < 20000; i++ {
		a := u128{sample(), sample()}
		bv := sample()
		if bv == 0 {
			continue
		}
		wantA := new(big.Int).SetUint64(a.hi)
		wantA.Lsh(wantA, 64)
		wantA.Or(wantA, new(big.Int).SetUint64(a.lo))
		if got, want := a.mod(bv), new(big.Int).Mod(wantA, new(big.Int).SetUint64(bv)).Uint64(); got != want {
			t.Fatalf("mod(%x,%x) = %d, want %d", a, bv, got, want)
		}
		q, r := a.divMod(bv)
		wantQ, wantR := new(big.Int).QuoRem(wantA, new(big.Int).SetUint64(bv), new(big.Int))
		qBig := new(big.Int).SetUint64(q.hi)
		qBig.Lsh(qBig, 64)
		qBig.Or(qBig, new(big.Int).SetUint64(q.lo))
		if qBig.Cmp(wantQ) != 0 || r != wantR.Uint64() {
			t.Fatalf("divMod(%x,%x) = %x,%d want %x,%d", a, bv, q, r, wantQ, wantR)
		}
		x, y := sample(), sample()
		prod := mulU128(x, y)
		wantProd := new(big.Int).Mul(new(big.Int).SetUint64(x), new(big.Int).SetUint64(y))
		gotProd := new(big.Int).SetUint64(prod.hi)
		gotProd.Lsh(gotProd, 64)
		gotProd.Or(gotProd, new(big.Int).SetUint64(prod.lo))
		if gotProd.Cmp(wantProd) != 0 {
			t.Fatalf("mul(%x,%x) = %x, want %x", x, y, prod, wantProd)
		}
	}
}

// H3: the four M2 scenarios through the mock bridge.
func TestH3MockBridgeScenarios(t *testing.T) {
	// Known multiple of 1000: accepted, converted, delivered.
	foreign := &ForeignTimeout{}
	b, err := NewTimeoutBinding(foreign, 0, 60000, 1000)
	if err != nil {
		t.Fatalf("exact timeout binding refused: %v", err)
	}
	for _, ms := range []int64{0, 1000, 60000} {
		if err := b.Bridge.Call(ms); err != nil {
			t.Fatalf("exact call %d refused: %v", ms, err)
		}
	}
	if got := len(foreign.Seen); got != 3 || foreign.Seen[2] != 60 {
		t.Fatalf("foreign saw %v", foreign.Seen)
	}
	// A value outside the declared residue class never reaches the foreign side.
	if err := b.Bridge.Call(1500); !errors.Is(err, ErrOutsideDomain) {
		t.Fatalf("off-residue input accepted: %v", err)
	}
	if len(foreign.Seen) != 3 {
		t.Fatalf("refused value reached the foreign routine: %v", foreign.Seen)
	}

	// Unconstrained milliseconds: rounding would be required, refused.
	if _, err := NewTimeoutBinding(&ForeignTimeout{}, 0, 60000, 1); err == nil {
		t.Fatal("unconstrained millisecond binding accepted")
	}

	// Seconds -> milliseconds into a u16 destination: refused.
	ref := Certify(Declaration{"time", "time", 0, 65535, 0, 1, Rational{1000, 0, 1}, 0, 65535})
	if ref == nil || ref.Code != "destination range exceeded" {
		t.Fatalf("u16 overflow not refused: %v", ref)
	}

	// Affine temperature conversion on its exact residue class.
	c := Declaration{"temperature", "temperature", -40, 212, 32, 9, Rational{5, -160, 9}, -128, 127}
	a, err := NewAdapter(c)
	if err != nil {
		t.Fatalf("Fahrenheit binding refused: %v", err)
	}
	for f, want := range map[int64]int64{-40: -40, 32: 0, 212: 100} {
		got, err := a.Convert(f)
		if err != nil || got != want {
			t.Fatalf("F(%d) = %d, %v; want %d", f, got, err, want)
		}
	}
	// Unrestricted Fahrenheit domain: refused.
	c.Residue, c.Step = 0, 1
	if ref := Certify(c); ref == nil || ref.Code != "nonintegral conversion" {
		t.Fatalf("unrestricted Fahrenheit binding accepted: %v", ref)
	}

	// Zero-value adapter and invalid declarations fail closed.
	var nilAdapter *Adapter
	if _, err := nilAdapter.Convert(0); !errors.Is(err, ErrUninitialized) {
		t.Fatal("nil adapter accepted an input")
	}
	bad := Declaration{"time", "", 0, 1, 0, 1, Rational{1, 0, 1}, 0, 1}
	if ref := Certify(bad); ref == nil || ref.Code != "unknown or unequal dimensions" {
		t.Fatal("dimension mismatch accepted")
	}
	bad = Declaration{"time", "time", 0, 1, 0, 1, Rational{1, 0, 0}, 0, 1}
	if ref := Certify(bad); ref == nil || ref.Code != "invalid declaration" {
		t.Fatal("zero divisor accepted")
	}
	// A residue spelled outside [0, Step) names the same class, not an error.
	normalized := Declaration{"time", "time", 0, 60000, 32, 9, Rational{1, 0, 1000}, 0, 7}
	plain := normalized
	plain.Residue = 5
	if (Certify(normalized) == nil) != (Certify(plain) == nil) {
		t.Fatal("residue spelling changed the verdict")
	}
}
