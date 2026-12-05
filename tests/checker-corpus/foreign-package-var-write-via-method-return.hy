// ===========================================================================
// foreign-package-var-write-via-method-return — Checker corpus
// (soundness issue #4930, fourth alias follow-up on PR #4931: a
// falsifier measured the callee-return fix still accepting the form
// below, with `go build -race` firing 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// METHOD's return value. The third follow-up's return scan
// (`callee_return_package_var`) judges a file-local callee's return
// expressions for direct package-variable references, but it only
// dispatched on `Expr::Ident` callees. A method call's callee is an
// `Expr::Field`, and that branch consulted only the RECEIVER's
// provenance — so a method whose body returns the variable itself
// (`fn (c cfg) get() []string { return os.args }`) handed the
// variable's storage to the caller with no diagnostic at all. This
// is not the documented locals boundary (the value never transits a
// callee local); it is a dispatch that never asked.
//
// The scan now resolves a method callee through `method_decls` —
// the declaration table keyed by (receiver base type, name) that
// the checker fills for receiver'd functions (top-level functions
// live in `fns`; methods are routed away from it so they cannot
// impersonate one) — and runs the same binding-free return scan
// over the method's body, for value and pointer receivers alike.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through a call result whose
// method callee returns a curated package variable directly is
// rejected outside `managed(...)` (HYB-E3014).
//   [W1] `ys := cfg{}.get(); ys[0] = "x"` where the value-receiver
//        method returns `os.args` — REJECT.
//   [W2] `ys := cl.get(); ys[0] = "x"` where the pointer-receiver
//        method returns `os.args` — REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   a method returning a fresh value, and a method returning a
//   receiver FIELD that holds the variable (already rejected before
//   this follow-up, via the receiver's own provenance), keep their
//   verdicts.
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
// ===========================================================================

struct cfg {
    xs []string
}

fn (c cfg) get() []string {
    return os.args
}

fn (c *cfg) getp() []string {
    return os.args
}

fn main() {
    ys := cfg{}.get()
    ys[0] = "x"                       // WRITE SITE [W1] — VIOLATION: value-receiver method returned the variable directly
    cl := cfg{}
    zs := cl.getp()
    zs[0] = "x"                       // WRITE SITE [W2] — VIOLATION: pointer-receiver method returned the variable directly
    _ = zs
}
