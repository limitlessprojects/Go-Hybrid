// ============================================================================
// type-selector-undefined-reject — Checker corpus
//
// PURPOSE: the #5198 regression itself. `pt` declares one method, `get`, and
// the program selects `pt.nope`, which is neither a declared method nor an
// associated function. The checker used to accept it and `go build` then failed
// with `type pt has no field or method nope`, so the acceptance violated the
// accepted-implies-buildable contract.
//
// ---- Why this is a REJECT ----
//  1. The base is a type name, so the selector is read against `pt`'s method
//     set rather than against a value's fields and methods.
//  2. `nope` is not in that method set, so Go refuses the selector.
//  3. Note the contrast with `type-selector-method-accept`: the same shape with
//     a declared method must still pass, so the rule cannot be a blanket
//     refusal of `Type.name`.
//
// EXPECTED-VERDICT: REJECT BUILDABLE
// EXPECTED-DIAGNOSTIC: HYB-E1002
// ============================================================================

package main

import "fmt"

struct pt {
    v int
}

fn (b pt) get() int {
    return b.v
}

fn main() {
    f := pt.nope
    fmt.println(f(pt{v: 4}))
}
