// Package unitcontract is the checker-side certificate and the exact adapter
// for #5104: integer foreign-call units as a checked ABI contract.
//
// A binding author declares an admitted source domain (L <= x <= U and
// x = Residue mod Step), an affine conversion y = (Scale*x + Offset) / Divisor,
// and the destination representable range. Certify either proves the conversion
// exact and in range for every admitted input (with concrete witness inputs when
// it refuses) or rejects the declaration. The adapter is the code a checker
// would synthesize for a certified declaration; it uses 128-bit magnitude
// intermediates only (math/bits, no big.Int, no cgo), so no intermediate can
// round or wrap.
//
// The declaration is trusted input from the binding author: this package does
// not prove that a foreign implementation obeys its declared unit.
package unitcontract

import (
	"errors"
	"fmt"
	"math"
	"math/bits"
)

// Rational is the declared affine conversion y = (Scale*x + Offset) / Divisor.
type Rational struct {
	Scale, Offset, Divisor int64
}

// Declaration describes one integer scalar bridge. Residue may be any int64;
// it is normalized into [0, Step) before use, so r and r mod Step are the same
// declaration.
type Declaration struct {
	SourceDimension string
	TargetDimension string
	Lo, Hi          int64 // admitted source bounds, Lo <= Hi
	Residue, Step   int64 // x = Residue (mod Step), 0 <= Residue < Step
	Conv            Rational
	OutLo, OutHi    int64 // destination representable range (signedness included)
}

// Refusal names why a declaration was not certified and, where one exists, a
// concrete admitted input that violates the contract.
type Refusal struct {
	Code  string
	Input *int64
}

func (r *Refusal) Error() string {
	if r.Input == nil {
		return "unit contract: " + r.Code
	}
	return fmt.Sprintf("unit contract: %s at admitted input %d", r.Code, *r.Input)
}

var (
	ErrUninitialized = errors.New("unit contract: uninitialized adapter")
	ErrOutsideDomain = errors.New("unit contract: input outside the certified domain")
	ErrObligation    = errors.New("unit contract: conversion obligation failed")
)

// Certify returns nil when the declaration is exact and in range for every
// admitted input, and a *Refusal otherwise. Checking the two admitted
// endpoints f and l suffices: every admitted input is f + k*Step, and once
// (Scale*f+Offset) and Scale*Step are both divisible by Divisor the same holds
// for every input, so monotonicity bounds the whole domain by the endpoints.
func Certify(d Declaration) *Refusal {
	refuse := func(code string, input *int64) *Refusal { return &Refusal{Code: code, Input: input} }
	if d.SourceDimension == "" || d.SourceDimension != d.TargetDimension {
		return refuse("unknown or unequal dimensions", nil)
	}
	if d.Step <= 0 || d.Conv.Divisor <= 0 || d.Lo > d.Hi || d.OutLo > d.OutHi {
		return refuse("invalid declaration", nil)
	}
	// The residue names a class, not a literal value: r and r mod Step admit
	// the same inputs, so a binding may spell it either way.
	res := d.Residue % d.Step
	if res < 0 {
		res += d.Step
	}
	step := uint64(d.Step)
	f := i128FromInt64(d.Lo)
	f.addSigned(int64(i128FromInt64(res).subInt64(d.Lo).modResidue(step)))
	l := i128FromInt64(d.Hi)
	l.addSigned(-int64(i128FromInt64(d.Hi).subInt64(res).modResidue(step)))
	if f.cmp(l) > 0 {
		// Mathematically vacuous (the proposal's prototype accepts it), but a
		// real binding can never reach this call, so it is refused here.
		return refuse("empty admitted domain", nil)
	}
	first, _ := f.int64() // f lies in [Lo, Hi] whenever the domain is nonempty
	last, _ := l.int64()

	yf := conversion(d, first)
	if yf.modResidue(uint64(d.Conv.Divisor)) != 0 {
		return refuse("nonintegral conversion", &first)
	}
	next := first
	if first != last {
		// Every admitted input is first + k*Step; the second input's failure
		// is exactly Scale*Step not divisible by Divisor.
		next = first + d.Step // <= last, so no overflow
		if conversion(d, next).modResidue(uint64(d.Conv.Divisor)) != 0 {
			return refuse("nonintegral conversion", &next)
		}
	}
	for _, x := range [2]int64{first, last} {
		q, ok := conversion(d, x).divExact(uint64(d.Conv.Divisor))
		if !ok || q < d.OutLo || q > d.OutHi {
			x := x
			return refuse("destination range exceeded", &x)
		}
	}
	return nil
}

func conversion(d Declaration, x int64) i128 {
	y := i128FromInt64(d.Conv.Scale).mulInt64(x)
	y.addSigned(d.Conv.Offset)
	return y
}

// Adapter is the exact conversion a checker emits for a certified declaration.
type Adapter struct {
	decl Declaration
}

// NewAdapter certifies the declaration and returns the adapter.
func NewAdapter(d Declaration) (*Adapter, error) {
	if r := Certify(d); r != nil {
		return nil, r
	}
	return &Adapter{decl: d}, nil
}

// Convert maps one admitted input to its exact destination value. Obligations
// the certificate discharged statically are re-checked here, so a wrong
// declaration cannot emit an out-of-contract value.
func (a *Adapter) Convert(x int64) (int64, error) {
	if a == nil {
		return 0, ErrUninitialized
	}
	d := a.decl
	if x < d.Lo || x > d.Hi ||
		i128FromInt64(x).subInt64(d.Residue).modResidue(uint64(d.Step)) != 0 {
		return 0, ErrOutsideDomain
	}
	q, ok := conversion(d, x).divExact(uint64(d.Conv.Divisor))
	if !ok {
		return 0, ErrObligation
	}
	if q < d.OutLo || q > d.OutHi {
		return 0, ErrObligation
	}
	return q, nil
}

// Bridge is the mock foreign call: the adapter converts, then a foreign routine
// receives only values inside the declared destination range.
type Bridge struct {
	Adapter *Adapter
	foreign func(int64)
}

// NewBridge certifies the declaration and wires the foreign routine.
func NewBridge(d Declaration, foreign func(int64)) (*Bridge, error) {
	a, err := NewAdapter(d)
	if err != nil {
		return nil, err
	}
	return &Bridge{Adapter: a, foreign: foreign}, nil
}

// Call converts and hands the value to the foreign routine; a refused input
// never reaches it.
func (b *Bridge) Call(x int64) error {
	y, err := b.Adapter.Convert(x)
	if err != nil {
		return err
	}
	b.foreign(y)
	return nil
}

// --- exact 128-bit integer arithmetic (no big.Int, no cgo) -----------------

// u128 is an unsigned 128-bit magnitude.
type u128 struct{ hi, lo uint64 }

func u128From64(v uint64) u128 { return u128{0, v} }

func (a u128) isZero() bool { return a.hi == 0 && a.lo == 0 }

func (a u128) cmp(b u128) int {
	if a.hi != b.hi {
		if a.hi < b.hi {
			return -1
		}
		return 1
	}
	if a.lo != b.lo {
		if a.lo < b.lo {
			return -1
		}
		return 1
	}
	return 0
}

func (a u128) add(b u128) u128 {
	lo, carry := bits.Add64(a.lo, b.lo, 0)
	hi, _ := bits.Add64(a.hi, b.hi, carry)
	return u128{hi, lo}
}

func (a u128) sub(b u128) u128 {
	lo, borrow := bits.Sub64(a.lo, b.lo, 0)
	hi, _ := bits.Sub64(a.hi, b.hi, borrow)
	return u128{hi, lo}
}

func mulU128(a, b uint64) u128 {
	hi, lo := bits.Mul64(a, b)
	return u128{hi, lo}
}

// modStep returns (2*rem + bit) mod d for rem < d, without letting 2*rem
// overflow. d must be positive.
func modStep(rem, bit, d uint64) uint64 {
	var doubled uint64
	if rem >= d-rem { // 2*rem >= d; 2*rem-d = rem-(d-rem)
		doubled = rem - (d - rem)
	} else {
		doubled = rem << 1
	}
	if doubled == d-1 && bit == 1 {
		return 0
	}
	return doubled + bit
}

// mod returns a mod d by 128-bit long division.
func (a u128) mod(d uint64) uint64 {
	rem := uint64(0)
	for i := 63; i >= 0; i-- {
		rem = modStep(rem, (a.hi>>uint(i))&1, d)
	}
	for i := 63; i >= 0; i-- {
		rem = modStep(rem, (a.lo>>uint(i))&1, d)
	}
	return rem
}

// divMod divides a by d, returning the 128-bit quotient and the remainder.
func (a u128) divMod(d uint64) (u128, uint64) {
	var q u128
	rem := uint64(0)
	for i := 127; i >= 0; i-- {
		var bit uint64
		if i >= 64 {
			bit = (a.hi >> uint(i-64)) & 1
		} else {
			bit = (a.lo >> uint(i)) & 1
		}
		w := rem<<1 | bit
		carry := rem >> 63
		if carry == 1 || w >= d {
			// rem < d implies 2*rem+bit < 2d, so one subtraction suffices.
			// carry==1 means 2*rem+bit >= 2^64 > d; the wrapped difference
			// is the true remainder because it is < d <= 2^64-1.
			rem = w - d
			if i >= 64 {
				q.hi |= 1 << uint(i-64)
			} else {
				q.lo |= 1 << uint(i)
			}
		} else {
			rem = w
		}
	}
	return q, rem
}

// i128 is a signed 128-bit integer held as a sign and a magnitude.
type i128 struct {
	neg bool
	mag u128
}

func i128FromInt64(v int64) i128 {
	return i128{neg: v < 0, mag: u128From64(mag64(v))}
}

// mag64 returns |v| as an unsigned magnitude (MinInt64 maps to 2^63).
func mag64(v int64) uint64 {
	if v < 0 {
		return uint64(-v)
	}
	return uint64(v)
}

func (x *i128) addSigned(v int64) {
	if v == 0 {
		return
	}
	m := u128From64(mag64(v))
	if x.mag.isZero() {
		x.neg = v < 0
		x.mag = m
		return
	}
	if (v < 0) == x.neg {
		x.mag = x.mag.add(m)
		return
	}
	if x.mag.cmp(m) >= 0 {
		x.mag = x.mag.sub(m)
		if x.mag.isZero() {
			x.neg = false
		}
		return
	}
	x.mag = m.sub(x.mag)
	x.neg = v < 0
}

func (x i128) subInt64(v int64) i128 {
	if v == math.MinInt64 {
		// -MinInt64 has no positive int64 value; add 2^63 back in two pieces.
		x.addSigned(math.MaxInt64)
		x.addSigned(1)
		return x
	}
	x.addSigned(-v)
	return x
}

func (x i128) mulInt64(v int64) i128 {
	m := i128{neg: x.neg != (v < 0), mag: mulU128(x.mag.lo, mag64(v))}
	if m.mag.isZero() {
		m.neg = false // keep zero canonical so comparisons stay total
	}
	return m
}

// modResidue returns the nonnegative residue of x modulo d (d > 0).
func (x i128) modResidue(d uint64) uint64 {
	r := x.mag.mod(d)
	if x.neg && r != 0 {
		return d - r
	}
	return r
}

func (x i128) cmp(y i128) int {
	if x.neg != y.neg {
		if x.neg {
			return -1
		}
		return 1
	}
	c := x.mag.cmp(y.mag)
	if x.neg {
		return -c
	}
	return c
}

func (x i128) int64() (int64, bool) {
	if x.mag.hi != 0 || x.mag.lo > 1<<63 {
		return 0, false
	}
	if x.neg {
		return int64(-x.mag.lo), true
	}
	if x.mag.lo > math.MaxInt64 {
		return 0, false
	}
	return int64(x.mag.lo), true
}

// divExact returns x/d when the division is exact and the quotient fits int64.
func (x i128) divExact(d uint64) (int64, bool) {
	q, r := x.mag.divMod(d)
	if r != 0 || q.hi != 0 || q.lo > 1<<63 {
		return 0, false
	}
	if x.neg {
		return int64(-q.lo), true
	}
	if q.lo > math.MaxInt64 {
		return 0, false
	}
	return int64(q.lo), true
}
