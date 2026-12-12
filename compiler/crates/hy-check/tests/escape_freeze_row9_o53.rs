//! O5.3 (issue #4565, Dual-Polarity Foreign Escape Freeze) — HYB-E3014:
//! the READ-only mirror of the A5 escape perimeter (HYB-E3013).
//!
//! A closure that only READS a captured `may_share` binding and is passed to
//! a foreign Go call may run on a Go goroutine forever, so a LATER write to
//! that storage in the enclosing scope is a real Go Read/Write data race
//! (the fatal concurrent map read/write panic class): HYB-E3014 at the write
//! site. Setup writes BEFORE the escape, primitive value captures, the
//! `managed` hatch, local synchronous closures, multiple readers, and
//! disjoint-map mutation all stay accepted.
//!
//! The 6 REJECT / 6 ACCEPT cases mirror the issue's 12-case conformance
//! suite (R1–R6 / A1–A6, spikes/w-escape-freeze-row9).

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    check_file(&parse_file("t.hy", src).expect("snippet parses"))
}

fn codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics.iter().map(|d| d.code.clone()).collect()
}

fn assert_rejected(src: &str, want: &str) {
    let r = check(src);
    let cs = codes(&r);
    assert!(
        cs.iter().any(|c| c == want),
        "expected [{want}] among diagnostics, got {cs:?} for:\n{src}"
    );
}

fn assert_ok(src: &str) {
    let r = check(src);
    let cs = codes(&r);
    assert!(
        cs.is_empty(),
        "expected 0 diagnostics, got {cs:?} for:\n{src}"
    );
}

const IMPORT: &str = "import \"net/http\"\nimport \"time\"\n";

// ---------------------------------------------------------------------------
// REJECT: six soundness traps.
// ---------------------------------------------------------------------------

/// R1 — a direct post-escape map write races the read-only handler.
#[test]
fn r1_post_escape_map_write_rejects_e3014() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    m := map[string]int{{\"/\": 1}}\n    http.handle_func(\"/\", fn() {{ _ = m[\"/\"] }})\n    m[\"/\"] = 2\n}}\n"
    );
    assert_rejected(&src, "HYB-E3014");
}

/// R2 — writing through an alias peer of the escaped capture.
#[test]
fn r2_alias_peer_post_escape_write_rejects_e3014() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    m := map[string]int{{\"/\": 1}}\n    alias := m\n    http.handle_func(\"/\", fn() {{ _ = alias[\"/\"] }})\n    m[\"/\"] = 2\n}}\n"
    );
    assert_rejected(&src, "HYB-E3014");
}

/// R3 — a loop backedge write after an escape registered inside the loop.
#[test]
fn r3_loop_backedge_write_rejects_e3014() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    m := map[string]int{{\"/\": 1}}\n    for i in 0..2 {{\n        _ = i\n        http.handle_func(\"/\", fn() {{ _ = m[\"/\"] }})\n        m[\"/\"] = i\n    }}\n}}\n"
    );
    assert_rejected(&src, "HYB-E3014");
}

/// R4 — the captured-WRITE polarity stays HYB-E3013 (no regression).
#[test]
fn r4_captured_write_preserves_e3013() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    n := 0\n    http.handle_func(\"/\", fn() {{ n++ }})\n    _ = n\n}}\n"
    );
    assert_rejected(&src, "HYB-E3013");
}

/// R5 — a struct-field map projection write through the escaped root.
#[test]
fn r5_struct_field_projection_write_rejects_e3014() {
    let src = format!(
        "{IMPORT}\nstruct config {{ routes map[string]int }}\nfn main() {{\n    cfg := config{{routes: map[string]int{{\"/\": 1}}}}\n    http.handle_func(\"/\", fn() {{ _ = cfg.routes[\"/\"] }})\n    cfg.routes[\"/\"] = 2\n}}\n"
    );
    assert_rejected(&src, "HYB-E3014");
}

/// R6 — a transitive alias chain (m0 → m1 → m2) write through m2's escape.
#[test]
fn r6_transitive_alias_chain_rejects_e3014() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    m0 := map[string]int{{\"/\": 1}}\n    m1 := m0\n    m2 := m1\n    http.handle_func(\"/\", fn() {{ _ = m2[\"/\"] }})\n    m0[\"/\"] = 2\n}}\n"
    );
    assert_rejected(&src, "HYB-E3014");
}

// ---------------------------------------------------------------------------
// ACCEPT: six zero-false-positive patterns.
// ---------------------------------------------------------------------------

/// A1 — setup writes before the escape, no post-escape mutation.
#[test]
fn a1_setup_writes_before_escape_accept() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    routes := map[string]int{{\"/\": 1}}\n    routes[\"/a\"] = 2\n    http.handle_func(\"/\", fn() {{ _ = routes[\"/\"] }})\n    _ = time.second\n}}\n"
    );
    assert_ok(&src);
}

/// A2 — a primitive value-copy capture is not the race class.
#[test]
fn a2_primitive_copy_capture_accept() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    count := 0\n    http.handle_func(\"/\", fn() {{ _ = count }})\n    count = 1\n    _ = time.second\n}}\n"
    );
    assert_ok(&src);
}

/// A3 — the `managed(..., "interop")` hatch releases the freeze.
#[test]
fn a3_managed_interop_hatch_accept() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    cfg := map[string]int{{\"/\": 1}}\n    managed(\"table mutated under the server lock\", \"interop\", \"#4565\") {{\n        http.handle_func(\"/\", fn() {{ _ = cfg[\"/\"] }})\n    }}\n    cfg[\"/\"] = 2\n    _ = time.second\n}}\n"
    );
    assert_ok(&src);
}

/// A4 — a local synchronous closure never escapes to foreign code.
#[test]
fn a4_local_synchronous_closure_accept() {
    let src = "\
fn main() {
    m := map[string]int{\"/\": 1}
    f := fn() { _ = m[\"/\"] }
    _ = f
    m[\"/\"] = 2
}
"
    .to_string();
    assert_ok(&src);
}

/// A5 — multiple foreign readers on the same frozen map, no writer.
#[test]
fn a5_multiple_foreign_readers_accept() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    routes := map[string]int{{\"/a\": 1}}\n    http.handle_func(\"/a\", fn() {{ _ = routes[\"/a\"] }})\n    http.handle_func(\"/b\", fn() {{ _ = routes[\"/b\"] }})\n    _ = time.second\n}}\n"
    );
    assert_ok(&src);
}

/// A6 — a disjoint map mutated after the escape is a different storage.
#[test]
fn a6_disjoint_map_mutation_accept() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    routes := map[string]int{{\"/\": 1}}\n    other := map[string]int{{\"x\": 0}}\n    http.handle_func(\"/\", fn() {{ _ = routes[\"/\"] }})\n    other[\"x\"] = 1\n    _ = time.second\n}}\n"
    );
    assert_ok(&src);
}

/// The issue's acceptance criterion, end to end: the reject case's verdict
/// is Reject and every diagnostic that names the race is E3014/E3013 — no
/// unrelated diagnostic rides along.
#[test]
fn reject_case_verdict_is_clean_single_code() {
    let src = format!(
        "{IMPORT}\nfn main() {{\n    m := map[string]int{{\"/\": 1}}\n    http.handle_func(\"/\", fn() {{ _ = m[\"/\"] }})\n    m[\"/\"] = 2\n    _ = time.second\n}}\n"
    );
    let r = check(&src);
    assert_eq!(r.verdict, Verdict::Reject);
    assert!(
        r.diagnostics.iter().all(|d| d.code == "HYB-E3014"),
        "expected only HYB-E3014, got {:?}",
        codes(&r)
    );
}
