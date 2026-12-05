package unitcontract

// MockBridge is the M2 shape: one foreign scalar call per bridge, the unit
// declaration attached to the binding, and a foreign routine that must only
// ever see values inside the declared destination range.
//
// A Go/Rust mock cannot share the real ABI, so this mirrors what the checker
// would have to guarantee at the boundary: conversion first, foreign call
// second, and no path from a refused input to the foreign routine.

import "fmt"

// ForeignTimeout is the mock foreign implementation: it takes a timeout in
// whole seconds and records every value it is handed.
type ForeignTimeout struct {
	Seen []int64
}

func (f *ForeignTimeout) SetTimeoutSeconds(s int64) {
	f.Seen = append(f.Seen, s)
}

// TimeoutBinding wires a Go millisecond caller to the seconds-based foreign
// routine through a certified adapter.
type TimeoutBinding struct {
	Bridge  *Bridge
	Foreign *ForeignTimeout
}

// NewTimeoutBinding declares milliseconds -> seconds. Declaring Step 1000 is
// the caller's claim that every millisecond value it passes is a whole second;
// the certificate refuses the binding otherwise.
func NewTimeoutBinding(foreign *ForeignTimeout, loMs, hiMs, stepMs int64) (*TimeoutBinding, error) {
	b, err := NewBridge(Declaration{
		SourceDimension: "time",
		TargetDimension: "time",
		Lo:              loMs,
		Hi:              hiMs,
		Residue:         0,
		Step:            stepMs,
		Conv:            Rational{Scale: 1, Offset: 0, Divisor: 1000},
		OutLo:           0,
		OutHi:           60,
	}, foreign.SetTimeoutSeconds)
	if err != nil {
		return nil, fmt.Errorf("timeout binding refused: %w", err)
	}
	return &TimeoutBinding{Bridge: b, Foreign: foreign}, nil
}
