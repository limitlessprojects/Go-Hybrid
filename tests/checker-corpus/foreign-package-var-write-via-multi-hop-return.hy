// ===========================================================================
// foreign-package-var-write-via-multi-hop-return — Checker corpus
// (soundness issue #4930, sixth alias follow-up on PR #4931: the
// multi-hop companion of the laundered-return fixture).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through
// MORE THAN ONE callee body. The binding-free return scan never
// entered a nested callee: `fn outer() []string { return inner() }`
// handed back whatever `inner` returned — including the variable
// `inner` read in its own body, or laundered through its own
// local — with no diagnostic (the falsifier's L3, race-measured
// 10/10, including the method-route spellings).
//
// Return-value provenance summaries resolve this by construction:
// an outer callee's summary is computed against the inner callee's
// summary (a fixpoint over the file's call graph), so the inner
// callee's absolute origins, and the parameters whose storage
// flows through the chain, reach the outermost call site.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through the result of a call
// chain whose innermost summary hands back a curated package
// variable is rejected outside `managed(...)` (HYB-E3014).
//   [W1] `ys := outer(); ys[0] = "x"` where `outer` returns
//        `inner()` and `inner` returns `os.args` — REJECT.
//   [W2] `ys := outer2(); ys[0] = "x"` where `inner2` LAUNDERS the
//        variable through its own local and `outer2` parks the
//        inner result in its own local — REJECT.
//   [W3] `ys := cfg{}.get(); ys[0] = "x"` where the method `get`
//        returns its helper method `inner`'s laundered result —
//        the method-route spelling: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   a chain whose innermost callee returns only clean values, and
//   a parameter-passthrough chain called with a clean argument,
//   stay legal.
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

fn inner() []string {
    return os.args
}

fn outer() []string {
    return inner()
}

fn inner2() []string {
    tmp := os.args
    return tmp
}

fn outer2() []string {
    tmp := inner2()
    return tmp
}

struct cfg {
    xs []string
}

fn (c cfg) inner() []string {
    tmp := os.args
    return tmp
}

fn (c cfg) get() []string {
    return c.inner()
}

fn main() {
    ys := outer()
    ys[0] = "x"                        // WRITE SITE [W1] — VIOLATION: variable handed through a nested callee

    zs := outer2()
    zs[0] = "x"                        // WRITE SITE [W2] — VIOLATION: laundered variable handed through a nested callee and an outer local

    ws := cfg{}.get()
    ws[0] = "x"                        // WRITE SITE [W3] — VIOLATION: method handing through a helper method's laundered result
}
