// ============================================================================
// foreign-package-var-write-via-composite-literal — Checker corpus
// (soundness issue #4930, second alias follow-up on PR #4931: a falsifier
// measured the binding-level alias fix still accepting every form below,
// with `go build -race` firing 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// COMPOSITE LITERAL. `v := [][]string{os.args}` builds a fresh outer
// slice, but its element IS the package variable's backing array — a
// write through `v[0][0]` writes `os.Args`. Provenance is therefore a
// property of the VALUE, not only of bindings: a composite literal
// (slice, array, map or struct) that contains a curated package
// variable, or a binding already carrying its provenance, at any
// nesting depth confers that provenance on the binding it lands in,
// and a projection back out of such a container (`s := v[0]`,
// `s := h.xs`) carries it too.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through a composite literal that
// embeds a curated package variable is rejected outside `managed(...)`
// (HYB-E3014).
//   [W1] `v := [][]string{os.args}; v[0][0] = "x"` — the variable
//        itself as a literal element: REJECT.
//   [W2] `h := holder{xs: os.args}; h.xs[0] = "x"` — the variable as a
//        struct literal field: REJECT.
//   [W3] `v := [][]string{xs}; v[0][0] = "x"` where `xs := os.args` —
//        the literal holds a direct alias binding: REJECT.
//   [W4] `s := v[0]; s[0] = "x"` — element projected back out of the
//        tainted literal: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   literals of clean values, projections of clean containers, writes
//   inside `managed(...)`, and a rebind of the container to a clean
//   value (provenance follows the latest value).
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

struct holder {
    xs []string
}

fn main() {
    v := [][]string{os.args}
    v[0][0] = "x"                       // WRITE SITE [W1] — VIOLATION: variable embedded in a slice literal
    h := holder{xs: os.args}
    h.xs[0] = "x"                       // WRITE SITE [W2] — VIOLATION: variable embedded in a struct literal field
    xs := os.args
    w := [][]string{xs}
    w[0][0] = "x"                       // WRITE SITE [W3] — VIOLATION: literal holding a direct alias
    s := v[0]
    s[0] = "x"                          // WRITE SITE [W4] — VIOLATION: element projected out of the tainted literal
    _ = s
}
