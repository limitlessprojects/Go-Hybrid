// ===========================================================================
// foreign-package-var-write-via-multi-result — Checker corpus
// (soundness issue #4930, fourth alias follow-up on PR #4931: a
// falsifier measured the callee-return fix still accepting the form
// below, with `go build -race` firing 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through
// ONE POSITION of a multi-result callee's return. The third
// follow-up's return scan bailed out entirely unless the callee had
// exactly one result (`results.len() != 1`), so the same value with
// one extra result — `fn get() ([]string, bool) { return os.args,
// true }` — skipped the scan and handed the variable's storage to
// the caller undiagnosed.
//
// A multi-value define or rebind now judges EACH result position
// against the callee's return expressions at that same position:
// the binding at a position whose returns reference the variable
// directly carries its provenance, and a binding at a clean
// position stays clean — the fix is per-position, not a taint of
// every result (and not the first-result-only scan, which would
// miss a variable returned at any later position).
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through the binding at a
// result position whose callee returns a curated package variable
// at that position is rejected outside `managed(...)` (HYB-E3014).
//   [W1] `ys, ok := get(); ys[0] = "x"` where `get` returns
//        `os.args, true` — the variable at position 0: REJECT.
//   [W2] `ok, ys := get2(); ys[0] = "x"` where `get2` returns
//        `true, os.args` — the variable at position 1: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   a multi-result callee returning only clean values, and a write
//   through the CLEAN position of a mixed callee (`return os.args,
//   []string{"x"}` — write through the second binding), stay legal.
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

fn get() ([]string, bool) {
    return os.args, true
}

fn get2() (bool, []string) {
    return true, os.args
}

fn main() {
    ys, ok := get()
    if ok {
        ys[0] = "x"                   // WRITE SITE [W1] — VIOLATION: variable returned at position 0 of a two-result callee
    }
    ok2, zs := get2()
    if ok2 {
        zs[0] = "x"                   // WRITE SITE [W2] — VIOLATION: variable returned at position 1 of a two-result callee
    }
    _ = zs
}
