//! Regression tests for issue #5615: walk::lit_index_key must canonicalize
//! float literals (1.0 vs 1.00 / 1e0 / 1, 1.5 vs 1.50, -0.0 vs 0.0) so O8
//! slot-loan uniqueness (HYB-E3102) cannot be bypassed.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

#[test]
fn o8_same_slot_equivalent_float_literals_reject_e3102() {
    for (k1, k2) in [
        ("1.0", "1.00"),
        ("1.0", "1e0"),
        ("1", "1.0"),
        ("1.5", "1.50"),
        ("0.0", "-0.0"),
        ("0", "-0.0"),
    ] {
        let src = format!(
            "struct acct {{\n    x int\n    y int\n}}\nfn main() {{\n    m := map[float64]acct{{{k1}: acct{{x: 1, y: 1}}}}\n    a := &m[{k1}]\n    b := &m[{k2}]\n    b.y = 20\n    a.x = 10\n}}\n"
        );
        let r = check_file(&parse_file("repro.hy", &src).expect("parses"));
        assert!(
            r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3102"),
            "expected HYB-E3102 for ({k1}, {k2}), got {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn o8_disjoint_float_slots_remain_accepted() {
    let src = concat!(
        "struct acct {\n",
        "    x int\n",
        "    y int\n",
        "}\n",
        "fn main() {\n",
        "    m := map[float64]acct{1.0: acct{x: 1, y: 1}, 2.0: acct{x: 2, y: 2}}\n",
        "    a := &m[1.0]\n",
        "    b := &m[2.0]\n",
        "    b.y = 20\n",
        "    a.x = 10\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "expected Accept for disjoint float keys, got {:?}",
        r.diagnostics
    );
}
