// ============================================================================
// type-selector-field-reject — Checker corpus
//
// PURPOSE: selecting a field on a type name (`pt.v`) is not a method
// expression and cannot build: the method set of a type name holds methods
// only, so `pt.v` has to be refused at check time rather than surfacing later
// as a `go build` failure. Before this row, `hyb check` passed it with 0
// diagnostics and `go build` then rejected it — accepted-but-unbuildable.
//
// ---- Why this is a REJECT ----
//  1. `pt` is a declared struct, so the base of the selector is a type name
//     rather than a value.
//  2. `v` is a field of `pt`, and a field is not in the method set of a type
//     name: Go refuses `pt.v` outright.
//  3. Refusing it keeps the accepted-implies-buildable contract: a program the
//     checker accepts must build.
//
// EXPECTED-VERDICT: REJECT BUILDABLE
// EXPECTED-DIAGNOSTIC: HYB-E1002
// ============================================================================

package main

import "fmt"

struct pt {
    v int
}

fn main() {
    fmt.println(pt.v)
}
