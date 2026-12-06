// ============================================================================
// foreign-package-var-write-via-append — Checker corpus (soundness
// issue #4930, third alias follow-up on PR #4931: a falsifier measured
// the container/call-result fix still accepting the forms below, with
// `go build -race` firing 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// NON-SPREAD `append`. `append(dst, xs)` copies the slice HEADER of
// `xs` into the destination, so the destination's new element IS
// `xs` and shares its backing array — unlike the SPREAD form
// `append(dst, xs...)`, which copies the ELEMENTS of `xs` into the
// destination's own storage. The append arm of the provenance
// computation therefore confers the provenance of every non-spread
// argument (the destination's own provenance flows as before), while
// spread arguments confer nothing.
//
// The same distinction governs values RETURNED from a callee: a
// return built as `append([]T{}, src)` hands back `src` itself as
// element 0, so a file-local callee whose return expressions
// reference a package variable directly hands the variable's storage
// to its caller; the spread spelling `append([]T{}, src...)` is a
// genuine fresh copy and stays exempt, as does every return of the
// #194 fresh-copy shape.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through an element placed by a
// non-spread append, or through a call result whose callee returns
// the variable by a non-spread append, is rejected outside
// `managed(...)` (HYB-E3014).
//   [W1] `v = append(v, xs); v[0][0] = "x"` with `xs := os.args` —
//        the alias placed by a non-spread append: REJECT.
//   [W2] `ys := get(); ys[0][0] = "x"` where `get` returns
//        `append([][]string{}, os.args)` — the variable handed back
//        through a call result built on a non-spread append: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   the spread placement (`append(v, xs...)`, race-clean as measured),
//   a non-spread append of a clean value, and callee returns built on
//   the spread spelling all stay legal.
//
// ---- Expected verdict (registered 2026-11-30 with the fix) ----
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

fn get() [][]string {
    return append([][]string{}, os.args)
}

fn main() {
    xs := os.args
    v := [][]string{}
    v = append(v, xs)
    v[0][0] = "x"                       // WRITE SITE [W1] — VIOLATION: write through the element the non-spread append placed
    ys := get()
    ys[0][0] = "x"                      // WRITE SITE [W2] — VIOLATION: callee returned the variable by a non-spread append
    _ = ys
}
