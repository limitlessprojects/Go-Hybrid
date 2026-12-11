//! package_var_write.rs — HYB-E3014 (issue #4930): a write rooted at a
//! curated package variable (`os.args`, `io.eof`, `os.stdout`,
//! `http.default_client`, ...) lowers to Go package-level state that every
//! task body reaches ambiently. Nothing crosses a spawn/send site, so the
//! O4 check-sites never see the state — before this fix every form below
//! checked `OK (0 diagnostics)` while the emitted Go raced (the issue #37
//! class with a foreign root). Reads stay legal; `managed(...)` is the
//! explicit hatch.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let path = "inline.hy";
    let ast = parse_file(path, src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
    check_file(&ast)
}

fn codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

fn assert_e3014(src: &str, what: &str) {
    let r = check(src);
    let cs = codes(&r);
    assert!(
        cs.iter().any(|c| c == "HYB-E3014"),
        "{}: expected HYB-E3014, got {:?}",
        what,
        cs
    );
    assert_eq!(r.verdict, Verdict::Reject, "{}", what);
}

fn assert_accept(src: &str, what: &str) {
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "{}: got {:?}", what, codes(&r));
}

#[test]
fn element_store_in_task_body_is_e3014() {
    // The issue's minimal repro: two tasks race on `os.Args` with zero
    // spawn-site evidence.
    assert_e3014(
        "fn worker(id string, done chan<- bool) {\n    os.args[0] = id\n    done <- true\n}\n\nfn main() {\n    done := make(chan bool, 2)\n    task worker(\"a\", done)\n    task worker(\"b\", done)\n    <-done\n    <-done\n}\n",
        "element store os.args[0] inside a task body",
    );
}

#[test]
fn rebind_of_package_var_is_e3014() {
    assert_e3014(
        "fn main() {\n    io.eof = errors.new(\"boom\")\n}\n",
        "rebind io.eof",
    );
    assert_e3014(
        "fn main() {\n    os.stdout = os.stderr\n}\n",
        "rebind os.stdout",
    );
}

#[test]
fn field_store_through_package_var_is_e3014() {
    assert_e3014(
        "fn main() {\n    http.default_client.timeout = time.second\n}\n",
        "field store http.default_client.timeout",
    );
}

#[test]
fn package_var_passed_to_writing_param_is_e3014() {
    assert_e3014(
        "fn set_first(xs []string, v string) {\n    xs[0] = v\n}\n\nfn main() {\n    set_first(os.args, \"x\")\n}\n",
        "os.args passed to a parameter the callee writes through",
    );
}

#[test]
fn package_var_passed_to_foreign_mutator_is_e3014() {
    assert_e3014(
        "fn main() {\n    sort.strings(os.args)\n}\n",
        "os.args passed to sort.strings (in-place foreign mutator)",
    );
}

#[test]
fn package_var_write_inside_closure_is_e3014() {
    assert_e3014(
        "fn main() {\n    f := fn() { os.args[0] = \"x\" }\n    f()\n}\n",
        "element store inside a closure body",
    );
}

#[test]
fn copy_into_package_var_is_e3014() {
    assert_e3014(
        "fn main() {\n    src := []string{\"a\"}\n    copy(os.args, src)\n}\n",
        "copy(os.args, src) writes the package variable's backing store",
    );
}

#[test]
fn addr_of_package_var_element_is_e3014() {
    // `&os.args[0]` lowers to a copy plus an unconditional store-back.
    assert_e3014(
        "fn main() {\n    p := &os.args[0]\n    _ = p\n}\n",
        "index loan of os.args (store-back write)",
    );
}

#[test]
fn reads_of_package_vars_stay_accepted() {
    assert_accept(
        "fn count(xs []string) int {\n    return len(xs)\n}\n\nfn main() {\n    n := count(os.args)\n    first := os.args[0]\n    e := io.eof\n    _ = n\n    _ = first\n    _ = e\n}\n",
        "reads: len/index/rebind-source and passing to a read-only helper",
    );
}

#[test]
fn package_var_write_inside_managed_is_accepted() {
    assert_accept(
        "fn main() {\n    managed(\"one-time CLI setup before any task spawns\", \"interop\", \"SETUP-1\") {\n        os.args[0] = \"x\"\n    }\n}\n",
        "the managed hatch takes the write explicitly",
    );
}

#[test]
fn plain_local_writes_stay_accepted() {
    assert_accept(
        "fn main() {\n    xs := []string{\"a\", \"b\"}\n    xs[0] = \"z\"\n    xs = []string{\"q\"}\n    _ = xs\n}\n",
        "element store and rebind of a plain local slice",
    );
}

// ---------------------------------------------------------------------------
// Alias follow-up (PR #4931 falsifier): a local binding whose current value
// resolves to a curated package variable carries the variable's write ban.
// Provenance is recorded at define/rebind time from the value expression and
// cleared by a rebind to a clean value, so it follows the binding's LATEST
// value. Corpus twin: foreign-package-var-write-via-alias.hy.
// ---------------------------------------------------------------------------

#[test]
fn alias_element_store_is_e3014() {
    assert_e3014(
        "fn main() {\n    xs := os.args\n    xs[0] = \"x\"\n}\n",
        "element store through alias xs := os.args (falsifier form C)",
    );
}

#[test]
fn alias_two_level_is_e3014() {
    assert_e3014(
        "fn main() {\n    xs := os.args\n    ys := xs\n    ys[0] = \"x\"\n}\n",
        "two-level alias ys := xs := os.args (falsifier form E)",
    );
}

#[test]
fn alias_passed_to_writing_param_is_e3014() {
    assert_e3014(
        "fn set_first(xs []string, v string) {\n    xs[0] = v\n}\n\nfn main() {\n    xs := os.args\n    set_first(xs, \"x\")\n}\n",
        "alias passed to a writing parameter (falsifier form B)",
    );
}

#[test]
fn alias_write_inside_closure_is_e3014() {
    assert_e3014(
        "fn main() {\n    xs := os.args\n    f := fn() { xs[0] = \"x\" }\n    f()\n}\n",
        "alias captured by a writing closure (falsifier form F)",
    );
}

#[test]
fn alias_defined_inside_closure_is_e3014() {
    assert_e3014(
        "fn main() {\n    f := fn() {\n        ys := os.args\n        ys[0] = \"x\"\n    }\n    f()\n}\n",
        "alias defined inside a closure body",
    );
}

#[test]
fn alias_field_store_is_e3014() {
    assert_e3014(
        "fn main() {\n    c := http.default_client\n    c.timeout = time.second\n}\n",
        "field store through alias c := http.default_client (falsifier form G)",
    );
}

#[test]
fn alias_copy_into_is_e3014() {
    assert_e3014(
        "fn main() {\n    xs := os.args\n    src := []string{\"a\"}\n    copy(xs, src)\n}\n",
        "copy into an alias of os.args",
    );
}

#[test]
fn alias_addr_of_element_is_e3014() {
    assert_e3014(
        "fn main() {\n    xs := os.args\n    p := &xs[0]\n    _ = p\n}\n",
        "index loan of an alias element (store-back write)",
    );
}

#[test]
fn alias_passed_to_foreign_mutator_is_e3014() {
    assert_e3014(
        "fn main() {\n    xs := os.args\n    sort.strings(xs)\n}\n",
        "alias passed to a foreign in-place mutator",
    );
}

#[test]
fn rebind_to_package_var_marks_alias() {
    assert_e3014(
        "fn main() {\n    xs := []string{\"a\"}\n    xs = os.args\n    xs[0] = \"x\"\n}\n",
        "rebind to a package variable marks the binding",
    );
}

#[test]
fn write_after_append_on_alias_is_e3014() {
    // `append` may write into the same backing array, so its result keeps
    // the source's provenance; a later element store is still a write to
    // the package variable's storage.
    assert_e3014(
        "fn main() {\n    xs := os.args\n    xs = append(xs, \"a\")\n    xs[0] = \"x\"\n}\n",
        "element store after append on an alias",
    );
}

#[test]
fn outer_rebind_inside_block_marks_alias() {
    assert_e3014(
        "fn main() {\n    xs := []string{\"a\"}\n    if true {\n        xs = os.args\n    }\n    xs[0] = \"x\"\n}\n",
        "rebind of an outer binding inside a block survives the block",
    );
}

#[test]
fn alias_reads_stay_accepted() {
    assert_accept(
        "fn count(xs []string) int {\n    return len(xs)\n}\n\nfn main() {\n    xs := os.args\n    n := count(xs)\n    first := xs[0]\n    _ = n\n    _ = first\n}\n",
        "reads through an alias: len/index and a read-only helper",
    );
}

#[test]
fn alias_of_plain_local_stays_accepted() {
    assert_accept(
        "fn main() {\n    local := []string{\"a\", \"b\"}\n    ys := local\n    ys[0] = \"z\"\n    _ = ys\n}\n",
        "alias of a plain local slice",
    );
}

#[test]
fn alias_write_inside_managed_is_accepted() {
    assert_accept(
        "fn main() {\n    xs := os.args\n    managed(\"one-time CLI setup before any task spawns\", \"interop\", \"SETUP-1\") {\n        xs[0] = \"x\"\n    }\n}\n",
        "write through an alias inside the managed hatch",
    );
}

#[test]
fn rebind_to_clean_value_clears_alias() {
    assert_accept(
        "fn main() {\n    xs := os.args\n    xs = []string{\"a\"}\n    xs[0] = \"x\"\n}\n",
        "rebind to a clean value clears the provenance",
    );
}

#[test]
fn outer_rebind_to_clean_inside_block_clears_alias() {
    assert_accept(
        "fn main() {\n    xs := os.args\n    if true {\n        xs = []string{\"a\"}\n    }\n    xs[0] = \"x\"\n    _ = xs\n}\n",
        "rebind of an outer binding to a clean value inside a block survives the block",
    );
}

#[test]
fn append_on_bare_alias_stays_accepted() {
    // The falsifier's form D: append on a bare local alias only rebinds
    // the alias's slice header (measured race-clean) - not a write
    // through to the package variable.
    assert_accept(
        "fn main() {\n    xs := os.args\n    xs = append(xs, \"x\")\n    _ = xs\n}\n",
        "append on a bare alias rebinds its header only (falsifier form D)",
    );
}

// ---------------------------------------------------------------------------
// Second alias follow-up (PR #4931 falsifier round 2): the alias family
// is not closed at the binding level - the variable's storage can be
// laundered through a composite literal, a container element store, or
// a call result, and projected back out of a tainted container. All of
// those value forms now carry provenance (directions A-C plus the
// projection arms), so the write at the far end resolves to the
// variable. Corpus twins: foreign-package-var-write-via-composite-
// literal.hy / -via-map-element.hy / -via-call-result.hy.
// ---------------------------------------------------------------------------

#[test]
fn composite_literal_holding_package_var_is_e3014() {
    // Falsifier gap 1, in the exact task shape that raced 10/10.
    assert_e3014(
        "fn worker(id string, done chan<- bool) {\n    v := [][]string{os.args}\n    v[0][0] = id\n    done <- true\n}\n\nfn main() {\n    done := make(chan bool, 2)\n    task worker(\"a\", done)\n    task worker(\"b\", done)\n    <-done\n    <-done\n}\n",
        "package variable embedded in a composite literal (falsifier gap 1)",
    );
}

#[test]
fn composite_literal_struct_field_is_e3014() {
    assert_e3014(
        "struct holder {\n    xs []string\n}\n\nfn main() {\n    h := holder{xs: os.args}\n    h.xs[0] = \"x\"\n}\n",
        "package variable in a struct literal field, written through the field",
    );
}

#[test]
fn composite_literal_holding_alias_is_e3014() {
    assert_e3014(
        "fn main() {\n    xs := os.args\n    v := [][]string{xs}\n    v[0][0] = \"x\"\n}\n",
        "composite literal holding a direct alias binding (falsifier gap 4)",
    );
}

#[test]
fn map_element_store_is_e3014() {
    assert_e3014(
        "fn main() {\n    m := map[string][]string{}\n    m[\"k\"] = os.args\n    m[\"k\"][0] = \"x\"\n}\n",
        "package variable stored into a map element, written through it (falsifier gap 2)",
    );
}

#[test]
fn slice_element_store_is_e3014() {
    assert_e3014(
        "fn main() {\n    v := [][]string{[]string{\"a\"}}\n    v[0] = os.args\n    v[0][0] = \"x\"\n}\n",
        "package variable stored into a slice element, written through it",
    );
}

#[test]
fn struct_field_store_is_e3014() {
    assert_e3014(
        "struct holder {\n    xs []string\n}\n\nfn main() {\n    h := holder{xs: []string{\"a\"}}\n    h.xs = os.args\n    h.xs[0] = \"x\"\n}\n",
        "package variable stored into a struct field, written through it",
    );
}

#[test]
fn call_result_is_e3014() {
    assert_e3014(
        "fn identity(xs []string) []string {\n    return xs\n}\n\nfn main() {\n    xs := os.args\n    ys := identity(xs)\n    ys[0] = \"x\"\n}\n",
        "alias through a call result (falsifier gap 3)",
    );
}

#[test]
fn call_result_pointer_is_e3014() {
    assert_e3014(
        "fn idp(c *http.client) *http.client {\n    return c\n}\n\nfn main() {\n    c := http.default_client\n    ys := idp(c)\n    ys.timeout = time.second\n}\n",
        "pointer alias through a call result, field store at the far end",
    );
}

#[test]
fn call_result_then_copy_is_e3014() {
    // The falsifier's discriminating shape: the loss was in the link,
    // not the walk - a plain copy of the call result keeps the ban.
    assert_e3014(
        "fn identity(xs []string) []string {\n    return xs\n}\n\nfn main() {\n    xs := os.args\n    ys := identity(xs)\n    zs := ys\n    zs[0] = \"x\"\n}\n",
        "copy of a call result that handed back a package variable alias",
    );
}

#[test]
fn field_projection_of_tainted_container_is_e3014() {
    assert_e3014(
        "struct holder {\n    xs []string\n}\n\nfn main() {\n    h := holder{xs: os.args}\n    s := h.xs\n    s[0] = \"x\"\n}\n",
        "field projected out of a tainted container, then written through",
    );
}

#[test]
fn index_projection_of_tainted_container_is_e3014() {
    assert_e3014(
        "fn main() {\n    v := [][]string{os.args}\n    s := v[0]\n    s[0] = \"x\"\n}\n",
        "element projected out of a tainted container, then written through",
    );
}

#[test]
fn map_read_projection_is_e3014() {
    assert_e3014(
        "fn main() {\n    m := map[string][]string{}\n    m[\"k\"] = os.args\n    s := m[\"k\"]\n    s[0] = \"x\"\n}\n",
        "element read out of a tainted map, then written through",
    );
}

#[test]
fn tainted_map_other_element_write_is_e3014() {
    // Pins the documented granularity of direction B: provenance is
    // recorded per root BINDING, not per element (the checker keeps no
    // per-element provenance map), so a write through a different,
    // clean element of a once-tainted map still resolves to the
    // variable until the map binding itself is rebound clean.
    assert_e3014(
        "fn main() {\n    m := map[string][]string{}\n    m[\"k\"] = os.args\n    m[\"j\"] = []string{\"a\"}\n    m[\"j\"][0] = \"x\"\n}\n",
        "whole-binding granularity: clean element of a once-tainted map",
    );
}

#[test]
fn clean_composite_literal_stays_accepted() {
    assert_accept(
        "fn main() {\n    v := [][]string{[]string{\"a\"}}\n    v[0][0] = \"x\"\n    _ = v\n}\n",
        "composite literal of clean values",
    );
}

#[test]
fn clean_map_store_stays_accepted() {
    assert_accept(
        "fn main() {\n    m := map[string][]string{}\n    m[\"k\"] = []string{\"a\"}\n    m[\"k\"][0] = \"x\"\n    _ = m\n}\n",
        "map holding only clean values",
    );
}

#[test]
fn map_store_alone_stays_accepted() {
    // Direction B tracks the store; it does not ban it. Storing the
    // variable into a container READS the value - only a later write
    // THROUGH the container is HYB-E3014.
    assert_accept(
        "fn main() {\n    m := map[string][]string{}\n    m[\"k\"] = os.args\n    _ = m\n}\n",
        "storing a package variable into a map element, never written through",
    );
}

#[test]
fn clean_call_result_stays_accepted() {
    assert_accept(
        "fn identity(xs []string) []string {\n    return xs\n}\n\nfn main() {\n    xs := []string{\"a\"}\n    ys := identity(xs)\n    ys[0] = \"x\"\n    _ = ys\n}\n",
        "call result of a clean argument",
    );
}

#[test]
fn fresh_copy_call_result_stays_accepted() {
    // A callee that provably returns a fresh copy (#194: every return
    // builds `append([]T{}, ...)`) cannot hand back argument storage,
    // so its result does NOT inherit the argument's provenance.
    assert_accept(
        "fn chunk_of(xs []string) []string {\n    return append([]string{}, xs...)\n}\n\nfn main() {\n    xs := os.args\n    ys := chunk_of(xs)\n    ys[0] = \"x\"\n    _ = ys\n}\n",
        "provably-fresh call result of a package variable alias",
    );
}

#[test]
fn tainted_map_rebound_clean_stays_accepted() {
    assert_accept(
        "fn main() {\n    m := map[string][]string{}\n    m[\"k\"] = os.args\n    m = map[string][]string{}\n    m[\"k\"] = []string{\"a\"}\n    m[\"k\"][0] = \"x\"\n    _ = m\n}\n",
        "rebinding the tainted container to a clean value clears the mark",
    );
}

#[test]
fn composite_write_inside_managed_is_accepted() {
    assert_accept(
        "fn main() {\n    v := [][]string{os.args}\n    managed(\"one-time CLI setup before any task spawns\", \"interop\", \"SETUP-1\") {\n        v[0][0] = \"x\"\n    }\n}\n",
        "write through a composite literal inside the managed hatch",
    );
}

#[test]
fn shadowed_alias_in_inner_block_stays_accepted_inside() {
    // The inner `xs` is a fresh binding over a plain local: its element
    // store is legal. The outer alias keeps its provenance after the
    // block, so the final store is the program's single HYB-E3014.
    let r = check(
        "fn main() {\n    xs := os.args\n    if true {\n        xs := []string{\"a\"}\n        xs[0] = \"inner\"\n        _ = xs\n    }\n    xs[0] = \"outer\"\n}\n",
    );
    let hits = codes(&r).iter().filter(|c| *c == "HYB-E3014").count();
    assert_eq!(
        hits, 1,
        "expected exactly one HYB-E3014 (the outer store), got {:?}",
        codes(&r)
    );
}

// ---- Third follow-up (falsifier round 3): the append carve-out ----
// A NON-SPREAD append copies the appended value's slice HEADER into
// the destination, so the new element IS the appended slice and
// shares its backing array; a SPREAD append copies the elements.
// Before this round the append arm consulted only the destination
// (first argument), so every placement form below checked OK while
// the emitted Go raced 10/10 (the falsifier's measurements).

#[test]
fn append_nonspread_placement_is_e3014() {
    // Form P2: the composite-literal placement (direction A) rejects;
    // the same alias placed by a non-spread append must reject too.
    assert_e3014(
        "fn worker(id string, done chan<- bool) {\n    xs := os.args\n    v := [][]string{}\n    v = append(v, xs)\n    v[0][0] = id\n    done <- true\n}\n",
        "package variable alias placed into a container by a non-spread append",
    );
}

#[test]
fn append_nonspread_into_fresh_literal_is_e3014() {
    assert_e3014(
        "fn worker(id string, done chan<- bool) {\n    xs := os.args\n    v := append([][]string{}, xs)\n    v[0][0] = id\n    done <- true\n}\n",
        "non-spread append into a fresh empty literal at the define",
    );
}

#[test]
fn append_nonspread_struct_field_is_e3014() {
    // Form P3: the append result stored into a struct field - the
    // direction-B store path sees the append value's provenance.
    assert_e3014(
        "struct holder {\n    v [][]string\n}\n\nfn worker(id string, done chan<- bool) {\n    xs := os.args\n    h := holder{v: [][]string{}}\n    h.v = append(h.v, xs)\n    h.v[0][0] = id\n    done <- true\n}\n",
        "non-spread append stored into a struct field, then written through",
    );
}

#[test]
fn append_nonspread_map_value_is_e3014() {
    // Form P4: the same route through a map value.
    assert_e3014(
        "fn worker(id string, done chan<- bool) {\n    xs := os.args\n    m := map[string][][]string{}\n    m[\"k\"] = append(m[\"k\"], xs)\n    m[\"k\"][0][0] = id\n    done <- true\n}\n",
        "non-spread append stored into a map value, then written through",
    );
}

#[test]
fn append_spread_placement_stays_accepted() {
    // Form N1 (falsifier negative, race-clean 0/10): the spread copies
    // the string elements into the destination's own storage, so the
    // result does not alias the package variable.
    assert_accept(
        "fn worker(id string, done chan<- bool) {\n    xs := os.args\n    v := []string{}\n    v = append(v, xs...)\n    v[0] = id\n    done <- true\n}\n",
        "spread append of a package variable alias into a fresh destination",
    );
}

#[test]
fn append_clean_value_stays_accepted() {
    // Form N2 (falsifier negative): a clean non-spread append is
    // accepted and race-clean - non-spread alone is not the signal,
    // the appended value's provenance is.
    assert_accept(
        "fn worker(id string, done chan<- bool) {\n    v := [][]string{}\n    v = append(v, []string{\"a\"})\n    v[0][0] = id\n    done <- true\n}\n",
        "non-spread append of a clean value",
    );
}

#[test]
fn callee_returning_append_nonspread_is_e3014() {
    // Form G1: the callee reads the variable in its own body and
    // returns it as element 0 of an append-built slice - the header
    // copy means the result's element 0 IS the package variable, so
    // the shape "every return builds append([]T{}, ...)" is NOT a
    // fresh copy for the non-spread spelling.
    assert_e3014(
        "fn get() [][]string {\n    return append([][]string{}, os.args)\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0][0] = id\n    done <- true\n}\n",
        "callee returning a non-spread append of the package variable",
    );
}

#[test]
fn callee_returning_package_var_directly_is_e3014() {
    // The plain form of the same route: the return expression
    // references the variable directly, no argument crosses.
    assert_e3014(
        "fn get() []string {\n    return os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee returning the package variable directly",
    );
}

#[test]
fn callee_returning_append_spread_stays_accepted() {
    // Form G2 (falsifier negative, race-clean 0/10): the spread
    // spelling of the same return shape genuinely copies the
    // elements - the result is new storage.
    assert_accept(
        "fn get() [][]string {\n    return append([][]string{}, os.args...)\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0][0] = id\n    done <- true\n}\n",
        "callee returning a spread append of the package variable",
    );
}

#[test]
fn callee_returning_fresh_spread_copy_stays_accepted() {
    // The #194 shape with the variable read directly in the callee:
    // `append([]string{}, os.args...)` copies every string value, so
    // writing the result writes the copy, never the variable.
    assert_accept(
        "fn get() []string {\n    return append([]string{}, os.args...)\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee returning a spread-built fresh copy of the package variable",
    );
}

// ---- Fourth follow-up (falsifier round 4): the return scan's own ----
// dispatch artifacts. The round-3 scan that judges a callee's return
// expressions only dispatched on `Expr::Ident` callees and bailed on
// any callee whose result count was not exactly one, so two shapes
// still checked OK while the emitted Go raced 10/10 (the falsifier's
// measurements): a METHOD whose body returns the variable (forms
// F10/M1/M2), and a MULTI-RESULT callee returning it in one position
// (form M4). The scan now resolves methods through `method_decls`
// (keyed by (receiver base type, name) - the falsifier's note placed
// methods in `fns` under the bare name; `lib.rs` routes them away
// from `fns` precisely so they cannot impersonate top-level
// functions), and a multi-value define/rebind judges each result
// position against the callee's return expressions at that position,
// so a clean sibling result stays clean. Corpus twins:
// foreign-package-var-write-via-method-return.hy /
// foreign-package-var-write-via-multi-result.hy.

#[test]
fn method_returning_package_var_is_e3014() {
    // Form F10/M1, in the exact task shape that raced 10/10: the
    // method's body is scanned just like a plain function's.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get() []string {\n    return os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0] = id\n    done <- true\n}\n",
        "method returning the package variable directly (falsifier form F10)",
    );
}

#[test]
fn method_ptr_receiver_returning_package_var_is_e3014() {
    // Form M2: a pointer receiver resolves through the same table.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c *cfg) get() []string {\n    return os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    cl := cfg{}\n    ys := cl.get()\n    ys[0] = id\n    done <- true\n}\n",
        "pointer-receiver method returning the package variable (falsifier form M2)",
    );
}

#[test]
fn method_returning_append_nonspread_is_e3014() {
    // The method spelling of form G1: the return scan's append
    // distinction (non-spread hands back the source) applies inside
    // method bodies too.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get() [][]string {\n    return append([][]string{}, os.args)\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0][0] = id\n    done <- true\n}\n",
        "method returning a non-spread append of the package variable",
    );
}

#[test]
fn method_returning_clean_value_stays_accepted() {
    // The F10 clean twin (falsifier-measured race-clean 0/10): the
    // method returns fresh storage, so the write is the caller's own.
    assert_accept(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get() []string {\n    return []string{\"x\"}\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0] = id\n    done <- true\n}\n",
        "method returning a clean value (falsifier form F10 twin)",
    );
}

#[test]
fn two_result_callee_first_position_is_e3014() {
    // Form M4, the falsifier's exact shape: one extra result made
    // the old scan skip the callee entirely.
    assert_e3014(
        "fn get() ([]string, bool) {\n    return os.args, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "two-result callee returning the package variable at position 0 (falsifier form M4)",
    );
}

#[test]
fn two_result_callee_second_position_is_e3014() {
    // The taint can sit in ANY position: scanning only the first
    // result (the falsifier's suggested patch) would miss this one.
    assert_e3014(
        "fn get() (bool, []string) {\n    return true, os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    ok, ys := get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "two-result callee returning the package variable at position 1",
    );
}

#[test]
fn three_result_callee_third_position_is_e3014() {
    assert_e3014(
        "fn get() (bool, int, []string) {\n    return true, 1, os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    ok, n, ys := get()\n    if ok {\n        ys[0] = id\n    }\n    _ = n\n    done <- true\n}\n",
        "three-result callee returning the package variable at position 2",
    );
}

#[test]
fn multi_result_write_through_tainted_position_is_e3014() {
    assert_e3014(
        "fn get() ([]string, []string) {\n    return os.args, []string{\"x\"}\n}\n\nfn worker(id string, done chan<- bool) {\n    a, b := get()\n    a[0] = id\n    _ = b\n    done <- true\n}\n",
        "write through the tainted position of a mixed multi-result callee",
    );
}

#[test]
fn multi_result_write_through_clean_position_stays_accepted() {
    // Pins the per-position precision of the fix: position 1 of the
    // same callee returns fresh storage, so a write through THAT
    // binding is legal even though its sibling carries the variable.
    // A taint-every-result variant would reject this program.
    assert_accept(
        "fn get() ([]string, []string) {\n    return os.args, []string{\"x\"}\n}\n\nfn worker(id string, done chan<- bool) {\n    a, b := get()\n    b[0] = id\n    _ = a\n    done <- true\n}\n",
        "write through the clean position of a mixed multi-result callee",
    );
}

#[test]
fn two_result_callee_clean_stays_accepted() {
    // The M4 clean twin (falsifier-measured race-clean 0/10).
    assert_accept(
        "fn get() ([]string, bool) {\n    return []string{\"x\"}, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "two-result callee returning only clean values (falsifier form M4 twin)",
    );
}

#[test]
fn multi_result_assign_form_is_e3014() {
    // The assign spelling of M4: a multi-value REBIND is judged at
    // each target's own position too (the rebind branch previously
    // recorded no provenance at all, so the target kept whatever
    // mark it already had).
    assert_e3014(
        "fn get() ([]string, bool) {\n    return os.args, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := []string{\"a\"}\n    ok := false\n    ys, ok = get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "multi-result callee bound by assignment, not define",
    );
}

#[test]
fn method_multi_result_is_e3014() {
    // Both dispatch fixes compose: a method callee with the variable
    // at one result position of several.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get() ([]string, bool) {\n    return os.args, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := cfg{}.get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "method callee returning the package variable at one of two positions",
    );
}

#[test]
fn method_multi_result_clean_stays_accepted() {
    assert_accept(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get() ([]string, bool) {\n    return []string{\"x\"}, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := cfg{}.get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "method callee returning only clean values at two positions",
    );
}

// Fifth follow-up (falsifier comment 7334610095, 2026-12-02,
// re-measuring head ad17d3af): two guard-exclusion holes in the
// return scan itself. Gap A — a named result ANYWHERE took the whole
// declaration out of the scan, so naming the second result let the
// first slip through. Gap B — a generic callee never resolved: the
// parser folds type arguments into the callee name (`get[string]`),
// and the scan looked the declaration up under the full name only.
// Both are fixed by judging explicit return values per position
// (a bare `return` still contributes nothing) and by resolving
// callee names under the bare head (`base_named_type_str`), the
// idiom the rest of the checker already uses. The falsifier's
// mechanism note for Gap B named the `type_params` bail; the bail
// is real but was unreachable for this spelling — the name lookup
// missed first. Corpus twins:
// foreign-package-var-write-via-named-result.hy /
// foreign-package-var-write-via-generic-callee.hy.

#[test]
fn named_result_elsewhere_is_e3014() {
    // Gap A, the falsifier's exact shape: naming the SECOND result
    // used to drop the FIRST out of the per-position scan.
    assert_e3014(
        "fn get() ([]string, ok bool) {\n    return os.args, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "named second result must not exempt the first (falsifier Gap A)",
    );
}

#[test]
fn named_first_result_explicit_return_is_e3014() {
    // A named result AT the judged position is still judged when
    // the return carries explicit values. (A slice-typed named
    // first result is unparseable — the result parser only takes a
    // name when the type starts with an identifier — so the alias
    // spelling pins it.)
    assert_e3014(
        "type strs = []string\nfn get() (ys strs, ok bool) {\n    return os.args, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "named first result with an explicit return value",
    );
}

#[test]
fn named_result_clean_twin_stays_accepted() {
    assert_accept(
        "fn get() ([]string, ok bool) {\n    return []string{\"x\"}, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "named second result returning only clean values (Gap A twin)",
    );
}

#[test]
fn named_result_bare_return_is_e3014() {
    // Seventh follow-up (falsifier round 7 on PR #5149,
    // re-measuring 7a85c6ab): the boundary this test used to pin as
    // ACCEPT is closed. A named result assigned and then
    // bare-returned carries no per-position VALUES, but the summary
    // walk now seeds the uncovered positions from the named
    // result's current binding provenance — the same laundered
    // class as `tmp := os.args; return tmp`, one token away from
    // the `return ys` spelling that was already rejected.
    assert_e3014(
        "type strs = []string\nfn get() (ys strs, ok bool) {\n    ys = os.args\n    ok = true\n    return\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := get()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "named result assigned the package variable then bare-returned (round 7)",
    );
}

#[test]
fn named_result_bare_return_falsifier_shape_is_e3014() {
    // The falsifier's round-7 minimal program, verbatim in shape:
    // the single-result spelling, written through by two tasks in
    // main; its emitted Go raced 10/10 on the pre-fix head.
    assert_e3014(
        "type strs = []string\n\nfn get() (ys strs) {\n    ys = os.args\n    return\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n\nfn main() {\n    done := make(chan bool, 2)\n    task worker(\"a\", done)\n    task worker(\"b\", done)\n    <-done\n    <-done\n    fmt.println(os.args[0])\n}\n",
        "named result assigned the package variable, bare return, falsifier round-7 shape",
    );
}

#[test]
fn named_result_bare_return_clean_twin_stays_accepted() {
    // The round-7 clean twin: the named result only ever holds a
    // fresh value, so the bare return hands back clean storage.
    assert_accept(
        "type strs = []string\nfn get() (ys strs) {\n    ys = []string{\"x\"}\n    return\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "named result assigned a clean value then bare-returned",
    );
}

#[test]
fn named_result_rebound_clean_before_bare_return_stays_accepted() {
    // The seed reads the named result's CURRENT binding, not any
    // earlier assignment: a result that held the variable and was
    // rebound to a fresh value before the bare return is clean.
    assert_accept(
        "type strs = []string\nfn get() (ys strs) {\n    ys = os.args\n    ys = []string{\"x\"}\n    return\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "named result rebound to a clean value before the bare return",
    );
}

#[test]
fn named_result_param_passthrough_bare_return_is_e3014() {
    // Passthrough through a named result: the parameter's storage
    // is assigned into the result and bare-returned; the summary
    // records the parameter index, so the caller's variable flows
    // through exactly as with `return x`.
    assert_e3014(
        "type strs = []string\nfn ident(x []string) (ys strs) {\n    ys = x\n    return\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := ident(os.args)\n    ys[0] = id\n    done <- true\n}\n",
        "parameter passthrough parked in a named result and bare-returned",
    );
}

#[test]
fn method_named_result_bare_return_is_e3014() {
    // The method-route spelling of round 7: the method assigns the
    // variable into its named result and bare-returns it.
    assert_e3014(
        "type strs = []string\nstruct cfg {\n    xs []string\n}\n\nfn (c cfg) get() (ys strs) {\n    ys = os.args\n    return\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0] = id\n    done <- true\n}\n",
        "method laundering the package variable through a bare-returned named result",
    );
}

#[test]
fn generic_callee_returning_package_var_is_e3014() {
    // Gap B, the falsifier's exact shape: the generic callee reads
    // the variable in its own body and hands it back directly.
    assert_e3014(
        "fn get[t]() []string {\n    return os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get[string]()\n    ys[0] = id\n    done <- true\n}\n",
        "generic callee returning the package variable directly (falsifier Gap B)",
    );
}

#[test]
fn generic_multi_result_callee_is_e3014() {
    assert_e3014(
        "fn get[t]() ([]string, bool) {\n    return os.args, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := get[string]()\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "generic multi-result callee returning the package variable at position 0",
    );
}

#[test]
fn generic_method_returning_package_var_is_e3014() {
    // The method table already stripped the name head, so the
    // generic method spelling resolves through the same path.
    // Checker-level pin only: the full pipeline rejects a method
    // declaring its own type parameters as BUILDABLE (Go forbids
    // it) before this scan runs, so no such write site is in the
    // corpus fixture.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get[t]() []string {\n    return os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get[string]()\n    ys[0] = id\n    done <- true\n}\n",
        "generic method returning the package variable directly",
    );
}

#[test]
fn generic_callee_clean_twin_stays_accepted() {
    assert_accept(
        "fn get[t]() []string {\n    return []string{\"x\"}\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get[string]()\n    ys[0] = id\n    done <- true\n}\n",
        "generic callee returning a clean value (Gap B twin)",
    );
}

#[test]
fn generic_fresh_copy_callee_stays_accepted() {
    // The #194 carve-out resolves generic callees under the bare
    // head too: a generic callee returning only a fresh append of
    // its argument hands back no package-variable storage.
    assert_accept(
        "fn wrap[t](x t) []string {\n    return append([]string{}, x...)\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := wrap[string](os.args)\n    ys[0] = id\n    done <- true\n}\n",
        "generic fresh-copy callee keeps the carve-out",
    );
}

#[test]
fn shadowed_generic_callee_raises_no_e3014() {
    // A local binding under the bare head shadows the file-level
    // generic function. The program is still rejected, but by
    // HYB-E1002 (the local literal is not generic, so instantiating
    // it is not buildable) — the claim here is only that the fix
    // adds no HYB-E3014 false positive on this spelling.
    let r = check(
        "fn get[t]() []string {\n    return os.args\n}\n\nfn worker(id string, done chan<- bool) {\n    get := fn() []string { return []string{\"x\"} }\n    ys := get[string]()\n    ys[0] = id\n    done <- true\n}\n",
    );
    assert!(
        !codes(&r).iter().any(|c| c == "HYB-E3014"),
        "shadowed generic callee must not raise E3014, got {:?}",
        codes(&r)
    );
}

// ---- Sixth follow-up (the summaries change): return-value ----
// provenance summaries replace the binding-free return scan. The
// scan judged a callee's return EXPRESSIONS with every local name
// carrying nothing, so a value the callee first parked in its own
// local (`tmp := os.args; return tmp` - the falsifier's L1/G3,
// race-measured 10/10) and a value handed through a nested callee's
// body (L3, multi-hop) both stayed outside it, in every spelling:
// plain, generic, and method-route. The checker now computes a
// per-position summary for every file-local function and method by
// walking its body in its own binding state with the same
// provenance evaluator: absolute origins (direct, laundered, and
// multi-hop), parameter passthrough, and receiver passthrough,
// resolved to a fixpoint over the file's call graph and
// instantiated at call sites. Corpus twins:
// foreign-package-var-write-via-laundered-return.hy /
// foreign-package-var-write-via-multi-hop-return.hy.

#[test]
fn laundered_local_return_is_e3014() {
    // Form L1/G3, the falsifier's exact shape: the callee parks the
    // variable in its own local and returns the local.
    assert_e3014(
        "fn get() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee laundering the package variable through its own local (falsifier form L1)",
    );
}

#[test]
fn laundered_local_reslice_return_is_e3014() {
    // The laundered value can pass through a re-slice on the way
    // into the local: the walker's evaluator is the provenance
    // evaluator itself, so the re-slice rule applies unchanged.
    assert_e3014(
        "fn get() []string {\n    tmp := os.args[:]\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee laundering the package variable through a re-sliced local",
    );
}

#[test]
fn laundered_local_in_branch_is_e3014() {
    // A rebind of the callee's local inside a branch survives the
    // branch (the scope discipline re-applies outer rebinds at the
    // pop), so the summary sees it.
    assert_e3014(
        "fn get() []string {\n    tmp := []string{\"x\"}\n    if len(tmp) > 0 {\n        tmp = os.args\n    }\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee laundering the package variable through a branch rebind of its local",
    );
}

#[test]
fn laundered_shadowed_inner_define_stays_accepted() {
    // The dual of the branch case: a `:=` inside the branch defines
    // a NEW inner binding that dies at the branch's end, so the
    // outer (clean) value is what returns.
    assert_accept(
        "fn get() []string {\n    tmp := []string{\"x\"}\n    if len(tmp) > 0 {\n        tmp := os.args\n        _ = tmp\n    }\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "an inner shadowing define of the variable does not taint the outer clean local",
    );
}

#[test]
fn laundered_local_rebind_to_clean_stays_accepted() {
    // Provenance follows the binding's LATEST value, in callee
    // bodies as in caller bodies: a rebind to a clean value before
    // the return clears the mark.
    assert_accept(
        "fn get() []string {\n    tmp := os.args\n    tmp = []string{\"x\"}\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee local laundered then rebound to a clean value before returning",
    );
}

#[test]
fn laundered_local_clean_twin_stays_accepted() {
    // The L1 clean twin: the local parks a fresh value.
    assert_accept(
        "fn get() []string {\n    tmp := []string{\"x\"}\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee returning a clean value through its own local (falsifier form L1 twin)",
    );
}

#[test]
fn named_result_assigned_then_returned_by_name_is_e3014() {
    // A named result is one of the callee's own locals: assigning
    // the variable to it and returning it BY NAME in an explicit
    // return is the laundered-local form, and the summary sees it.
    // (The bare-`return` spelling of the same assignment is pinned
    // by named_result_bare_return_is_e3014: since round 7 the
    // summary seeds uncovered positions from the named result's
    // current binding, so the two spellings are judged alike.) A
    // slice-typed named first result is unparseable, so the alias
    // spelling pins it, as in round 6.
    assert_e3014(
        "type strs = []string\nfn get() (ys strs) {\n    ys = os.args\n    return ys\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "named result assigned the package variable and returned by name",
    );
}

#[test]
fn multi_hop_return_is_e3014() {
    // Form L3: the variable crosses two callee bodies. The outer
    // callee's own returns reference nothing directly - the summary
    // fixpoint carries the inner callee's origin out.
    assert_e3014(
        "fn inner() []string {\n    return os.args\n}\n\nfn outer() []string {\n    return inner()\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := outer()\n    ys[0] = id\n    done <- true\n}\n",
        "package variable handed through a nested callee (falsifier form L3)",
    );
}

#[test]
fn multi_hop_laundered_return_is_e3014() {
    // L3 composed with L1: the inner callee launders, the outer
    // callee parks the inner result in its own local and returns
    // that.
    assert_e3014(
        "fn inner() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn outer() []string {\n    tmp := inner()\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := outer()\n    ys[0] = id\n    done <- true\n}\n",
        "laundered package variable handed through a nested callee and an outer local",
    );
}

#[test]
fn multi_hop_through_multi_result_position_is_e3014() {
    // The hop can land in one position of a multi-result inner
    // callee: the outer callee unpacks it per position and returns
    // the tainted position.
    assert_e3014(
        "fn inner() ([]string, bool) {\n    tmp := os.args\n    return tmp, true\n}\n\nfn outer() []string {\n    ys, ok := inner()\n    if ok {\n        return ys\n    }\n    return []string{\"x\"}\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := outer()\n    ys[0] = id\n    done <- true\n}\n",
        "laundered package variable crossing a multi-result position into the outer callee",
    );
}

#[test]
fn multi_hop_clean_twin_stays_accepted() {
    assert_accept(
        "fn inner() []string {\n    tmp := []string{\"x\"}\n    return tmp\n}\n\nfn outer() []string {\n    return inner()\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := outer()\n    ys[0] = id\n    done <- true\n}\n",
        "nested callee returning only clean values (falsifier form L3 twin)",
    );
}

#[test]
fn generic_laundered_local_return_is_e3014() {
    // The generic spelling of L1: summaries key by declaration, not
    // by instantiation, so a type parameter changes nothing.
    assert_e3014(
        "fn get[t]() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get[string]()\n    ys[0] = id\n    done <- true\n}\n",
        "generic callee laundering the package variable through its own local",
    );
}

#[test]
fn generic_multi_hop_return_is_e3014() {
    assert_e3014(
        "fn inner() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn outer[t]() []string {\n    return inner()\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := outer[string]()\n    ys[0] = id\n    done <- true\n}\n",
        "generic outer callee handing through a laundered inner result",
    );
}

#[test]
fn method_laundered_local_return_is_e3014() {
    // The method-route spelling of L1 the falsifier flagged: the
    // method parks the variable in its own local.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0] = id\n    done <- true\n}\n",
        "method laundering the package variable through its own local",
    );
}

#[test]
fn method_multi_hop_return_is_e3014() {
    // The method-route spelling of L3: the method returns its
    // helper method's laundered result.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) inner() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn (c cfg) get() []string {\n    return c.inner()\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0] = id\n    done <- true\n}\n",
        "method handing through a helper method's laundered result",
    );
}

#[test]
fn method_multi_hop_through_function_return_is_e3014() {
    // The hop can also cross from a method into a plain function's
    // laundered return.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn inner() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn (c cfg) get() []string {\n    return inner()\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0] = id\n    done <- true\n}\n",
        "method handing through a plain function's laundered result",
    );
}

#[test]
fn method_laundered_clean_twin_stays_accepted() {
    assert_accept(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get() []string {\n    tmp := []string{\"x\"}\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get()\n    ys[0] = id\n    done <- true\n}\n",
        "method returning a clean value through its own local (method L1 twin)",
    );
}

#[test]
fn generic_method_laundered_local_return_is_e3014() {
    // Checker-level pin only, like the round-6 generic method: the
    // full pipeline rejects a method declaring its own type
    // parameters as BUILDABLE (Go forbids it) before this judgment,
    // so no such write site is in the corpus fixture.
    assert_e3014(
        "struct cfg {\n    xs []string\n}\n\nfn (c cfg) get[t]() []string {\n    tmp := os.args\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := cfg{}.get[string]()\n    ys[0] = id\n    done <- true\n}\n",
        "generic method laundering the package variable through its own local",
    );
}

#[test]
fn param_passthrough_return_is_e3014() {
    // The passthrough form the spec names: the callee hands its
    // argument straight back, and the caller passes the variable.
    assert_e3014(
        "fn ident(x []string) []string {\n    return x\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := ident(os.args)\n    ys[0] = id\n    done <- true\n}\n",
        "parameter passthrough called with the package variable",
    );
}

#[test]
fn param_passthrough_through_local_is_e3014() {
    // Passthrough composed with laundering: the callee parks the
    // parameter in its own local first. The summary records the
    // parameter index, so the chain survives both hops.
    assert_e3014(
        "fn ident(x []string) []string {\n    tmp := x\n    return tmp\n}\n\nfn outer(x []string) []string {\n    tmp := ident(x)\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := outer(os.args)\n    ys[0] = id\n    done <- true\n}\n",
        "parameter passthrough parked in locals across two callees",
    );
}

#[test]
fn param_passthrough_at_multi_result_position_is_e3014() {
    // Passthrough is recorded per position: the parameter flows to
    // position 0 of a two-result callee, and only that binding is
    // marked.
    assert_e3014(
        "fn pick(x []string) ([]string, bool) {\n    return x, true\n}\n\nfn worker(id string, done chan<- bool) {\n    ys, ok := pick(os.args)\n    if ok {\n        ys[0] = id\n    }\n    done <- true\n}\n",
        "parameter passthrough at position 0 of a multi-result callee",
    );
}

#[test]
fn param_passthrough_clean_arg_stays_accepted() {
    // The passthrough clean twin: the argument is the caller's own
    // fresh slice, so the result is the caller's own storage.
    assert_accept(
        "fn ident(x []string) []string {\n    tmp := x\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    mine := []string{\"a\"}\n    ys := ident(mine)\n    ys[0] = id\n    done <- true\n}\n",
        "parameter passthrough called with a clean local slice",
    );
}

#[test]
fn laundered_fresh_copy_callee_stays_accepted() {
    // The #194 carve-out survives summaries: a callee whose only
    // returns are spread-built fresh copies has an empty summary,
    // even when the copy is built in its own local first.
    assert_accept(
        "fn get() []string {\n    tmp := append([]string{}, os.args...)\n    return tmp\n}\n\nfn worker(id string, done chan<- bool) {\n    ys := get()\n    ys[0] = id\n    done <- true\n}\n",
        "callee parking a spread-built fresh copy in its local and returning it",
    );
}

