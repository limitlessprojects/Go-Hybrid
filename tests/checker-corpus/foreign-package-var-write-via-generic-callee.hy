// ===========================================================================
// foreign-package-var-write-via-generic-callee — Checker corpus
// (soundness issue #4930, fifth alias follow-up on PR #4931: a
// falsifier re-measured head ad17d3af and found the return scan
// still accepting the form below, with `go build -race` firing
// 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// GENERIC callee. The fourth follow-up's return scan never resolved
// a generic callee: the parser folds type arguments INTO the
// callee name (`get[string]()` parses as a call of `get[string]`),
// and the scan looked the declaration up under the full name only,
// so `fns.get("get[string]")` missed and the body was never
// scanned. (The falsifier's mechanism note named the `type_params`
// bail in the same function; the bail is real but was unreachable
// for this spelling — the name lookup missed first. Both are gone:
// the scan now resolves callee names under the bare head
// (`base_named_type_str`), the idiom the rest of the checker
// already uses, and drops the type_params / named-result bails.)
//
// A generic callee is judged exactly like its non-generic twin:
// the return scan runs over the declared body, per position, and
// a generic fresh-copy callee keeps the #194 carve-out (its result
// is new storage by construction), pinned in
// hy-check/tests/package_var_write.rs. A local binding under the
// bare head still shadows the file-level function, so a call
// through a shadowed name raises no HYB-E3014 from this scan.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through the binding at a
// result position whose callee returns a curated package variable
// at that position is rejected outside `managed(...)` (HYB-E3014).
//   [W1] `ys := get[string](); ys[0] = "x"` where `get[t]`
//        returns `os.args` — the variable at position 0: REJECT.
//   [W2] `ys, ok := get2[string](); ys[0] = "x"` where `get2[t]`
//        returns `os.args, true` — the variable at position 0 of a
//        generic multi-result callee: REJECT.
//   (Methods cannot declare their own type parameters — Go forbids
//   it, and the full pipeline rejects that spelling as BUILDABLE
//   before the scan runs — so there is no generic-method write
//   site here; the method route's head-strip is pinned at checker
//   level in hy-check/tests/package_var_write.rs.)
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   a generic callee returning a clean value, and a generic
//   fresh-copy callee, stay legal.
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

fn get[t]() []string {
    return os.args
}

fn get2[t]() ([]string, bool) {
    return os.args, true
}

fn main() {
    ys := get[string]()
    ys[0] = "x"                        // WRITE SITE [W1] — VIOLATION: variable returned by a generic callee

    zs, ok := get2[string]()
    if ok {
        zs[0] = "x"                    // WRITE SITE [W2] — VIOLATION: variable at position 0 of a generic multi-result callee
    }
}
