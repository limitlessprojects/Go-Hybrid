//! Regression tests for issue #5612: builtins::const_idx must canonicalize
//! integer keys (1 vs 0x1 / 0b1 / 0o1 / 1+0) so HYB-E3013 cannot be bypassed.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

#[test]
fn a5_map_literal_equivalent_int_keys_reject_e3013() {
    for idx in ["0x1", "0b1", "0o1", "01", "1 + 0"] {
        let src = format!(
            "import \"time\"\nfn main() {{\n    shared := map[string]int{{\"k\": 0}}\n    cbs := map[int]fn(){{1: fn() {{ shared[\"k\"] = 1 }}}}\n    _ = time.after_func(0, cbs[{idx}])\n    shared[\"k\"] = 2\n}}\n"
        );
        let r = check_file(&parse_file("repro.hy", &src).expect("parses"));
        assert!(
            r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
            "expected HYB-E3013 for cbs[{idx}], got {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn a5_slice_and_map_store_hex_index_reject_e3013() {
    for body in [
        "cbs := make([]fn(), 2)\n    cbs[1] = fn() { shared[\"k\"] = 1 }\n    _ = time.after_func(0, cbs[0x1])",
        "cbs := make(map[int]fn())\n    cbs[1] = fn() { shared[\"k\"] = 1 }\n    _ = time.after_func(0, cbs[0x1])",
    ] {
        let src = format!(
            "import \"time\"\nfn main() {{\n    shared := map[string]int{{\"k\": 0}}\n    {body}\n    shared[\"k\"] = 2\n}}\n"
        );
        let r = check_file(&parse_file("repro.hy", &src).expect("parses"));
        assert!(
            r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
            "expected HYB-E3013, got {:?} for:\n{body}",
            r.diagnostics
        );
    }
}

#[test]
fn a5_foreign_callee_map_hex_key_rejects_e3013() {
    let src = concat!(
        "import \"net/http\"\n",
        "type reg_fn = fn(p string, cb fn())\n",
        "fn main() {\n",
        "    shared := map[string]int{\"k\": 0}\n",
        "    regs := map[int]reg_fn{1: http.handle_func}\n",
        "    regs[0x1](\"/x\", fn() { shared[\"k\"] = 1 })\n",
        "    shared[\"k\"] = 2\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert!(
        r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
        "expected HYB-E3013, got {:?}",
        r.diagnostics
    );
}

#[test]
fn a5_disjoint_hex_keys_and_slice_indices_remain_accepted() {
    for body in [
        "cbs := map[int]fn(){1: fn() { shared[\"k\"] = 1 }, 2: fn() {}}\n    _ = time.after_func(0, cbs[0x2])",
        "cbs := []fn(){fn() {}, fn() { shared[\"k\"] = 1 }}\n    _ = time.after_func(0, cbs[0x0])",
    ] {
        let src = format!(
            "import \"time\"\nfn main() {{\n    shared := map[string]int{{\"k\": 0}}\n    {body}\n    shared[\"k\"] = 2\n}}\n"
        );
        let r = check_file(&parse_file("repro.hy", &src).expect("parses"));
        assert_eq!(
            r.verdict,
            Verdict::Accept,
            "expected Accept for disjoint key/index, got {:?} for:\n{body}",
            r.diagnostics
        );
    }
}
