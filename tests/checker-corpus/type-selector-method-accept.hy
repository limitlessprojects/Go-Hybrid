// ============================================================================
// type-selector-method-accept — Checker corpus
//
// PURPOSE: the counterpart of the two REJECT rows above. A selector on a type
// name IS legal when it names a declared method: `pt.get` is a method
// expression whose first argument is the receiver. The #5198 rule must refuse
// only the names that are not in the type's method set, so this program has to
// keep passing — a blanket refusal of every `Type.name` selector would reject
// the language's own method expressions.
//
// ---- Why this is an ACCEPT ----
//  1. `pt` is a declared struct and `get` is declared on it with a value
//     receiver, so `get` is in the method set of `pt`.
//  2. `f := pt.get` binds that method expression; `f(pt{v: 4})` supplies the
//     receiver as argument 0, which is the Go method-expression contract.
//
// EXPECTED-VERDICT: ACCEPT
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
    f := pt.get
    fmt.println(f(pt{v: 4}))
}
