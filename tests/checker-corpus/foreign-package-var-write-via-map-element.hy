// ============================================================================
// foreign-package-var-write-via-map-element — Checker corpus (soundness
// issue #4930, second alias follow-up on PR #4931: a falsifier measured
// the binding-level alias fix still accepting the form below, with
// `go build -race` firing 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// CONTAINER ELEMENT STORE. `m["k"] = os.args` does not write the
// variable — it reads its value into the map — but it puts the
// variable's backing array INSIDE the map's value, so the later
// `m["k"][0] = "x"` writes `os.Args`. The checker therefore records
// provenance at the store: storing a value that carries a curated
// package variable's provenance into an element or field of a local
// container taints the container's root binding, and a write through
// any element or field of that root resolves to the variable.
//
// Granularity is the whole root binding (the checker keeps no
// per-element provenance map): one tainted element taints the
// container until the root itself is rebound to a clean value, and
// storing a clean value into one element does not clear the mark.
// The same recording covers slice element stores (`v[0] = os.args`)
// and struct field stores (`h.xs = os.args`).
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through a container element that
// holds a curated package variable is rejected outside `managed(...)`
// (HYB-E3014).
//   [W1] `m["k"] = os.args; m["k"][0] = "x"` — write through the very
//        element the variable was stored into: REJECT.
//   [W2] `s := m["k"]; s[0] = "x"` — element read back out of the
//        tainted map, then written through: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   the store ALONE (never written through) stays legal — tracking is
//   not a ban on storing; maps holding only clean values; a rebind of
//   the map to a clean value clears the mark.
//
// ---- Expected verdict (registered 2026-11-29 with the fix) ----
// EXPECTED-VERDICT: REJECT PKGVAR
//   REJECT — the FIRST error carries tier0_rule PKGVAR (HYB-E3014).
//   Legal routes: copy the value into a local and write to the copy,
//   pass state explicitly (parameter / channel), or take the explicit
//   auditable hatch `managed("why", "mutex"|"interop")`.
//
// ---- Annotations / managed ----
//   lifetime annotations: 0. `managed` blocks: 0 — as written the program
//   NEEDS one of the legal routes. No expected runtime output is pinned:
//   this is a checker-verdict test, not an execution test.
// ============================================================================

fn main() {
    m := map[string][]string{}
    m["k"] = os.args
    m["k"][0] = "x"                     // WRITE SITE [W1] — VIOLATION: write through the stored element
    s := m["k"]
    s[0] = "x"                          // WRITE SITE [W2] — VIOLATION: element read back out, then written through
    _ = s
}
