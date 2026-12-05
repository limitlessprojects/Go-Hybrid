// ===========================================================================
// foreign-package-var-write-via-named-result — Checker corpus
// (soundness issue #4930, fifth alias follow-up on PR #4931: a
// falsifier re-measured head ad17d3af and found the return scan
// still accepting the form below, with `go build -race` firing
// 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// NAMED result. The fourth follow-up's return scan bailed out of
// the whole declaration whenever ANY result was named
// (`results.iter().any(|r| r.name.is_some())`), so naming the
// second result — `fn get() ([]string, ok bool) { return os.args,
// true }` — dropped the first result out of the per-position scan
// and handed the variable's storage to the caller undiagnosed.
//
// Explicit return values are now judged per position regardless of
// naming: a named result at the judged position is rejected when
// the return carries the variable there, and a named result
// assigned and then bare-returned carries no values to judge —
// that stays in the disclosed laundered-local class (the bare
// `return` contributes nothing to the scan), pinned in
// hy-check/tests/package_var_write.rs. (A slice-typed named FIRST
// result is unparseable — the result parser only takes a name when
// the type starts with an identifier — so the alias spelling pins
// that form in the test file.)
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through the binding at a
// result position whose callee returns a curated package variable
// at that position is rejected outside `managed(...)` (HYB-E3014).
//   [W1] `ys, ok := get(); ys[0] = "x"` where `get` returns
//        `os.args, true` with `ok` named — the variable at
//        position 0: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   a named-result callee returning only clean values, and the
//   named-result-then-bare-return form, stay legal.
//
// ---- Expected verdict (registered 2026-12-02 with the fix) ----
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

fn get() ([]string, ok bool) {
    return os.args, true
}

fn main() {
    ys, ok := get()
    if ok {
        ys[0] = "x"                    // WRITE SITE [W1] — VIOLATION: variable returned at position 0 of a two-result callee whose second result is named
    }
}
