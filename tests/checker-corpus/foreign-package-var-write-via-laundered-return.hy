// ===========================================================================
// foreign-package-var-write-via-laundered-return — Checker corpus
// (soundness issue #4930, sixth alias follow-up on PR #4931: a
// falsifier re-measured the return scan's coverage and found the
// forms below still accepted, with `go build -race` firing 10/10
// on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// callee that LAUNDERS the variable through its own local before
// returning it. The earlier return scan judged a callee's return
// expressions binding-free — every local name carried nothing — so
// `tmp := os.args; return tmp` handed the variable back invisibly:
// the direct-reference forms were closed, the parked-in-a-local
// form was the disclosed boundary (the falsifier's L1/G3).
//
// The scan is now a return-value provenance SUMMARY: each
// file-local function and method gets a per-position summary
// computed by walking its body in its own binding state with the
// same provenance evaluator (origins, parameter passthrough,
// receiver passthrough, resolved to a fixpoint over the file's
// call graph), and call sites instantiate the summary. A generic
// callee is keyed by declaration, not instantiation, and a method
// keys by (receiver base type, name), so the generic and
// method-route spellings of the laundered form are judged exactly
// like the plain one. (A generic METHOD cannot declare its own
// type parameters — Go forbids it, and the full pipeline rejects
// that spelling as BUILDABLE first — so there is no generic-method
// write site here; that spelling is pinned at checker level in
// hy-check/tests/package_var_write.rs.)
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through the result of a callee
// whose summary hands back a curated package variable is rejected
// outside `managed(...)` (HYB-E3014).
//   [W1] `ys := get(); ys[0] = "x"` where `get` parks `os.args` in
//        its own local and returns the local — REJECT.
//   [W2] `ys := getg[string](); ys[0] = "x"` where `getg[t]` does
//        the same — the generic spelling: REJECT.
//   [W3] `ys := cfg{}.get(); ys[0] = "x"` where the METHOD `get`
//        parks `os.args` in its own local — the method-route
//        spelling: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   a callee parking a clean value (or a spread-built fresh copy)
//   in its local, a callee local rebound to a clean value before
//   the return, and an inner shadowing define that dies at its
//   block's end, all stay legal.
//
// ---- Expected verdict (registered 2026-12-04 with the fix) ----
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

fn get() []string {
    tmp := os.args
    return tmp
}

fn getg[t]() []string {
    tmp := os.args
    return tmp
}

struct cfg {
    xs []string
}

fn (c cfg) get() []string {
    tmp := os.args
    return tmp
}

fn main() {
    ys := get()
    ys[0] = "x"                        // WRITE SITE [W1] — VIOLATION: variable laundered through the callee's local

    zs := getg[string]()
    zs[0] = "x"                        // WRITE SITE [W2] — VIOLATION: generic callee laundering through its local

    ws := cfg{}.get()
    ws[0] = "x"                        // WRITE SITE [W3] — VIOLATION: method laundering through its local
}
